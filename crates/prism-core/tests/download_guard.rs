use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use prism_core::{
    download_file, inspect_download, inspect_download_with_request, DownloadOptions, PrismError,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Clone)]
struct MockResponse {
    status: u16,
    reason: &'static str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl MockResponse {
    fn new(status: u16, reason: &'static str, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            reason,
            headers: vec![("Content-Type".to_string(), content_type.to_string())],
            body: body.into(),
        }
    }

    fn ok(content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        Self::new(200, "OK", content_type, body)
    }

    fn header(mut self, key: &str, value: impl Into<String>) -> Self {
        self.headers.push((key.to_string(), value.into()));
        self
    }
}

fn spawn_mock_server<F>(handler: F) -> String
where
    F: Fn(&str, &str, &HashMap<String, String>) -> MockResponse + Send + Sync + 'static,
{
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std_listener.set_nonblocking(true).unwrap();
    let addr = std_listener.local_addr().unwrap();
    let handler = Arc::new(handler);

    tokio::spawn(async move {
        let listener = TcpListener::from_std(std_listener).unwrap();
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let handler = handler.clone();
            tokio::spawn(async move {
                let Some((method, path, headers)) = read_request(&mut stream).await else {
                    return;
                };
                let resp = handler(&method, &path, &headers);
                let mut head = format!(
                    "HTTP/1.1 {} {}\r\nConnection: close\r\n",
                    resp.status, resp.reason
                );
                for (key, value) in &resp.headers {
                    head.push_str(&format!("{key}: {value}\r\n"));
                }
                let has_len = resp
                    .headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("content-length"));
                if !has_len {
                    head.push_str(&format!("Content-Length: {}\r\n", resp.body.len()));
                }
                head.push_str("\r\n");
                let _ = stream.write_all(head.as_bytes()).await;
                if method != "HEAD" {
                    let _ = stream.write_all(&resp.body).await;
                }
            });
        }
    });

    format!("http://{addr}")
}

async fn read_request(
    stream: &mut tokio::net::TcpStream,
) -> Option<(String, String, HashMap<String, String>)> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..pos]);
            let mut lines = head.lines();
            let request_line = lines.next()?;
            let mut parts = request_line.split_whitespace();
            let method = parts.next()?.to_string();
            let target = parts.next()?.to_string();
            let mut headers = HashMap::new();
            for line in lines {
                if let Some((key, value)) = line.split_once(':') {
                    headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
                }
            }
            let content_length = headers
                .get("content-length")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let body_start = pos + 4;
            while buf.len() < body_start + content_length {
                let n = stream.read(&mut tmp).await.ok()?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            let body = String::from_utf8_lossy(&buf[body_start..buf.len().min(body_start + content_length)])
                .to_string();
            headers.insert("__body".to_string(), body);
            return Some((method, target, headers));
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    }
}

fn temp_dir(label: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "prism-download-guard-{}-{}-{}",
        std::process::id(),
        label,
        n
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn parse_range(range: &str, total: usize) -> Option<(usize, usize)> {
    let spec = range.trim().strip_prefix("bytes=")?;
    let (start, end) = spec.split_once('-')?;
    let start: usize = start.trim().parse().ok()?;
    let end: usize = if end.trim().is_empty() {
        total.saturating_sub(1)
    } else {
        end.trim().parse().ok()?
    };
    if start >= total || end < start {
        return None;
    }
    Some((start, end.min(total - 1)))
}

fn sample_bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

#[tokio::test]
async fn browser_handoff_rejects_html_challenge_page_instead_of_saving_junk() {
    let html = r#"<!DOCTYPE html>
<html><head><title>dummyfiles</title>
<script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer></script>
</head><body><div class="cf-turnstile" data-sitekey="test"></div></body></html>"#
        .as_bytes()
        .to_vec();

    let base = spawn_mock_server({
        let html = html.clone();
        move |_method, path, _headers| {
            if path == "/download/file" {
                MockResponse::new(302, "Found", "text/html", b"<html>moved</html>".to_vec())
                    .header("Location", "/de/")
            } else {
                MockResponse::ok("text/html; charset=utf-8", html.clone())
            }
        }
    });

    let url = format!("{base}/download/file");
    let info = inspect_download(&url, None, None, Some("file"), true)
        .await
        .unwrap();
    assert!(!info.downloadable);
    assert!(info.is_html);
    let reason = info.reason.unwrap_or_default();
    assert!(
        reason.to_lowercase().contains("verification") || reason.to_lowercase().contains("turnstile"),
        "unexpected reason: {reason}"
    );

    // Non-strict (context menu / popup) should also refuse a challenge page aimed at a binary/extensionless file.
    let non_strict = inspect_download(&url, None, None, Some("file"), false)
        .await
        .unwrap();
    assert!(!non_strict.downloadable);

    let dir = temp_dir("challenge");
    let output = dir.join("file");
    let mut opts = DownloadOptions::new(&url);
    opts.output_path = Some(output.clone());
    let err = download_file(opts).await.unwrap_err();
    assert!(
        matches!(err, PrismError::Blocked(_)),
        "expected Blocked error, got {err}"
    );
    assert!(!output.exists(), "challenge HTML must not be saved as the download");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn extensionless_html_without_markers_is_blocked_for_downloads_but_allowed_as_html() {
    let html = b"<!doctype html><html><body><h1>Login required</h1></body></html>".to_vec();
    let base = spawn_mock_server({
        let html = html.clone();
        move |_method, _path, _headers| MockResponse::ok("text/html", html.clone())
    });
    let url = format!("{base}/page");

    let info = inspect_download(&url, None, None, Some("file"), true)
        .await
        .unwrap();
    assert!(!info.downloadable);

    let dir = temp_dir("plain-html");
    let blocked_path = dir.join("file");
    let mut opts = DownloadOptions::new(&url);
    opts.output_path = Some(blocked_path.clone());
    let err = download_file(opts).await.unwrap_err();
    assert!(matches!(err, PrismError::Blocked(_)));
    assert!(!blocked_path.exists());

    // An explicit .html target is allowed so "Download with Prism" can still save web pages.
    let page_path = dir.join("page.html");
    let mut opts = DownloadOptions::new(&url);
    opts.output_path = Some(page_path.clone());
    let res = download_file(opts).await.unwrap();
    assert_eq!(res.bytes_written, html.len() as u64);
    assert_eq!(std::fs::read(&page_path).unwrap(), html);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn html_disguised_as_binary_with_challenge_marker_is_blocked() {
    let html = b"<!doctype html><html><body><div class=\"cf-turnstile\"></div>Please verify you are human</body></html>".to_vec();
    let base = spawn_mock_server({
        let html = html.clone();
        move |_method, _path, _headers| {
            MockResponse::ok("application/octet-stream", html.clone())
        }
    });
    let url = format!("{base}/download/file");

    let info = inspect_download(&url, None, None, Some("file.pdf"), true)
        .await
        .unwrap();
    assert!(!info.downloadable);
    assert!(info.is_html);

    let dir = temp_dir("disguised");
    let output = dir.join("file.pdf");
    let mut opts = DownloadOptions::new(&url);
    opts.output_path = Some(output.clone());
    let err = download_file(opts).await.unwrap_err();
    assert!(matches!(err, PrismError::Blocked(_)));
    assert!(!output.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn post_handoff_replays_form_body_and_downloads_file() {
    let payload = Arc::new(sample_bytes(64 * 1024));
    let base = spawn_mock_server({
        let payload = payload.clone();
        move |method, path, headers| {
            if path != "/download/file" {
                return MockResponse::new(404, "Not Found", "text/plain", b"not found".to_vec());
            }
            if method == "POST" {
                let body = headers.get("__body").map(String::as_str).unwrap_or("");
                let ct_ok = headers
                    .get("content-type")
                    .map(|v| v.starts_with("application/x-www-form-urlencoded"))
                    .unwrap_or(false);
                let cookie_ok = headers
                    .get("cookie")
                    .map(|v| v == "sess=xyz")
                    .unwrap_or(false);
                let referer_ok = headers
                    .get("referer")
                    .map(|v| v == "https://dummyfiles.dev/en/")
                    .unwrap_or(false);
                if body == "size=1MB&type=bin&_token=abc" && ct_ok && cookie_ok && referer_ok {
                    return MockResponse::ok("application/pdf", payload.as_ref().clone())
                        .header("Content-Disposition", "attachment; filename=\"dummy-1MB.pdf\"");
                }
                return MockResponse::new(
                    419,
                    "Authentication Timeout",
                    "text/html",
                    b"<html>csrf mismatch</html>".to_vec(),
                );
            }
            MockResponse::ok(
                "text/html; charset=utf-8",
                b"<!doctype html><html><body><div class=\"cf-turnstile\"></div>Please verify you are human</body></html>"
                    .to_vec(),
            )
        }
    });
    let url = format!("{base}/download/file");

    // A plain GET only sees the challenge page and must be declined.
    let get_info = inspect_download(&url, None, None, Some("dummy-1MB.pdf"), true)
        .await
        .unwrap();
    assert!(!get_info.downloadable);

    // Replaying the captured form POST resolves to the actual file.
    let info = inspect_download_with_request(
        &url,
        Some("https://dummyfiles.dev/en/"),
        Some("sess=xyz"),
        Some("dummy-1MB.pdf"),
        true,
        "POST",
        Some("size=1MB&type=bin&_token=abc"),
        Some("application/x-www-form-urlencoded"),
    )
    .await
    .unwrap();
    assert!(info.downloadable);
    assert_eq!(info.suggested_filename.as_deref(), Some("dummy-1MB.pdf"));

    let dir = temp_dir("post-replay");
    let output = dir.join("dummy-1MB.pdf");
    let mut opts = DownloadOptions::new(&url);
    opts.output_path = Some(output.clone());
    opts.referrer = Some("https://dummyfiles.dev/en/".to_string());
    opts.cookies = Some("sess=xyz".to_string());
    opts.method = "POST".to_string();
    opts.body = Some("size=1MB&type=bin&_token=abc".to_string());
    opts.content_type = Some("application/x-www-form-urlencoded".to_string());

    let res = download_file(opts).await.unwrap();
    assert_eq!(res.bytes_written, payload.len() as u64);
    assert_eq!(std::fs::read(&output).unwrap(), payload.as_ref().clone());
    assert_eq!(res.used_segments, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn forwards_browser_cookies_and_referrer_and_uses_multiple_segments() {
    let payload = Arc::new(sample_bytes(200_000));
    let seen_cookie = Arc::new(AtomicUsize::new(0));
    let seen_referer = Arc::new(AtomicUsize::new(0));

    let base = spawn_mock_server({
        let payload = payload.clone();
        let seen_cookie = seen_cookie.clone();
        let seen_referer = seen_referer.clone();
        move |_method, _path, headers| {
            let cookie_ok = headers
                .get("cookie")
                .map(|v| v == "session=abc123; theme=dark")
                .unwrap_or(false);
            let referer_ok = headers
                .get("referer")
                .map(|v| v == "https://example.test/files")
                .unwrap_or(false);
            if !cookie_ok || !referer_ok {
                return MockResponse::new(403, "Forbidden", "text/plain", b"forbidden".to_vec());
            }
            seen_cookie.fetch_add(1, Ordering::Relaxed);
            seen_referer.fetch_add(1, Ordering::Relaxed);

            if let Some(range) = headers.get("range") {
                let Some((start, end)) = parse_range(range, payload.len()) else {
                    return MockResponse::new(416, "Range Not Satisfiable", "text/plain", Vec::new());
                };
                return MockResponse::new(
                    206,
                    "Partial Content",
                    "application/pdf",
                    payload[start..=end].to_vec(),
                )
                .header("Accept-Ranges", "bytes")
                .header("Content-Range", format!("bytes {start}-{end}/{}", payload.len()))
                .header("ETag", "\"test-etag\"");
            }

            MockResponse::ok("application/pdf", payload.as_ref().clone())
                .header("Accept-Ranges", "bytes")
                .header("ETag", "\"test-etag\"")
        }
    });

    let url = format!("{base}/report.pdf");
    let dir = temp_dir("auth-ranges");
    let output = dir.join("report.pdf");
    let mut opts = DownloadOptions::new(&url);
    opts.output_path = Some(output.clone());
    opts.referrer = Some("https://example.test/files".to_string());
    opts.cookies = Some("session=abc123; theme=dark".to_string());
    opts.connections = 2;
    opts.min_segment_size = 64 * 1024;

    let res = download_file(opts).await.unwrap();
    assert_eq!(res.bytes_written, payload.len() as u64);
    assert!(res.used_segments >= 2, "expected segmented download, got {}", res.used_segments);
    assert_eq!(std::fs::read(&output).unwrap(), payload.as_ref().clone());
    assert!(seen_cookie.load(Ordering::Relaxed) > 0);
    assert!(seen_referer.load(Ordering::Relaxed) > 0);
    let _ = std::fs::remove_dir_all(&dir);
}
