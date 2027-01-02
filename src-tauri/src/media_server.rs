//! 本地预览媒体服务：把预览代理视频 / 配乐通过 127.0.0.1 上的临时 HTTP 服务交给 WebView2。
//!
//! 为什么不用 Tauri 自带的 asset 协议：
//! - asset 协议在没有 Range 头的请求上会把整个文件读进内存再返回；
//! - 带 Range 的请求每次最多只返回 1MB 并整块缓存在内存里；
//! - 对 100MB+ 的视频，WebView2 的媒体管线需要标准的流式 HTTP + Range 才能稳定预读和拖动。
//!
//! 这里只监听本机回环地址，且只提供显式登记过的工程文件，不暴露任意路径。

use std::collections::HashMap;
use std::fs::File;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static SERVER: OnceLock<Result<String, String>> = OnceLock::new();
static FILES: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();
static PATH_TOKENS: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn files() -> &'static Mutex<HashMap<String, PathBuf>> {
    FILES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn path_tokens() -> &'static Mutex<HashMap<PathBuf, String>> {
    PATH_TOKENS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn ensure_server() -> Result<&'static str, String> {
    let slot = SERVER.get_or_init(|| {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("无法启动本地预览服务：{e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("无法读取本地预览服务端口：{e}"))?
            .port();
        thread::Builder::new()
            .name("starveil-media".into())
            .spawn(move || accept_loop(listener))
            .map_err(|e| format!("无法启动本地预览服务线程：{e}"))?;
        Ok(format!("http://127.0.0.1:{port}"))
    });
    match slot {
        Ok(base) => Ok(base.as_str()),
        Err(err) => Err(err.clone()),
    }
}

/// 为一个工程内的媒体文件登记本地流媒体地址；同一文件重复登记会复用 token。
pub fn url_for(path: &Path) -> Result<String, String> {
    let canonical = std::fs::canonicalize(path).map_err(|e| format!("预览文件不存在：{e}"))?;
    if !canonical.is_file() {
        return Err("预览文件不存在".into());
    }
    let base = ensure_server()?;
    {
        let tokens = path_tokens().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(token) = tokens.get(&canonical) {
            return Ok(format!("{base}/media/{token}"));
        }
    }
    let token = new_token(&canonical);
    {
        let mut tokens = path_tokens().lock().unwrap_or_else(|e| e.into_inner());
        // 两个线程同时为同一个文件登记时，后到的复用先到的 token。
        if let Some(existing) = tokens.get(&canonical) {
            return Ok(format!("{base}/media/{existing}"));
        }
        tokens.insert(canonical.clone(), token.clone());
    }
    {
        let mut map = files().lock().unwrap_or_else(|e| e.into_inner());
        map.insert(token.clone(), canonical);
    }
    Ok(format!("{base}/media/{token}"))
}

fn new_token(path: &Path) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let seed = now ^ seq.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut h1 = std::collections::hash_map::RandomState::new().build_hasher();
    h1.write_u64(seed);
    h1.write(path.as_os_str().to_string_lossy().as_bytes());
    let a = h1.finish();
    let mut h2 = std::collections::hash_map::RandomState::new().build_hasher();
    h2.write_u64(seed.rotate_left(17));
    h2.write_u64(seq);
    let b = h2.finish();
    format!("{a:016x}{b:016x}")
}

fn accept_loop(listener: TcpListener) {
    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let _ = thread::Builder::new()
                    .name("starveil-media-conn".into())
                    .spawn(move || {
                        let _ = handle_connection(stream);
                    });
            }
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RangeOutcome {
    /// 不是可识别的 bytes 范围，按没有 Range 处理。
    Ignore,
    /// 范围越界或无法满足，返回 416。
    Unsatisfiable,
    /// 闭区间 [start, end]。
    Valid(u64, u64),
}

fn parse_range(value: &str, len: u64) -> RangeOutcome {
    let value = value.trim();
    let spec = if let Some(rest) = value.strip_prefix("bytes=") {
        rest
    } else if let Some(rest) = value.strip_prefix("BYTES=") {
        rest
    } else {
        return RangeOutcome::Ignore;
    };
    let first = spec.split(',').next().unwrap_or("").trim();
    if first.is_empty() {
        return RangeOutcome::Unsatisfiable;
    }
    let Some((start_s, end_s)) = first.split_once('-') else {
        return RangeOutcome::Unsatisfiable;
    };
    let start_s = start_s.trim();
    let end_s = end_s.trim();
    if len == 0 {
        return RangeOutcome::Unsatisfiable;
    }
    if start_s.is_empty() {
        let Ok(suffix) = end_s.parse::<u64>() else {
            return RangeOutcome::Unsatisfiable;
        };
        if suffix == 0 {
            return RangeOutcome::Unsatisfiable;
        }
        let start = len.saturating_sub(suffix);
        return RangeOutcome::Valid(start, len - 1);
    }
    let Ok(start) = start_s.parse::<u64>() else {
        return RangeOutcome::Unsatisfiable;
    };
    if start >= len {
        return RangeOutcome::Unsatisfiable;
    }
    let end = if end_s.is_empty() {
        len - 1
    } else {
        match end_s.parse::<u64>() {
            Ok(v) => v.min(len - 1),
            Err(_) => return RangeOutcome::Unsatisfiable,
        }
    };
    if end < start {
        return RangeOutcome::Unsatisfiable;
    }
    RangeOutcome::Valid(start, end)
}

fn mime_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "flac" => "audio/flac",
        _ => "application/octet-stream",
    }
}

fn write_common_headers(buf: &mut String, content_type: &str) {
    buf.push_str(&format!("Content-Type: {content_type}\r\n"));
    buf.push_str("Accept-Ranges: bytes\r\n");
    buf.push_str("Access-Control-Allow-Origin: *\r\n");
    buf.push_str("Access-Control-Allow-Private-Network: true\r\n");
    buf.push_str("Access-Control-Expose-Headers: Content-Range, Accept-Ranges, Content-Length\r\n");
    buf.push_str("Cache-Control: no-store\r\n");
    buf.push_str("Connection: close\r\n");
}

fn respond_text(stream: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
    let mut head = format!("HTTP/1.1 {status}\r\n");
    head.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    head.push_str(&format!("Content-Length: {}\r\n", body.as_bytes().len()));
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn handle_connection(mut stream: TcpStream) -> io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(120)));
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    if request_line.len() > 8192 || request_line.contains('\0') {
        return respond_text(&mut stream, "400 Bad Request", "bad request");
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut range_header: Option<String> = None;
    let mut header_count = 0usize;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        header_count += 1;
        if header_count > 120 {
            return respond_text(&mut stream, "431 Request Header Fields Too Large", "too many headers");
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range_header = Some(value.trim().to_string());
            }
        }
    }

    if method == "OPTIONS" {
        let head = "HTTP/1.1 204 No Content\r\n\
Access-Control-Allow-Origin: *\r\n\
Access-Control-Allow-Private-Network: true\r\n\
Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\n\
Access-Control-Allow-Headers: Range\r\n\
Access-Control-Max-Age: 86400\r\n\
Connection: close\r\n\r\n";
        stream.write_all(head.as_bytes())?;
        return stream.flush();
    }

    if method != "GET" && method != "HEAD" {
        return respond_text(&mut stream, "405 Method Not Allowed", "method not allowed");
    }

    let raw_path = target.split('?').next().unwrap_or("");
    let token = match raw_path.strip_prefix("/media/") {
        Some(t) if !t.is_empty() && !t.contains('/') => t,
        _ => return respond_text(&mut stream, "404 Not Found", "not found"),
    };
    let path = {
        let map = files().lock().unwrap_or_else(|e| e.into_inner());
        map.get(token).cloned()
    };
    let Some(path) = path else {
        return respond_text(&mut stream, "404 Not Found", "not found");
    };
    let meta = match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => m,
        _ => return respond_text(&mut stream, "404 Not Found", "not found"),
    };
    let len = meta.len();
    let mime = mime_for(&path);

    let range = match range_header.as_deref() {
        Some(v) => parse_range(v, len),
        None => RangeOutcome::Ignore,
    };

    match range {
        RangeOutcome::Unsatisfiable => {
            let head = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\n\
Content-Range: bytes */{len}\r\n\
Accept-Ranges: bytes\r\n\
Access-Control-Allow-Origin: *\r\n\
Access-Control-Allow-Private-Network: true\r\n\
Content-Length: 0\r\n\
Connection: close\r\n\r\n"
            );
            stream.write_all(head.as_bytes())?;
            stream.flush()
        }
        RangeOutcome::Valid(start, end) => {
            let body_len = end.saturating_sub(start).saturating_add(1);
            let mut head = String::from("HTTP/1.1 206 Partial Content\r\n");
            write_common_headers(&mut head, mime);
            head.push_str(&format!("Content-Range: bytes {start}-{end}/{len}\r\n"));
            head.push_str(&format!("Content-Length: {body_len}\r\n"));
            head.push_str("\r\n");
            stream.write_all(head.as_bytes())?;
            if method == "HEAD" {
                return stream.flush();
            }
            let res = stream_file(&mut stream, &path, start, body_len);
            let _ = stream.flush();
            res
        }
        RangeOutcome::Ignore => {
            let mut head = String::from("HTTP/1.1 200 OK\r\n");
            write_common_headers(&mut head, mime);
            head.push_str(&format!("Content-Length: {len}\r\n"));
            head.push_str("\r\n");
            stream.write_all(head.as_bytes())?;
            if method == "HEAD" || len == 0 {
                return stream.flush();
            }
            let res = stream_file(&mut stream, &path, 0, len);
            let _ = stream.flush();
            res
        }
    }
}

fn stream_file(stream: &mut TcpStream, path: &Path, start: u64, len: u64) -> io::Result<()> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(start))?;
    let mut remaining = len;
    let mut buf = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = file.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_byte_ranges() {
        assert_eq!(parse_range("bytes=0-9", 100), RangeOutcome::Valid(0, 9));
        assert_eq!(parse_range("bytes=10-", 100), RangeOutcome::Valid(10, 99));
        assert_eq!(parse_range("bytes=-10", 100), RangeOutcome::Valid(90, 99));
        assert_eq!(parse_range("bytes=-500", 100), RangeOutcome::Valid(0, 99));
        assert_eq!(parse_range("bytes=90-500", 100), RangeOutcome::Valid(90, 99));
        assert_eq!(parse_range("bytes=100-", 100), RangeOutcome::Unsatisfiable);
        assert_eq!(parse_range("bytes=20-10", 100), RangeOutcome::Unsatisfiable);
        assert_eq!(parse_range("bytes=", 100), RangeOutcome::Unsatisfiable);
        assert_eq!(parse_range("items=0-1", 100), RangeOutcome::Ignore);
    }

    #[test]
    fn serves_range_requests_without_buffering_whole_file() {
        let mut path = std::env::temp_dir();
        path.push(format!("starveil-media-test-{}-{:?}.mp4", std::process::id(), thread::current().id()));
        let data: Vec<u8> = (0..200u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &data).unwrap();
        let url = url_for(&path).unwrap();
        assert!(url.starts_with("http://127.0.0.1:"));
        let addr = url.trim_start_matches("http://").split('/').next().unwrap().to_string();
        let token = url.rsplit('/').next().unwrap().to_string();
        {
            let mut stream = TcpStream::connect(&addr).unwrap();
            let req = format!("GET /media/{token} HTTP/1.1\r\nHost: 127.0.0.1\r\nRange: bytes=10-19\r\n\r\n");
            stream.write_all(req.as_bytes()).unwrap();
            let mut resp = Vec::new();
            stream.read_to_end(&mut resp).unwrap();
            let split = resp.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let head = String::from_utf8_lossy(&resp[..split]);
            let body = &resp[split + 4..];
            assert!(head.starts_with("HTTP/1.1 206 Partial Content"), "{head}");
            assert!(head.contains("Content-Range: bytes 10-19/200"), "{head}");
            assert!(head.contains("Content-Length: 10"), "{head}");
            assert!(head.contains("Access-Control-Allow-Origin: *"), "{head}");
            assert_eq!(body, &data[10..20]);
        }
        {
            let mut stream = TcpStream::connect(&addr).unwrap();
            let req = format!("HEAD /media/{token} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
            stream.write_all(req.as_bytes()).unwrap();
            let mut resp = Vec::new();
            stream.read_to_end(&mut resp).unwrap();
            let split = resp.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let head = String::from_utf8_lossy(&resp[..split]);
            let body = &resp[split + 4..];
            assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
            assert!(head.contains("Content-Length: 200"), "{head}");
            assert!(body.is_empty());
        }
        let _ = std::fs::remove_file(&path);
    }
}
