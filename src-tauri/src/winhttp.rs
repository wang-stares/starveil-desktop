//! 最小化 WinHTTP 客户端：只依赖 Windows 自带的 WinHTTP，用于检查更新、测速与下载安装包。
//! 不引入额外运行时依赖，支持系统代理、HTTPS、手动跟随重定向、Range 请求与超时控制。

#![cfg(windows)]

use std::ffi::c_void;
use std::ptr::null_mut;

use url::Url;
use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY,
    WINHTTP_FLAG_REFRESH, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_CONNECT_TIMEOUT, WINHTTP_OPTION_RECEIVE_TIMEOUT,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_SEND_TIMEOUT, WINHTTP_QUERY_CONTENT_LENGTH,
    WINHTTP_QUERY_CONTENT_RANGE, WINHTTP_QUERY_CONTENT_TYPE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Handles {
    session: *mut c_void,
    connect: *mut c_void,
    request: *mut c_void,
}

impl Drop for Handles {
    fn drop(&mut self) {
        unsafe {
            if !self.request.is_null() {
                let _ = WinHttpCloseHandle(self.request);
            }
            if !self.connect.is_null() {
                let _ = WinHttpCloseHandle(self.connect);
            }
            if !self.session.is_null() {
                let _ = WinHttpCloseHandle(self.session);
            }
        }
    }
}

/// WinHTTP 在连接突变时 message() 可能为空，补一句可读的说明，避免错误提示只有冒号。
fn net_error(prefix: &str, err: &windows::core::Error) -> String {
    let message = err.message();
    let detail = message.trim();
    if detail.is_empty() {
        format!("{prefix}（连接中断或网络波动）")
    } else {
        format!("{prefix}：{detail}")
    }
}

/// 已完成响应头接收的 HTTP 响应；句柄在 Drop 时自动关闭。
pub struct Response {
    handles: Handles,
    status: u32,
    final_url: String,
}

impl Response {
    pub fn status(&self) -> u32 {
        self.status
    }

    pub fn final_url(&self) -> &str {
        &self.final_url
    }

    fn header(&self, query: u32) -> Option<String> {
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        let mut index = 0u32;
        let ok = unsafe {
            WinHttpQueryHeaders(
                self.handles.request,
                query,
                PCWSTR::null(),
                Some(buf.as_mut_ptr() as *mut c_void),
                &mut len,
                &mut index,
            )
        };
        if ok.is_err() {
            return None;
        }
        let chars = (len as usize / 2).min(buf.len());
        let text: String = String::from_utf16_lossy(&buf[..chars]);
        Some(text.trim_matches('\0').trim().to_string())
    }

    pub fn content_length(&self) -> Option<u64> {
        self.header(WINHTTP_QUERY_CONTENT_LENGTH)?.parse::<u64>().ok()
    }

    pub fn content_type(&self) -> Option<String> {
        self.header(WINHTTP_QUERY_CONTENT_TYPE)
    }

    pub fn content_range(&self) -> Option<String> {
        self.header(WINHTTP_QUERY_CONTENT_RANGE)
    }

    /// 读取下一块数据；返回 0 表示响应结束。
    pub fn read_chunk(&self, buf: &mut [u8]) -> Result<usize, String> {
        let mut available: u32 = 0;
        unsafe { WinHttpQueryDataAvailable(self.handles.request, &mut available) }
            .map_err(|e| net_error("读取网络数据失败", &e))?;
        if available == 0 {
            return Ok(0);
        }
        let want = available.min(buf.len() as u32);
        let mut read: u32 = 0;
        unsafe {
            WinHttpReadData(
                self.handles.request,
                buf.as_mut_ptr() as *mut c_void,
                want,
                &mut read,
            )
        }
        .map_err(|e| net_error("读取网络数据失败", &e))?;
        Ok(read as usize)
    }

    pub fn read_all_limited(&self, max_bytes: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = self.read_chunk(&mut buf)?;
            if n == 0 {
                break;
            }
            if out.len() + n > max_bytes {
                return Err("响应内容超过大小限制".into());
            }
            out.extend_from_slice(&buf[..n]);
        }
        Ok(out)
    }
}

fn query_status(request: *mut c_void) -> Result<u32, String> {
    let mut status: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    let mut index = 0u32;
    unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut len,
            &mut index,
        )
    }
    .map_err(|e| format!("读取 HTTP 状态码失败：{}", e.message()))?;
    Ok(status)
}

fn set_timeout(session: *mut c_void, option: u32, ms: u32) {
    let bytes = ms.to_le_bytes();
    unsafe {
        let _ = WinHttpSetOption(Some(session as *const c_void), option, Some(&bytes));
    }
}

fn request_once(
    url: &Url,
    extra_headers: &[(&str, &str)],
    connect_timeout_ms: u32,
    receive_timeout_ms: u32,
    use_system_proxy: bool,
) -> Result<Response, String> {
    let host = url.host_str().ok_or_else(|| "下载地址缺少主机名".to_string())?;
    let secure = url.scheme() == "https";
    let port = url.port_or_known_default().unwrap_or(if secure { 443 } else { 80 });
    let mut path = url.path().to_string();
    if path.is_empty() {
        path.push('/');
    }
    if let Some(q) = url.query() {
        path.push('?');
        path.push_str(q);
    }

    let agent = wide(&format!("StarVeil-Updater/{}", env!("CARGO_PKG_VERSION")));
    let access_type = if use_system_proxy {
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
    } else {
        WINHTTP_ACCESS_TYPE_NO_PROXY
    };
    let mut session = unsafe {
        WinHttpOpen(PCWSTR(agent.as_ptr()), access_type, PCWSTR::null(), PCWSTR::null(), 0)
    };
    if session.is_null() && use_system_proxy {
        session = unsafe {
            WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
    }
    if session.is_null() {
        return Err("无法初始化系统网络组件（WinHTTP）".into());
    }

    let mut handles = Handles { session, connect: null_mut(), request: null_mut() };
    set_timeout(session, WINHTTP_OPTION_CONNECT_TIMEOUT, connect_timeout_ms);
    set_timeout(session, WINHTTP_OPTION_SEND_TIMEOUT, connect_timeout_ms);
    set_timeout(session, WINHTTP_OPTION_RECEIVE_TIMEOUT, receive_timeout_ms);
    // 手动处理重定向，避免 301/302 丢弃 Range 头或跳过 HTTPS 校验。
    let never = 0u32.to_le_bytes();
    unsafe {
        let _ = WinHttpSetOption(
            Some(session as *const c_void),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&never),
        );
    }

    let host_w = wide(host);
    let connect = unsafe { WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0) };
    if connect.is_null() {
        return Err(format!("无法连接到 {}", host));
    }
    handles.connect = connect;

    let verb_w = wide("GET");
    let path_w = wide(&path);
    // 始终加 WINHTTP_FLAG_REFRESH：绕过 WinHTTP 本地响应缓存，检查更新不会拿到旧的 releases/latest。
    let mut flag_bits = WINHTTP_FLAG_REFRESH.0;
    if secure {
        flag_bits |= WINHTTP_FLAG_SECURE.0;
    }
    let flags = WINHTTP_OPEN_REQUEST_FLAGS(flag_bits);
    let request = unsafe {
        WinHttpOpenRequest(
            connect,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        )
    };
    if request.is_null() {
        return Err(format!("无法创建网络请求：{host}"));
    }
    handles.request = request;

    let mut header_text = String::new();
    let mut has_ua = false;
    let mut has_connection = false;
    for (k, v) in extra_headers {
        if k.eq_ignore_ascii_case("user-agent") {
            has_ua = true;
        }
        if k.eq_ignore_ascii_case("connection") {
            has_connection = true;
        }
        header_text.push_str(k);
        header_text.push_str(": ");
        header_text.push_str(v);
        header_text.push_str("\r\n");
    }
    if !has_ua {
        header_text.push_str(&format!(
            "User-Agent: StarVeil-Updater/{}\r\n",
            env!("CARGO_PKG_VERSION")
        ));
    }
    if !has_connection {
        header_text.push_str("Connection: close\r\n");
    }
    let header_w: Vec<u16> = header_text.encode_utf16().collect();

    unsafe { WinHttpSendRequest(request, Some(&header_w), None, 0, 0, 0) }
        .map_err(|e| format!("无法连接到 {}：{}", host, e.message()))?;
    unsafe { WinHttpReceiveResponse(request, null_mut()) }
        .map_err(|e| format!("等待 {} 响应超时或失败：{}", host, e.message()))?;

    let status = query_status(request)?;
    Ok(Response { handles, status, final_url: url.to_string() })
}

fn get_with_mode(
    url_str: &str,
    headers: &[(&str, &str)],
    connect_timeout_ms: u32,
    receive_timeout_ms: u32,
    use_system_proxy: bool,
) -> Result<Response, String> {
    let mut current = Url::parse(url_str).map_err(|e| format!("下载地址无效：{e}"))?;
    if !matches!(current.scheme(), "http" | "https") {
        return Err("仅支持 HTTP/HTTPS 下载地址".into());
    }
    for _ in 0..=6 {
        let resp =
            request_once(&current, headers, connect_timeout_ms, receive_timeout_ms, use_system_proxy)?;
        let status = resp.status();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(location) = resp.header(WINHTTP_QUERY_LOCATION) {
                let location = location.trim();
                if !location.is_empty() {
                    if let Ok(next) = current.join(location) {
                        if matches!(next.scheme(), "http" | "https") {
                            drop(resp);
                            current = next;
                            continue;
                        }
                    }
                }
            }
            return Err(format!("下载源返回了异常重定向（HTTP {status}）"));
        }
        return Ok(resp);
    }
    Err("下载源重定向次数过多".into())
}

/// 发起 GET 请求并跟随最多 6 次重定向，返回已收到响应头的响应对象。
/// 先走系统代理 / 自动配置；若连接层失败（例如系统代理失效或 PAC 异常），
/// 再用较短超时绕过系统代理直连重试一次，避免一条坏代理拖死所有下载线路。
pub fn get(
    url_str: &str,
    headers: &[(&str, &str)],
    connect_timeout_ms: u32,
    receive_timeout_ms: u32,
) -> Result<Response, String> {
    match get_with_mode(url_str, headers, connect_timeout_ms, receive_timeout_ms, true) {
        Ok(resp) => Ok(resp),
        Err(first_err) => {
            let direct_connect = connect_timeout_ms.min(2_500);
            let direct_receive = receive_timeout_ms.min(4_000);
            get_with_mode(url_str, headers, direct_connect, direct_receive, false).map_err(|_| first_err)
        }
    }
}