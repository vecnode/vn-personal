//! The downloader's machine half: one TLS socket, one address policy, one bounded body.
//!
//! Everything about *what* a link contains — the HTML player scan, the HLS playlist, the
//! ISO-BMFF box walk, the naming rules and the caps — lives in [`vn_media`]. What lives here
//! is the part that must not be shared with a test server or a future loopback host: how a
//! request is made. This module resolves a name once, refuses every address that is not
//! public, connects to an address it validated, revalidates every redirect, and carries one
//! TLS stack — `rustls` with the RustCrypto provider, so no C library is linked.
//!
//! The policy is a [`vn_media::Fetch`] implementation, which is the seam the media crate
//! asks through. A page therefore cannot talk vn-media into fetching a `file:` URL or a
//! private address: the request never leaves this module.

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
use vn_media::{Fetch, FetchError, MediaError, PageError};
use vnp_core::state::MediaReport;

/// The largest text answer that will be read into memory, such as GitHub's JSON.
const MAX_DOCUMENT_BYTES: u64 = 4 * 1024 * 1024;

/// How many redirects are followed.
const MAX_REDIRECTS: usize = 5;

/// A response whose body has not been read yet.
struct Response {
    url: Url,
    status: u16,
    headers: Vec<(String, String)>,
    reader: Box<dyn Read + Send>,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// The one transport this application downloads with.
pub struct Http;

impl Fetch for Http {
    fn get(
        &self,
        url: &Url,
        headers: &[(&str, &str)],
        cancel: &AtomicBool,
    ) -> Result<vn_media::Response, FetchError> {
        let response = open_with_headers(url.clone(), cancel, headers)?;
        Ok(vn_media::Response {
            url: response.url,
            status: response.status,
            headers: response.headers,
            body: response.reader,
        })
    }
}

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
    variant: Option<usize>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> anyhow::Result<PathBuf> {
    let settings = vn_media::Settings {
        variant,
        ..vn_media::Settings::default()
    };
    let downloaded =
        vn_media::download(&Http, url, out_dir, &settings, cancel, progress).map_err(anyhow_from_media)?;
    Ok(downloaded.path)
}

/// Inspect a link without downloading it.
///
/// The report is the media crate's; the transport rules are this module's, so a probe cannot
/// reach an address the downloader would refuse. The page's own shape is
/// [`vnp_core::state::MediaReport`], mapped here so the interface never depends on the
/// engine's types.
///
/// # Errors
///
/// The URL is not http(s), the host is not public, the page names no media, or the container
/// cannot be read.
pub fn probe(url: &str, cancel: &AtomicBool) -> anyhow::Result<MediaReport> {
    let report = vn_media::probe(&Http, url, cancel, &vn_media::ProbeSettings::default())
        .map_err(anyhow_from_media)?;
    Ok(MediaReport {
        host: report.url.host_str().map_or_else(
            || report.url.as_str().to_owned(),
            |host| {
                report
                    .url
                    .port()
                    .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))
            },
        ),
        container: report.container.clone().unwrap_or_else(|| "—".to_owned()),
        size: report.size,
        duration: report.duration.map(vn_media::probe::clock),
        tracks: report
            .tracks
            .iter()
            .map(|track| {
                let mut line = format!("{} · {}", track.kind.label(), track.codec);
                if let (Some(width), Some(height)) = (track.width, track.height) {
                    line.push_str(&format!(" · {width}×{height}"));
                }
                if track.encrypted {
                    line.push_str(" · cifrado");
                }
                line
            })
            .collect(),
        variants: report.variants.iter().map(vn_media::Variant::summary).collect(),
        warnings: report.warnings.iter().map(ToString::to_string).collect(),
        refused: report.refuses_download(),
    })
}

/// Fetch a small text answer, such as the GitHub API's JSON.
///
/// # Errors
///
/// The URL is not http(s), the host is not public, the answer is not UTF-8, or the transfer
/// fails.
pub fn get_text(url: &str, headers: &[(&str, &str)], cancel: &AtomicBool) -> anyhow::Result<String> {
    let parsed = Url::parse(url).with_context(|| format!("not a URL: {url}"))?;
    let mut response = open_with_headers(parsed, cancel, headers).map_err(anyhow_from_fetch)?;
    let body = read_limited(&mut response.reader, MAX_DOCUMENT_BYTES, cancel)?;
    String::from_utf8(body).context("the answer is not UTF-8")
}

/// A media error as the `anyhow` chain a job reports.
///
/// The page refusals are the engine's typed variants; the rest of the error is the
/// transport's own sentence. They are translated here, at the boundary the window reads,
/// because a person looking at a Portuguese page should not have to parse English to learn
/// why a link did not open.
fn anyhow_from_media(error: MediaError) -> anyhow::Error {
    match &error {
        MediaError::Page(page) => anyhow::anyhow!("{}", page_message(*page)),
        _ => anyhow::anyhow!("{error}"),
    }
}

/// Why a page did not yield a file, in the words the page shows.
fn page_message(page: PageError) -> &'static str {
    match page {
        PageError::NoElement => "Esta página não indica nenhum ficheiro de vídeo ou áudio.",
        PageError::ScriptPlayer => {
            "Esta página constrói o leitor em JavaScript; não há um ficheiro para descarregar."
        }
        PageError::InlineOnly => {
            "Esta página reproduz um ficheiro interno (blob), que não tem endereço para descarregar."
        }
        PageError::Drm => {
            "Esta página protege o leitor com DRM — ou constrói-o em JavaScript, como o \
             YouTube. A aplicação não contorna DRM nem executa o leitor."
        }
        PageError::NotFetchable => "Esta página indica um endereço que não é http nem https.",
        PageError::NotText => "A página não é um documento legível.",
    }
}

/// A transport error as the `anyhow` chain a job reports.
fn anyhow_from_fetch(error: FetchError) -> anyhow::Error {
    anyhow::anyhow!("{error}")
}

/// Open a URL, following redirects, and return the response with an unread body.
fn open_with_headers(
    mut url: Url,
    cancel: &AtomicBool,
    headers: &[(&str, &str)],
) -> Result<Response, FetchError> {
    for _ in 0..=MAX_REDIRECTS {
        if cancel.load(Ordering::Relaxed) {
            return Err(FetchError::Cancelled);
        }
        if !matches!(url.scheme(), "http" | "https") {
            return Err(FetchError::Blocked {
                url: url.to_string(),
                reason: "only http and https can be fetched".to_owned(),
            });
        }
        let response = request(&url, headers)?;
        if matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            let Some(location) = response.header("location") else {
                return Err(FetchError::Request {
                    url: url.to_string(),
                    message: "the server redirected without a Location header".to_owned(),
                });
            };
            url = url.join(location).map_err(|error| FetchError::Request {
                url: url.to_string(),
                message: format!("the redirect target is not a URL: {error}"),
            })?;
            if !matches!(url.scheme(), "http" | "https") {
                return Err(FetchError::Blocked {
                    url: url.to_string(),
                    reason: "the redirect left http(s)".to_owned(),
                });
            }
            continue;
        }
        if !(200..300).contains(&response.status) {
            return Err(FetchError::Status {
                url: url.to_string(),
                status: response.status,
            });
        }
        return Ok(response);
    }
    Err(FetchError::Request {
        url: url.to_string(),
        message: "too many redirects".to_owned(),
    })
}

/// Send one GET and read the status line and headers.
fn request(url: &Url, extra: &[(&str, &str)]) -> Result<Response, FetchError> {
    let host = url.host_str().ok_or_else(|| FetchError::Request {
        url: url.to_string(),
        message: "the URL has no host".to_owned(),
    })?;
    let port = url.port_or_known_default().ok_or_else(|| FetchError::Request {
        url: url.to_string(),
        message: "the URL has no port".to_owned(),
    })?;
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|error| FetchError::Request {
            url: url.to_string(),
            message: format!("could not resolve {host}: {error}"),
        })?
        .filter(|address| is_public(address.ip()))
        .collect();
    if addresses.is_empty() {
        return Err(FetchError::Blocked {
            url: url.to_string(),
            reason: format!("a private, loopback or reserved address for {host}"),
        });
    }
    let mut connected = None;
    for address in &addresses {
        if let Ok(tcp) = TcpStream::connect_timeout(address, Duration::from_secs(15)) {
            connected = Some(tcp);
            break;
        }
    }
    let tcp = connected.ok_or_else(|| FetchError::Request {
        url: url.to_string(),
        message: format!("could not connect to {host}"),
    })?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(30)));

    let mut stream = if url.scheme() == "https" {
        let config = tls_config().map_err(|error| FetchError::Request {
            url: url.to_string(),
            message: format!("{error:#}"),
        })?;
        let server_name = ServerName::try_from(host.to_owned()).map_err(|error| FetchError::Request {
            url: url.to_string(),
            message: format!("{host} is not a valid TLS name: {error}"),
        })?;
        let connection = ClientConnection::new(config, server_name).map_err(|error| FetchError::Request {
            url: url.to_string(),
            message: format!("could not start TLS with {host}: {error}"),
        })?;
        Box::new(StreamOwned::new(connection, tcp)) as Box<dyn ReadWrite + Send>
    } else {
        Box::new(tcp) as Box<dyn ReadWrite + Send>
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
    .map_err(|error| FetchError::Request {
        url: url.to_string(),
        message: format!("could not send the request: {error}"),
    })?;
    for (name, value) in extra {
        if name.contains(['\r', '\n', ':']) || value.contains(['\r', '\n']) {
            return Err(FetchError::Blocked {
                url: url.to_string(),
                reason: "a header contains a forbidden character".to_owned(),
            });
        }
        write!(stream, "{name}: {value}\r\n").map_err(|error| FetchError::Request {
            url: url.to_string(),
            message: format!("could not send a header: {error}"),
        })?;
    }
    write!(stream, "Connection: close\r\n\r\n").map_err(|error| FetchError::Request {
        url: url.to_string(),
        message: format!("could not send the request: {error}"),
    })?;

    let (status, headers) = read_headers(&mut stream).map_err(|error| FetchError::Request {
        url: url.to_string(),
        message: format!("{error:#}"),
    })?;
    let chunked = headers
        .iter()
        .any(|(name, value)| name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked"));
    let stream: Box<dyn Read + Send> = stream;
    let reader: Box<dyn Read + Send> = if chunked {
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
    inner: BufReader<Box<dyn Read + Send>>,
    remaining: usize,
    done: bool,
    needs_crlf: bool,
}

impl ChunkedReader {
    fn new(inner: Box<dyn Read + Send>) -> Self {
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
    fn a_chunked_body_is_decoded() {
        let body = b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n";
        let mut reader = ChunkedReader::new(Box::new(std::io::Cursor::new(body.to_vec())));
        let mut text = String::new();
        reader.read_to_string(&mut text).expect("the body");
        assert_eq!(text, "Wikipedia");
    }

    #[test]
    fn a_header_cannot_inject_a_request_line() {
        let error = open_with_headers(
            Url::parse("https://example.com/").expect("a URL"),
            &AtomicBool::new(false),
            &[("X-Test", "a\r\nHost: evil")],
        )
        .err()
        .expect("a refusal");
        assert!(matches!(error, FetchError::Blocked { .. }), "{error}");
    }

    #[test]
    fn every_page_refusal_is_explained_in_the_pages_language() {
        for page in [
            PageError::NoElement,
            PageError::ScriptPlayer,
            PageError::InlineOnly,
            PageError::Drm,
            PageError::NotFetchable,
            PageError::NotText,
        ] {
            assert!(!page_message(page).is_empty());
        }
        assert!(
            page_message(PageError::Drm).contains("YouTube"),
            "the DRM refusal names the case a person meets most"
        );
    }

    #[test]
    fn a_scheme_that_is_not_http_is_never_requested() {
        let error = open_with_headers(
            Url::parse("file:///etc/passwd").expect("a URL"),
            &AtomicBool::new(false),
            &[],
        )
        .err()
        .expect("a refusal");
        assert!(matches!(error, FetchError::Blocked { .. }), "{error}");
    }
}
