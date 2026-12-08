//! A pure-Rust media downloader for links that expose a file, an HTML5 video, or HLS.
//!
//! There is no `yt-dlp`, no ffmpeg, no browser and no third-party service. The transport is
//! `rustls` with the RustCrypto provider (no C library), the page is scanned for the tags a
//! player uses and the playlist for the lines a download needs — both small, in-house
//! readers rather than an HTML tree and a format crate — and the bytes are written straight
//! to the Desktop. What this cannot do is a site whose player needs JavaScript, a signature,
//! or DRM: those are reported, not guessed.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, bail};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use url::Url;

/// The largest page or playlist that will be read into memory.
const MAX_DOCUMENT_BYTES: u64 = 4 * 1024 * 1024;

/// The largest single response body, when it is streamed to a file.
const MAX_MEDIA_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// The largest single HLS segment that will be read into memory.
const MAX_SEGMENT_BYTES: u64 = 256 * 1024 * 1024;

/// How many redirects are followed.
const MAX_REDIRECTS: usize = 5;

/// A response whose body has not been read yet.
struct Response {
    url: Url,
    status: u16,
    headers: Vec<(String, String)>,
    reader: Box<dyn Read>,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// A reporter of bytes received and, when the server said, the total.
pub type Progress<'a> = &'a mut dyn FnMut(u64, Option<u64>);

/// Download the media a URL points at into `out_dir`.
///
/// The URL may be a direct media file, an HLS playlist, or an HTML page with one video or
/// audio element. Redirects are followed only to another public address.
///
/// # Errors
///
/// The URL is not http(s), the host is not public, the page names no media file, the
/// playlist is encrypted, the transfer fails, or the output cannot be written.
pub fn download(
    url: &str,
    out_dir: &Path,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> anyhow::Result<PathBuf> {
    let parsed = Url::parse(url).with_context(|| format!("not a URL: {url}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("only http and https links can be downloaded");
    }
    let mut response = open(parsed, cancel)?;
    let content_type = response
        .header("content-type")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if content_type.contains("mpegurl") || response.url.path().ends_with(".m3u8") {
        return download_hls(response, out_dir, cancel, progress);
    }
    if content_type.contains("text/html") {
        let body = read_limited(&mut response.reader, MAX_DOCUMENT_BYTES, cancel)?;
        let media = extract_media(&body, &response.url)?;
        if media.as_str() == response.url.as_str() {
            bail!("the page points at itself instead of a media file");
        }
        return download(media.as_str(), out_dir, cancel, progress);
    }
    if !content_type.is_empty() && !is_media_type(&content_type) && !content_type.contains("octet-stream") {
        // An unknown type may still be a playlist served as text/plain.
        if content_type.starts_with("text/") {
            let body = read_limited(&mut response.reader, MAX_DOCUMENT_BYTES, cancel)?;
            if body.starts_with(b"#EXTM3U") {
                return download_hls_body(&body, &response.url, out_dir, cancel, progress);
            }
        }
        bail!("the link returned {content_type}, not a media file");
    }
    save_stream(response, out_dir, cancel, progress)
}

/// Fetch a small text answer, such as the GitHub API's JSON.
///
/// # Errors
///
/// The URL is not http(s), the host is not public, the answer is not UTF-8, or the transfer
/// fails.
pub fn get_text(url: &str, headers: &[(&str, &str)], cancel: &AtomicBool) -> anyhow::Result<String> {
    let parsed = Url::parse(url).with_context(|| format!("not a URL: {url}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("only http and https links can be fetched");
    }
    let mut response = open_with_headers(parsed, cancel, headers)?;
    let body = read_limited(&mut response.reader, MAX_DOCUMENT_BYTES, cancel)?;
    String::from_utf8(body).context("the answer is not UTF-8")
}

/// Open a URL, following redirects, and return the response with an unread body.
fn open(url: Url, cancel: &AtomicBool) -> anyhow::Result<Response> {
    open_with_headers(url, cancel, &[])
}

fn open_with_headers(
    mut url: Url,
    cancel: &AtomicBool,
    headers: &[(&str, &str)],
) -> anyhow::Result<Response> {
    for _ in 0..=MAX_REDIRECTS {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        let response = request(&url, headers)?;
        if matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            let Some(location) = response.header("location") else {
                bail!("the server redirected without a Location header");
            };
            url = url
                .join(location)
                .with_context(|| format!("the redirect target is not a URL: {location}"))?;
            if !matches!(url.scheme(), "http" | "https") {
                bail!("the redirect left http(s)");
            }
            continue;
        }
        if !(200..300).contains(&response.status) {
            bail!("the server answered HTTP {}", response.status);
        }
        return Ok(response);
    }
    bail!("too many redirects")
}

/// Send one GET and read the status line and headers.
fn request(url: &Url, extra: &[(&str, &str)]) -> anyhow::Result<Response> {
    let host = url.host_str().context("the URL has no host")?;
    let port = url.port_or_known_default().context("the URL has no port")?;
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .with_context(|| format!("could not resolve {host}"))?
        .filter(|address| is_public(address.ip()))
        .collect();
    if addresses.is_empty() {
        bail!("refusing to connect to a private, loopback or reserved address for {host}");
    }
    let mut connected = None;
    for address in &addresses {
        if let Ok(tcp) = TcpStream::connect_timeout(address, Duration::from_secs(15)) {
            connected = Some(tcp);
            break;
        }
    }
    let tcp = connected.with_context(|| format!("could not connect to {host}"))?;
    tcp.set_read_timeout(Some(Duration::from_secs(60)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(30)))?;

    let mut stream = if url.scheme() == "https" {
        let config = tls_config()?;
        let server_name = ServerName::try_from(host.to_owned())
            .with_context(|| format!("{host} is not a valid TLS name"))?;
        let connection = ClientConnection::new(config, server_name)
            .with_context(|| format!("could not start TLS with {host}"))?;
        Box::new(StreamOwned::new(connection, tcp)) as Box<dyn ReadWrite>
    } else {
        Box::new(tcp) as Box<dyn ReadWrite>
    };

    let path = if url.path().is_empty() { "/" } else { url.path() };
    let query = url.query().map(|query| format!("?{query}")).unwrap_or_default();
    let host_header = if url.port().is_some() {
        format!("{host}:{port}")
    } else {
        host.to_owned()
    };
    write!(
        stream,
        "GET {path}{query} HTTP/1.1\r\nHost: {host_header}\r\n\
         User-Agent: vn-personal/{}\r\nAccept: */*\r\nAccept-Encoding: identity\r\n",
        env!("CARGO_PKG_VERSION")
    )
    .context("could not send the request")?;
    for (name, value) in extra {
        if name.contains(['\r', '\n', ':']) || value.contains(['\r', '\n']) {
            bail!("a header contains a forbidden character");
        }
        write!(stream, "{name}: {value}\r\n").context("could not send a header")?;
    }
    write!(stream, "Connection: close\r\n\r\n").context("could not send the request")?;

    let (status, headers) = read_headers(&mut stream)?;
    let chunked = headers
        .iter()
        .any(|(name, value)| name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked"));
    let stream: Box<dyn Read> = stream;
    let reader: Box<dyn Read> = if chunked {
        Box::new(ChunkedReader::new(stream))
    } else {
        stream
    };
    Ok(Response {
        url: url.clone(),
        status,
        headers,
        reader,
    })
}

/// A stream that can be read and written, so TLS and plain TCP share one type.
trait ReadWrite: Read + Write {}
impl<T: Read + Write> ReadWrite for T {}

/// Decode an HTTP/1.1 chunked body into a plain byte stream.
struct ChunkedReader {
    inner: BufReader<Box<dyn Read>>,
    remaining: usize,
    done: bool,
    needs_crlf: bool,
}

impl ChunkedReader {
    fn new(inner: Box<dyn Read>) -> Self {
        Self {
            inner: BufReader::new(inner),
            remaining: 0,
            done: false,
            needs_crlf: false,
        }
    }

    fn chunk_size(&mut self) -> std::io::Result<usize> {
        let mut line = String::new();
        self.inner.read_line(&mut line)?;
        let size = line.trim().split(';').next().unwrap_or("0").trim();
        usize::from_str_radix(size, 16)
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad chunk size"))
    }
}

impl Read for ChunkedReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.done {
            return Ok(0);
        }
        if self.remaining == 0 {
            if self.needs_crlf {
                let mut crlf = [0_u8; 2];
                self.inner.read_exact(&mut crlf)?;
                self.needs_crlf = false;
            }
            let size = self.chunk_size()?;
            if size == 0 {
                self.done = true;
                return Ok(0);
            }
            self.remaining = size;
            self.needs_crlf = true;
        }
        let take = buffer.len().min(self.remaining);
        let read = self.inner.read(&mut buffer[..take])?;
        if read == 0 {
            self.done = true;
            return Ok(0);
        }
        self.remaining -= read;
        Ok(read)
    }
}

fn read_headers(stream: &mut dyn ReadWrite) -> anyhow::Result<(u16, Vec<(String, String)>)> {
    let mut buffer = Vec::with_capacity(4096);
    let mut byte = [0_u8; 1];
    while !buffer.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte)? == 0 {
            bail!("the server closed before sending headers");
        }
        buffer.push(byte[0]);
        if buffer.len() > 64 * 1024 {
            bail!("the response headers are too large");
        }
    }
    let text = String::from_utf8_lossy(&buffer);
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .context("the status line has no code")?;
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    Ok((status, headers))
}

fn tls_config() -> anyhow::Result<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls_rustcrypto::provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .context("the TLS provider has no supported version")?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Read a body with a hard limit.
fn read_limited(reader: &mut dyn Read, limit: u64, cancel: &AtomicBool) -> anyhow::Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut chunk = [0_u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        if body.len() as u64 + read as u64 > limit {
            bail!(
                "the response is larger than the {} MiB limit",
                limit / 1024 / 1024
            );
        }
        body.extend_from_slice(&chunk[..read]);
    }
    Ok(body)
}

/// Stream a response body to a collision-safe file.
fn save_stream(
    mut response: Response,
    out_dir: &Path,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> anyhow::Result<PathBuf> {
    let total = response
        .header("content-length")
        .and_then(|value| value.parse::<u64>().ok());
    let name = filename(&response);
    std::fs::create_dir_all(out_dir).with_context(|| format!("could not create {}", out_dir.display()))?;
    let path = collision_safe(out_dir, &name);
    let temporary = path.with_extension(format!(
        "{}.part",
        path.extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("bin")
    ));
    let mut file = std::fs::File::create(&temporary)
        .with_context(|| format!("could not create {}", temporary.display()))?;
    let mut received = 0_u64;
    let mut chunk = [0_u8; 128 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(&temporary);
            bail!("cancelled");
        }
        let read = response.reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        received += read as u64;
        if received > MAX_MEDIA_BYTES {
            drop(file);
            let _ = std::fs::remove_file(&temporary);
            bail!("the file is larger than the 4 GiB limit");
        }
        file.write_all(&chunk[..read])?;
        progress(received, total);
    }
    file.flush()?;
    drop(file);
    std::fs::rename(&temporary, &path)
        .with_context(|| format!("could not move {} into place", path.display()))?;
    Ok(path)
}

/// Download an HLS playlist, master or media.
fn download_hls(
    mut response: Response,
    out_dir: &Path,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> anyhow::Result<PathBuf> {
    let body = read_limited(&mut response.reader, MAX_DOCUMENT_BYTES, cancel)?;
    download_hls_body(&body, &response.url, out_dir, cancel, progress)
}

fn download_hls_body(
    body: &[u8],
    base: &Url,
    out_dir: &Path,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> anyhow::Result<PathBuf> {
    let parsed = parse_playlist(body)
        .map_err(|error| anyhow::anyhow!("the HLS playlist could not be read: {error}"))?;
    let mut media_base = base.clone();
    let media = if parsed.variants.is_empty() {
        parsed
    } else {
        let variant = parsed
            .variants
            .iter()
            .max_by_key(|variant| variant.bandwidth)
            .context("the master playlist has no variant")?;
        let url = base
            .join(&variant.uri)
            .with_context(|| format!("bad variant URL: {}", variant.uri))?;
        let mut response = open(url, cancel)?;
        media_base = response.url.clone();
        let body = read_limited(&mut response.reader, MAX_DOCUMENT_BYTES, cancel)?;
        let media = parse_playlist(&body)
            .map_err(|error| anyhow::anyhow!("the HLS playlist could not be read: {error}"))?;
        if !media.variants.is_empty() {
            bail!("the variant is not a media playlist");
        }
        media
    };
    if media.segments.is_empty() {
        bail!("the HLS playlist has no segments");
    }
    if media.byte_ranges {
        bail!("this HLS playlist uses byte ranges; it is not supported");
    }
    if media.encrypted {
        bail!("this HLS stream is encrypted; it is not supported");
    }
    let is_fragmented = media
        .segments
        .iter()
        .any(|segment| segment.uri.contains(".m4s") || segment.uri.contains(".mp4"));
    let extension = if is_fragmented { "mp4" } else { "ts" };
    let stem = media
        .segments
        .first()
        .and_then(|segment| Path::new(&segment.uri).file_stem())
        .and_then(|stem| stem.to_str())
        .unwrap_or("video");
    let name = format!("{stem}.{extension}");
    std::fs::create_dir_all(out_dir)?;
    let path = collision_safe(out_dir, &name);
    let mut file =
        std::fs::File::create(&path).with_context(|| format!("could not create {}", path.display()))?;
    let mut received = 0_u64;
    let mut urls: Vec<String> = Vec::new();
    if let Some(map) = media.segments.iter().find_map(|segment| segment.map.as_ref()) {
        urls.push(map.clone());
    }
    urls.extend(media.segments.iter().map(|segment| segment.uri.clone()));
    for uri in &urls {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            bail!("cancelled");
        }
        let url = media_base
            .join(uri)
            .with_context(|| format!("bad segment URL: {uri}"))?;
        let mut response = open(url, cancel)?;
        let body = read_limited(&mut response.reader, MAX_SEGMENT_BYTES, cancel)?;
        received += body.len() as u64;
        file.write_all(&body)?;
        progress(received, None);
    }
    file.flush()?;
    drop(file);
    Ok(path)
}

/// One variant of a master playlist.
struct Variant {
    /// Its advertised bandwidth, in bits per second; zero when it did not say.
    bandwidth: u64,
    /// The playlist it names.
    uri: String,
}

/// One media segment.
struct Segment {
    /// The segment it names.
    uri: String,
    /// The initialisation segment in force, when an `EXT-X-MAP` named one.
    map: Option<String>,
}

/// An HLS playlist, read only as far as a download needs.
#[derive(Default)]
struct Playlist {
    /// The variants a master playlist names; empty for a media playlist.
    variants: Vec<Variant>,
    /// The segments a media playlist names; empty for a master playlist.
    segments: Vec<Segment>,
    /// Whether an `EXT-X-KEY` names a real encryption method.
    encrypted: bool,
    /// Whether an `EXT-X-BYTERANGE` appears.
    byte_ranges: bool,
}

/// Read the tags of an HLS playlist.
///
/// HLS is a line format: a tag applies to the next URI line, with `EXT-X-STREAM-INF` opening
/// a variant and `EXTINF` opening a segment. The tags this does not read cannot change what
/// it does, which is what keeps it from being a parser of a format nobody reviews.
fn parse_playlist(body: &[u8]) -> anyhow::Result<Playlist> {
    let text = std::str::from_utf8(body).context("the playlist is not UTF-8")?;
    let mut lines = text.lines().map(str::trim);
    match lines.next() {
        Some("#EXTM3U") => {}
        _ => bail!("the playlist has no #EXTM3U header"),
    }
    let mut playlist = Playlist::default();
    let mut bandwidth: Option<u64> = None;
    let mut map: Option<String> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some(attributes) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            bandwidth = Some(
                hls_attribute(attributes, "BANDWIDTH")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0),
            );
        } else if let Some(attributes) = line.strip_prefix("#EXT-X-KEY:") {
            if !hls_attribute(attributes, "METHOD").is_some_and(|method| method.eq_ignore_ascii_case("NONE"))
            {
                playlist.encrypted = true;
            }
        } else if line.starts_with("#EXT-X-BYTERANGE:") {
            playlist.byte_ranges = true;
        } else if let Some(attributes) = line.strip_prefix("#EXT-X-MAP:") {
            if let Some(uri) = hls_attribute(attributes, "URI") {
                map = Some(uri);
            }
        } else if line.starts_with('#') {
            continue;
        } else if let Some(bandwidth) = bandwidth.take() {
            playlist.variants.push(Variant {
                bandwidth,
                uri: line.to_owned(),
            });
        } else {
            playlist.segments.push(Segment {
                uri: line.to_owned(),
                map: map.clone(),
            });
        }
    }
    Ok(playlist)
}

/// One `KEY=VALUE` attribute of an HLS tag, with its quotes removed.
fn hls_attribute(list: &str, key: &str) -> Option<String> {
    let bytes = list.as_bytes();
    let mut start = 0;
    let mut quoted = false;
    for index in 0..=bytes.len() {
        let byte = if index == bytes.len() { b',' } else { bytes[index] };
        if byte == b'"' {
            quoted = !quoted;
        }
        if byte == b',' && !quoted {
            let part = &list[start..index.min(list.len())];
            if let Some((name, value)) = part.split_once('=')
                && name.trim().eq_ignore_ascii_case(key)
            {
                let value = value.trim();
                let value = value
                    .strip_prefix('"')
                    .and_then(|value| value.strip_suffix('"'))
                    .unwrap_or(value);
                return Some(value.to_owned());
            }
            start = index + 1;
        }
    }
    None
}

/// Find the media URL an HTML page names.
///
/// A page is scanned for the tags a media player uses, in the order a page's own metadata
/// is trusted: Open Graph and Twitter first, then the player elements, then a plain link.
/// The scanner is deliberately not an HTML parser — it finds start tags and their quoted
/// attributes, skips comments and the contents of `script`/`style`, and leaves the URL to
/// `url`, which is the code that knows how to resolve one.
fn extract_media(body: &[u8], base: &Url) -> anyhow::Result<Url> {
    let text = String::from_utf8_lossy(body);
    let mut candidates: [Vec<String>; 11] = std::array::from_fn(|_| Vec::new());
    let mut in_video = false;
    for_each_tag(&text, |name, closing, attributes| {
        if name.eq_ignore_ascii_case("video") {
            if closing {
                in_video = false;
            } else {
                in_video = true;
                if let Some(src) = html_attribute(attributes, "src") {
                    candidates[5].push(src.to_owned());
                }
            }
        } else if name.eq_ignore_ascii_case("source") && !closing {
            if let Some(src) = html_attribute(attributes, "src") {
                let bucket = if in_video { 6 } else { 8 };
                candidates[bucket].push(src.to_owned());
            }
        } else if name.eq_ignore_ascii_case("audio") && !closing {
            if let Some(src) = html_attribute(attributes, "src") {
                candidates[7].push(src.to_owned());
            }
        } else if name.eq_ignore_ascii_case("meta") && !closing {
            let Some(content) = html_attribute(attributes, "content") else {
                return;
            };
            let bucket = html_attribute(attributes, "property").and_then(|property| {
                match property.to_ascii_lowercase().as_str() {
                    "og:video" => Some(0),
                    "og:video:url" => Some(1),
                    "og:video:secure_url" => Some(2),
                    _ => None,
                }
            });
            let bucket = bucket
                .or_else(|| {
                    html_attribute(attributes, "itemprop")
                        .filter(|value| value.eq_ignore_ascii_case("contentUrl"))
                        .map(|_| 3)
                })
                .or_else(|| {
                    html_attribute(attributes, "name")
                        .filter(|value| value.eq_ignore_ascii_case("twitter:player:stream"))
                        .map(|_| 4)
                });
            if let Some(bucket) = bucket {
                candidates[bucket].push(content.to_owned());
            }
        } else if name.eq_ignore_ascii_case("a") && !closing {
            if let Some(href) = html_attribute(attributes, "href")
                && href.trim_end().to_ascii_lowercase().ends_with(".mp4")
            {
                candidates[9].push(href.to_owned());
            }
        } else if name.eq_ignore_ascii_case("link") && !closing {
            let alternate = html_attribute(attributes, "rel").is_some_and(|rel| {
                rel.split_ascii_whitespace()
                    .any(|part| part.eq_ignore_ascii_case("alternate"))
            });
            let playlist = html_attribute(attributes, "type")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("application/x-mpegURL"));
            if alternate
                && playlist
                && let Some(href) = html_attribute(attributes, "href")
            {
                candidates[10].push(href.to_owned());
            }
        }
    });
    for value in candidates.into_iter().flatten() {
        let value = value.trim();
        if value.is_empty()
            || value.starts_with("blob:")
            || value.starts_with("data:")
            || value.starts_with("javascript:")
        {
            continue;
        }
        if let Ok(url) = base.join(value)
            && matches!(url.scheme(), "http" | "https")
        {
            return Ok(url);
        }
    }
    bail!("this page names no video or audio file; sites that need JavaScript or DRM are not supported")
}

/// Walk every start tag of a document, with its attributes.
///
/// Quoted attribute values may contain `>`; a comment may contain anything; and the content
/// of `script` and `style` is raw text, not markup, so a `<video` inside a script is not a
/// video.
fn for_each_tag(text: &str, mut visit: impl FnMut(&str, bool, &[(String, String)])) {
    let bytes = text.as_bytes();
    let mut index = 0;
    while let Some(offset) = text[index..].find('<') {
        let open = index + offset;
        if text[open..].starts_with("<!--") {
            match text[open + 4..].find("-->") {
                Some(end) => {
                    index = open + 4 + end + 3;
                    continue;
                }
                None => return,
            }
        }
        let mut cursor = open + 1;
        let mut quote: Option<u8> = None;
        let mut closed = false;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            match quote {
                Some(expected) => {
                    if byte == expected {
                        quote = None;
                    }
                }
                None => {
                    if byte == b'"' || byte == b'\'' {
                        quote = Some(byte);
                    } else if byte == b'>' {
                        closed = true;
                        break;
                    }
                }
            }
            cursor += 1;
        }
        if !closed {
            return;
        }
        let inner = text[open + 1..cursor].trim();
        index = cursor + 1;
        if inner.is_empty() || inner.starts_with('!') || inner.starts_with('?') {
            continue;
        }
        let (closing, rest) = match inner.strip_prefix('/') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, inner),
        };
        let name_end = rest
            .find(|character: char| character.is_whitespace() || character == '/')
            .unwrap_or(rest.len());
        let name = &rest[..name_end];
        if name.is_empty() {
            continue;
        }
        let attributes = parse_attributes(&rest[name_end..]);
        visit(name, closing, &attributes);
        if !closing && is_raw_text(name) {
            let closing_tag = format!("</{name}");
            if let Some(end) = find_ignore_case(&text[index..], &closing_tag) {
                index += end;
            }
        }
    }
}

/// The attributes of one start tag, names lowercased and values entity-decoded.
fn parse_attributes(mut rest: &str) -> Vec<(String, String)> {
    let mut attributes = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() || rest.starts_with('/') || rest.starts_with('>') {
            break;
        }
        let name_end = rest
            .find(|character: char| character.is_whitespace() || character == '=' || character == '/')
            .unwrap_or(rest.len());
        let name = &rest[..name_end];
        rest = &rest[name_end..];
        if name.is_empty() {
            let step = rest.chars().next().map_or(1, char::len_utf8);
            rest = &rest[step..];
            continue;
        }
        rest = rest.trim_start();
        let mut value = String::new();
        if let Some(after_equals) = rest.strip_prefix('=') {
            let after_equals = after_equals.trim_start();
            match after_equals.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    let body = &after_equals[1..];
                    let end = body.find(quote).unwrap_or(body.len());
                    value = body[..end].to_owned();
                    rest = &body[end..];
                    if rest.starts_with(quote) {
                        rest = &rest[1..];
                    }
                }
                Some(_) => {
                    let end = after_equals
                        .find(|character: char| character.is_whitespace() || character == '>')
                        .unwrap_or(after_equals.len());
                    value = after_equals[..end].to_owned();
                    rest = &after_equals[end..];
                }
                None => rest = after_equals,
            }
        }
        attributes.push((name.to_ascii_lowercase(), decode_entities(&value)));
    }
    attributes
}

/// The value of one attribute, by its name.
fn html_attribute<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// The five named entities a URL can carry, plus the numeric forms.
fn decode_entities(value: &str) -> String {
    if !value.contains('&') {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let after = &rest[index..];
        let end = after.find(';').filter(|end| *end <= 10).map(|end| end + 1);
        let Some(end) = end else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let entity = &after[1..end - 1];
        let decoded = match entity {
            "amp" | "AMP" => Some('&'),
            "lt" | "LT" => Some('<'),
            "gt" | "GT" => Some('>'),
            "quot" | "QUOT" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => {
                let number = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X"));
                let parsed = match number {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => entity.strip_prefix('#').and_then(|decimal| decimal.parse().ok()),
                };
                parsed.and_then(char::from_u32)
            }
        };
        match decoded {
            Some(character) => out.push(character),
            None => out.push_str(&after[..end]),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// Whether an element's content is raw text rather than markup.
fn is_raw_text(name: &str) -> bool {
    ["script", "style", "textarea", "title"]
        .iter()
        .any(|raw| name.eq_ignore_ascii_case(raw))
}

/// The byte offset of `needle` in `haystack`, ignoring ASCII case.
fn find_ignore_case(haystack: &str, needle: &str) -> Option<usize> {
    let haystack = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    (0..=haystack.len() - needle.len())
        .find(|&index| haystack[index..index + needle.len()].eq_ignore_ascii_case(needle))
}

fn is_media_type(content_type: &str) -> bool {
    content_type.starts_with("video/")
        || content_type.starts_with("audio/")
        || content_type.contains("octet-stream")
}

fn filename(response: &Response) -> String {
    if let Some(disposition) = response.header("content-disposition")
        && let Some(index) = disposition.find("filename=")
    {
        let raw = disposition[index + 9..].trim_matches('"').trim();
        let name = sanitize(raw);
        if !name.is_empty() {
            return name;
        }
    }
    let from_url = response
        .url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .filter(|segment| !segment.is_empty())
        .map(sanitize)
        .unwrap_or_default();
    if !from_url.is_empty() && from_url.contains('.') {
        return from_url;
    }
    let extension = match response.header("content-type").unwrap_or_default() {
        value if value.starts_with("video/mp4") => "mp4",
        value if value.starts_with("video/webm") => "webm",
        value if value.starts_with("audio/mpeg") => "mp3",
        value if value.starts_with("audio/mp4") => "m4a",
        value if value.starts_with("audio/wav") => "wav",
        _ => "bin",
    };
    if from_url.is_empty() {
        format!("media.{extension}")
    } else {
        format!("{from_url}.{extension}")
    }
}

fn sanitize(name: &str) -> String {
    let name = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .chars()
        .filter(|character| {
            !character.is_control() && !matches!(character, '<' | '>' | ':' | '"' | '|' | '?' | '*')
        })
        .collect::<String>();
    let name = name.trim().trim_matches('.').trim().to_owned();
    if name.chars().count() > 180 {
        name.chars().take(180).collect()
    } else {
        name
    }
}

fn collision_safe(folder: &Path, name: &str) -> PathBuf {
    let mut candidate = folder.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("media");
    let extension = path.extension().and_then(|extension| extension.to_str());
    for index in 1..10_000 {
        let file = match extension {
            Some(extension) => format!("{stem}-{index}.{extension}"),
            None => format!("{stem}-{index}"),
        };
        candidate = folder.join(file);
        if !candidate.exists() {
            return candidate;
        }
    }
    folder.join("media.bin")
}

/// Reject loopback, private, link-local, multicast, reserved and unspecified addresses.
fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => {
            if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
                return false;
            }
            let segments = ip.segments();
            if segments[0] & 0xfe00 == 0xfc00 || segments[0] & 0xffc0 == 0xfe80 {
                return false;
            }
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return is_public_v4(mapped);
            }
            true
        }
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    if ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_unspecified()
        || ip.is_broadcast()
    {
        return false;
    }
    let octets = ip.octets();
    if octets[0] == 100 && (octets[1] & 0xc0) == 64 {
        return false;
    }
    if octets[0] == 192 && octets[1] == 0 && octets[2] == 0 {
        return false;
    }
    if octets[0] == 198 && (octets[1] & 0xfe) == 18 {
        return false;
    }
    if octets[0] >= 240 {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_are_refused() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "::1",
            "fc00::1",
            "fe80::1",
        ] {
            assert!(
                !is_public(address.parse().expect("an address")),
                "{address} should be refused"
            );
        }
        assert!(is_public("1.1.1.1".parse().expect("an address")));
    }

    #[test]
    fn a_filename_cannot_escape_its_folder() {
        assert_eq!(sanitize("../../etc/passwd"), "passwd");
        assert_eq!(sanitize("a:b"), "ab");
    }

    #[test]
    fn a_relative_media_url_is_resolved() {
        let base = Url::parse("https://example.com/watch?v=1").expect("a URL");
        let html = br#"<html><body><video src="/media/clip.mp4"></video></body></html>"#;
        let media = extract_media(html, &base).expect("a media URL");
        assert_eq!(media.as_str(), "https://example.com/media/clip.mp4");
    }

    #[test]
    fn a_chunked_body_is_decoded() {
        let body = b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n";
        let mut reader = ChunkedReader::new(Box::new(std::io::Cursor::new(body.to_vec())));
        let mut text = String::new();
        reader.read_to_string(&mut text).expect("the body");
        assert_eq!(text, "Wikipedia");
    }

    #[test]
    fn open_graph_can_name_the_media() {
        let base = Url::parse("https://example.com/watch").expect("a URL");
        let html = br#"<html><head><meta property="og:video:secure_url" content="https://cdn.example.com/a.mp4"></head></html>"#;
        let media = extract_media(html, &base).expect("a media URL");
        assert_eq!(media.as_str(), "https://cdn.example.com/a.mp4");
    }

    #[test]
    fn a_page_without_media_is_reported() {
        let base = Url::parse("https://example.com/").expect("a URL");
        assert!(extract_media(b"<html><body>nothing</body></html>", &base).is_err());
    }

    #[test]
    fn the_page_scanner_reads_attributes_in_any_order() {
        let base = Url::parse("https://example.com/watch?x=1").expect("a URL");
        let html = br#"<HTML><BODY><VIDEO controls SRC='/clips/a.mp4?x=1&amp;y=2'></VIDEO></BODY></HTML>"#;
        let media = extract_media(html, &base).expect("a media URL");
        assert_eq!(media.as_str(), "https://example.com/clips/a.mp4?x=1&y=2");
    }

    #[test]
    fn the_page_scanner_skips_comments_and_scripts() {
        let base = Url::parse("https://example.com/").expect("a URL");
        let html = br#"<html><head><script>var v = "<video src='https://ads.example/x.mp4'>";</script></head><body><audio src="/a.mp3"></audio></body></html>"#;
        let media = extract_media(html, &base).expect("a media URL");
        assert_eq!(media.as_str(), "https://example.com/a.mp3");
    }

    #[test]
    fn the_page_scanner_prefers_the_pages_own_metadata() {
        let base = Url::parse("https://example.com/").expect("a URL");
        let html = br#"<html><body><video src="/player.mp4"></video><meta property="og:video" content="https://cdn.example.com/og.mp4"></body></html>"#;
        let media = extract_media(html, &base).expect("a media URL");
        assert_eq!(media.as_str(), "https://cdn.example.com/og.mp4");
    }

    #[test]
    fn the_page_scanner_reads_a_playlist_link() {
        let base = Url::parse("https://example.com/").expect("a URL");
        let html = br#"<html><head><link rel="alternate" type="application/x-mpegURL" href="/live/index.m3u8"></head></html>"#;
        let media = extract_media(html, &base).expect("a media URL");
        assert_eq!(media.as_str(), "https://example.com/live/index.m3u8");
    }

    #[test]
    fn a_playlist_is_read_for_its_variants_and_segments() {
        let master = b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,CODECS=\"avc1,mp4a\"\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2400000\nhigh.m3u8\n";
        let playlist = parse_playlist(master).expect("a master playlist");
        assert_eq!(playlist.variants.len(), 2);
        assert_eq!(playlist.variants[0].bandwidth, 800_000);
        assert_eq!(playlist.variants[1].uri, "high.m3u8");

        let media = b"#EXTM3U\r\n#EXT-X-MAP:URI=\"init.mp4\"\r\n#EXTINF:10,\r\nseg1.m4s\r\n#EXTINF:10,\r\nseg2.m4s\r\n#EXT-X-ENDLIST\r\n";
        let playlist = parse_playlist(media).expect("a media playlist");
        assert_eq!(playlist.segments.len(), 2);
        assert_eq!(playlist.segments[0].map.as_deref(), Some("init.mp4"));
        assert!(!playlist.encrypted);
    }

    #[test]
    fn an_encrypted_playlist_is_flagged() {
        let key = b"#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n#EXTINF:10,\nseg.ts\n";
        assert!(parse_playlist(key).expect("a playlist").encrypted);
        let none = b"#EXTM3U\n#EXT-X-KEY:METHOD=NONE\n#EXTINF:10,\nseg.ts\n";
        assert!(!parse_playlist(none).expect("a playlist").encrypted);
    }

    #[test]
    fn a_playlist_with_byte_ranges_is_flagged() {
        let body = b"#EXTM3U\n#EXT-X-BYTERANGE:1000@0\n#EXTINF:10,\nseg.ts\n";
        assert!(parse_playlist(body).expect("a playlist").byte_ranges);
    }

    #[test]
    fn a_playlist_without_its_header_is_refused() {
        assert!(parse_playlist(b"#EXTINF:10,\nseg.ts\n").is_err());
    }
}
