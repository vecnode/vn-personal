//! A pure-Rust media downloader for links that expose a file, an HTML5 video, or HLS.
//!
//! There is no `yt-dlp`, no ffmpeg, no browser and no third-party service. The transport is
//! `rustls` with the RustCrypto provider (no C library), the page is read with `scraper`,
//! and the bytes are written straight to the Desktop. What this cannot do is a site whose
//! player needs JavaScript, a signature, or DRM: those are reported, not guessed.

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
    let playlist = m3u8_rs::parse_playlist_res(body)
        .map_err(|error| anyhow::anyhow!("the HLS playlist could not be read: {error:?}"))?;
    let mut media_base = base.clone();
    let media = match playlist {
        m3u8_rs::Playlist::MasterPlaylist(master) => {
            let variant = master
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
            match m3u8_rs::parse_playlist_res(&body) {
                Ok(m3u8_rs::Playlist::MediaPlaylist(media)) => media,
                _ => bail!("the variant is not a media playlist"),
            }
        }
        m3u8_rs::Playlist::MediaPlaylist(media) => media,
    };
    if media.segments.is_empty() {
        bail!("the HLS playlist has no segments");
    }
    if media.segments.iter().any(|segment| segment.byte_range.is_some()) {
        bail!("this HLS playlist uses byte ranges; it is not supported");
    }
    if media.segments.iter().any(|segment| {
        segment
            .key
            .as_ref()
            .is_some_and(|key| key.method != m3u8_rs::KeyMethod::None)
    }) {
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
        urls.push(map.uri.clone());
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

/// Find the media URL an HTML page names.
fn extract_media(body: &[u8], base: &Url) -> anyhow::Result<Url> {
    let text = String::from_utf8_lossy(body);
    let document = scraper::Html::parse_document(&text);
    let selectors = [
        ("meta[property=\"og:video\"]", "content"),
        ("meta[property=\"og:video:url\"]", "content"),
        ("meta[property=\"og:video:secure_url\"]", "content"),
        ("meta[itemprop=\"contentUrl\"]", "content"),
        ("meta[name=\"twitter:player:stream\"]", "content"),
        ("video[src]", "src"),
        ("video source[src]", "src"),
        ("audio[src]", "src"),
        ("source[src]", "src"),
        ("a[href$=\".mp4\"]", "href"),
        ("link[rel=\"alternate\"][type=\"application/x-mpegURL\"]", "href"),
    ];
    for (selector, attribute) in selectors {
        let Ok(selector) = scraper::Selector::parse(selector) else {
            continue;
        };
        for element in document.select(&selector) {
            let Some(value) = element.value().attr(attribute) else {
                continue;
            };
            if value.trim().is_empty() {
                continue;
            }
            if value.starts_with("blob:") || value.starts_with("data:") || value.starts_with("javascript:") {
                continue;
            }
            if let Ok(url) = base.join(value)
                && matches!(url.scheme(), "http" | "https")
            {
                return Ok(url);
            }
        }
    }
    bail!("this page names no video or audio file; sites that need JavaScript or DRM are not supported")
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
}
