use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Mutex};

use crate::config::RouteEntry;
use crate::error::{Result, SecoError};
use crate::netstack::NetStackHandle;

trait ProxyStreamIo: AsyncRead + AsyncWrite {}
impl<T: AsyncRead + AsyncWrite + ?Sized> ProxyStreamIo for T {}
type BoxedIo = Pin<Box<dyn ProxyStreamIo + Send>>;

const OPEN_STREAM_TIMEOUT: Duration = Duration::from_secs(20);
const HTTP_TOTAL_TIMEOUT: Duration = Duration::from_secs(90);

pub struct ProxyHandle {
    pub listen_addr: SocketAddr,
    stop_tx: watch::Sender<bool>,
    task: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
}

impl ProxyHandle {
    pub fn stop(&self) {
        let _ = self.stop_tx.send(true);
        if let Ok(mut g) = self.task.try_lock() {
            if let Some(t) = g.take() {
                t.abort();
            }
        }
    }
}

impl Drop for ProxyHandle {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
        if let Ok(mut g) = self.task.try_lock() {
            if let Some(t) = g.take() {
                t.abort();
            }
        }
    }
}

#[derive(Clone)]
pub struct AccessPolicy {
    pub tunnel_cidrs: Vec<RouteEntry>,
    pub log: Arc<dyn Fn(String) + Send + Sync>,
}

pub fn cidr_list_contains(cidrs: &[RouteEntry], ip: Ipv4Addr) -> bool {
    cidrs.iter().any(|r| {
        let mask = if r.prefix_len == 0 { 0 } else { u32::MAX << (32 - r.prefix_len.min(32)) };
        (u32::from(ip) & mask) == (u32::from(r.addr) & mask)
    })
}

async fn connect_direct(host: &str, port: u16, listen_port: u16) -> Result<BoxedIo> {
    let addrs: Vec<SocketAddr> = tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host, port)))
        .await
        .map_err(|_| SecoError::Timeout(format!("直连解析 {host} 超时")))??
        .filter(|sa| sa.ip().is_ipv4())
        .collect();
    for sa in &addrs {
        if sa.ip().is_loopback() && sa.port() == listen_port {
            return Err(SecoError::Config("拒绝连接到代理监听端口自身（防止回环）".into()));
        }
    }
    let s = tokio::time::timeout(Duration::from_secs(10), tokio::net::TcpStream::connect(&addrs[..]))
        .await
        .map_err(|_| SecoError::Timeout(format!("本机直连 {host}:{port} 超时")))??;
    s.set_nodelay(true).ok();
    Ok(Box::pin(s))
}

async fn open_rule_split_stream(
    stack: &Arc<NetStackHandle>,
    rules: &[RouteEntry],
    host: &str,
    port: u16,
    listen_port: u16,
) -> Result<BoxedIo> {
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<Ipv4Addr>() {
        if cidr_list_contains(rules, ip) {
            let inner = stack.connect_tcp(SocketAddr::new(IpAddr::V4(ip), port)).await?;
            return Ok(Box::pin(inner));
        }
        return connect_direct(&ip.to_string(), port, listen_port).await;
    }

    if cidr_list_contains(rules, Ipv4Addr::new(0, 0, 0, 0)) {
        let ip = stack.resolve_ipv4(host).await?;
        let inner = stack.connect_tcp(SocketAddr::new(IpAddr::V4(ip), port)).await?;
        return Ok(Box::pin(inner));
    }

    let local_res = tokio::time::timeout(Duration::from_secs(4), tokio::net::lookup_host((host, port))).await;
    if let Ok(Ok(iter)) = local_res {
        let addrs: Vec<SocketAddr> = iter.filter(|sa| sa.ip().is_ipv4()).collect();
        if let Some(hit) = addrs.iter().find(|sa| match sa.ip() {
            IpAddr::V4(v4) => cidr_list_contains(rules, v4),
            IpAddr::V6(_) => false,
        }) {
            let inner = stack.connect_tcp(*hit).await?;
            return Ok(Box::pin(inner));
        }
        if !addrs.is_empty() {
            if addrs.iter().any(|sa| sa.ip().is_loopback() && sa.port() == listen_port) {
                return Err(SecoError::Config("拒绝连接到代理监听端口自身（防止回环）".into()));
            }
            if let Ok(s) = tokio::time::timeout(Duration::from_secs(8), tokio::net::TcpStream::connect(&addrs[..])).await {
                let s = s?;
                s.set_nodelay(true).ok();
                return Ok(Box::pin(s));
            }
        }
    }

    match stack.resolve_ipv4(host).await {
        Ok(ip) => {
            let inner = stack.connect_tcp(SocketAddr::new(IpAddr::V4(ip), port)).await?;
            Ok(Box::pin(inner))
        }
        Err(e) => Err(SecoError::Protocol(format!("目标域名 {host} 本地与隧道内均解析失败: {e}"))),
    }
}

async fn open_stream(
    stack: &Arc<NetStackHandle>,
    policy: &AccessPolicy,
    host: &str,
    port: u16,
    listen_port: u16,
) -> Result<BoxedIo> {
    tokio::time::timeout(OPEN_STREAM_TIMEOUT, open_rule_split_stream(stack, &policy.tunnel_cidrs, host, port, listen_port))
        .await
        .map_err(|_| SecoError::Timeout(format!("连接 {host}:{port} 超时")))?
}

pub async fn start_proxy(listen: &str, stack: Arc<NetStackHandle>, policy: AccessPolicy) -> Result<ProxyHandle> {
    let listener = TcpListener::bind(listen).await.map_err(|e| SecoError::Config(format!("监听本地代理地址 {listen} 失败: {e}")))?;
    let local_addr = listener.local_addr()?;
    let listen_port = local_addr.port();
    let (stop_tx, mut stop_rx) = watch::channel(false);
    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = stop_rx.changed() => break,
                accept = listener.accept() => {
                    match accept {
                        Ok((stream, _)) => {
                            let st = stack.clone();
                            let pol = policy.clone();
                            let mut sr = stop_rx.clone();
                            let pol_log = policy.clone();
                            tokio::spawn(async move {
                                if let Err(e) = handle_client(stream, st, pol, &mut sr, listen_port).await {
                                    (pol_log.log)(format!("代理连接异常结束: {e}"));
                                }
                            });
                        }
                        Err(_) => {
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                    }
                }
            }
        }
    });
    Ok(ProxyHandle { listen_addr: local_addr, stop_tx, task: Arc::new(Mutex::new(Some(task))) })
}

async fn handle_client(
    mut client: TcpStream,
    stack: Arc<NetStackHandle>,
    policy: AccessPolicy,
    stop_rx: &mut watch::Receiver<bool>,
    listen_port: u16,
) -> Result<()> {
    client.set_nodelay(true).ok();
    let mut b0 = [0u8; 1];
    match tokio::time::timeout(Duration::from_secs(15), client.read(&mut b0)).await {
        Ok(Ok(0)) | Err(_) => return Ok(()),
        Ok(Err(e)) => return Err(e.into()),
        Ok(Ok(_)) => {}
    }
    if b0[0] == 0x05 {
        handle_socks5(client, stack, policy, stop_rx, listen_port).await
    } else {
        handle_http(client, b0[0], stack, policy, stop_rx, listen_port).await
    }
}

async fn write_socks_reply(client: &mut TcpStream, code: u8) {
    let _ = client.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await;
}

async fn relay_bidirectional(
    client: &mut TcpStream,
    inner: &mut BoxedIo,
    stop_rx: &mut watch::Receiver<bool>,
    total_timeout: Option<Duration>,
) {
    let copy = async {
        tokio::select! {
            _ = tokio::io::copy_bidirectional(client, inner) => {}
            _ = stop_rx.changed() => {}
        }
    };
    match total_timeout {
        Some(d) => {
            let _ = tokio::time::timeout(d, copy).await;
        }
        None => copy.await,
    }
    let _ = inner.shutdown().await;
    let _ = client.shutdown().await;
}

async fn handle_socks5(
    mut client: TcpStream,
    stack: Arc<NetStackHandle>,
    policy: AccessPolicy,
    stop_rx: &mut watch::Receiver<bool>,
    listen_port: u16,
) -> Result<()> {
    let mut ver_rest = [0u8; 1];
    client.read_exact(&mut ver_rest).await?;
    let nmethods = ver_rest[0] as usize;
    let mut methods = vec![0u8; nmethods];
    client.read_exact(&mut methods).await?;
    if !methods.contains(&0) {
        client.write_all(&[5, 0xFF]).await?;
        return Ok(());
    }
    client.write_all(&[5, 0]).await?;

    let mut req = [0u8; 4];
    client.read_exact(&mut req).await?;
    let cmd = req[1];
    let (host, port) = read_target(&mut client, req[3]).await?;

    match cmd {
        1 => match open_stream(&stack, &policy, &host, port, listen_port).await {
            Ok(mut inner) => {
                client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
                relay_bidirectional(&mut client, &mut inner, stop_rx, None).await;
            }
            Err(e) => {
                (policy.log)(format!("分流连接 {host}:{port} 失败: {e}"));
                write_socks_reply(&mut client, 5).await;
            }
        },
        3 => {
            write_socks_reply(&mut client, 7).await;
        }
        _ => {
            write_socks_reply(&mut client, 7).await;
        }
    }
    Ok(())
}

async fn read_target(client: &mut TcpStream, atyp: u8) -> Result<(String, u16)> {
    match atyp {
        1 => {
            let mut b = [0u8; 6];
            client.read_exact(&mut b).await?;
            Ok((format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]), u16::from_be_bytes([b[4], b[5]])))
        }
        3 => {
            let mut len = [0u8; 1];
            client.read_exact(&mut len).await?;
            let mut dom = vec![0u8; len[0] as usize + 2];
            client.read_exact(&mut dom).await?;
            let host = String::from_utf8(dom[..len[0] as usize].to_vec())
                .map_err(|_| SecoError::Protocol("域名非 UTF-8".into()))?;
            let port = u16::from_be_bytes([dom[len[0] as usize], dom[len[0] as usize + 1]]);
            Ok((host, port))
        }
        _ => Err(SecoError::Protocol("暂不支持 IPv6 地址类型（协议仅 IPv4）".into())),
    }
}

fn parse_host_port(authority: &str, default_port: u16) -> (String, u16) {
    let a = authority.trim();
    if let Some(rest) = a.strip_prefix('[') {
        if let Some((host, tail)) = rest.split_once(']') {
            let port = tail.strip_prefix(':').and_then(|p| p.parse::<u16>().ok()).unwrap_or(default_port);
            return (host.to_string(), port);
        }
    }
    if let Some((h, p)) = a.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return (h.to_string(), port);
        }
    }
    (a.to_string(), default_port)
}

fn parse_http_target(uri: &str, host_header: Option<&str>) -> std::result::Result<(String, u16, String), String> {
    if let Some(rest) = uri.strip_prefix("http://") {
        let split_at = rest.find(['/', '?']);
        let (authority, path) = match split_at {
            Some(idx) => {
                let tail = &rest[idx..];
                let p = if tail.starts_with('?') { format!("/{tail}") } else { tail.to_string() };
                (&rest[..idx], p)
            }
            None => (rest, "/".to_string()),
        };
        if authority.is_empty() {
            return Err("HTTP 代理请求缺少目标主机".into());
        }
        let (host, port) = parse_host_port(authority, 80);
        return Ok((host, port, path));
    }
    if uri.starts_with("https://") {
        return Err("HTTPS 地址请使用 CONNECT 建立隧道".into());
    }
    let authority = host_header.map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| "HTTP 请求缺少 Host 头".to_string())?;
    let (host, port) = parse_host_port(authority, 80);
    Ok((host, port, if uri.is_empty() { "/".to_string() } else { uri.to_string() }))
}

fn is_hop_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "connection" | "proxy-connection" | "keep-alive" | "te" | "trailer" | "upgrade"
            | "proxy-authenticate" | "proxy-authorization" | "http2-settings"
    )
}

fn build_forward_head(
    method: &str,
    target_path: &str,
    http_ver: &str,
    raw_headers: &str,
    default_authority: &str,
) -> (Vec<u8>, bool) {
    let mut out = format!("{method} {target_path} {http_ver}\r\n").into_bytes();
    let mut has_host = false;
    let mut upgrade_val: Option<String> = None;
    let mut keep_alive_client = false;

    for line in raw_headers.split("\r\n") {
        if line.trim().is_empty() {
            continue;
        }
        let Some((name, val)) = line.split_once(':') else { continue };
        let lname = name.trim().to_ascii_lowercase();
        let v = val.trim();
        if lname == "host" {
            has_host = true;
        }
        if lname == "connection" && v.to_ascii_lowercase().contains("upgrade") {
            keep_alive_client = true;
        }
        if lname == "upgrade" {
            upgrade_val = Some(v.to_string());
            continue;
        }
        if is_hop_header(&lname) {
            continue;
        }
        out.extend_from_slice(format!("{name}: {v}\r\n").as_bytes());
    }

    let is_upgrade = upgrade_val.is_some() && keep_alive_client;
    if !has_host {
        out.extend_from_slice(format!("Host: {default_authority}\r\n").as_bytes());
    }
    if is_upgrade {
        out.extend_from_slice(format!("Upgrade: {}\r\nConnection: Upgrade\r\n", upgrade_val.unwrap()).as_bytes());
    } else {
        out.extend_from_slice(b"Connection: close\r\n");
    }
    out.extend_from_slice(b"\r\n");
    (out, is_upgrade)
}

async fn handle_http(
    mut client: TcpStream,
    first_byte: u8,
    stack: Arc<NetStackHandle>,
    policy: AccessPolicy,
    stop_rx: &mut watch::Receiver<bool>,
    listen_port: u16,
) -> Result<()> {
    let mut raw = vec![first_byte];
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if raw.len() > 32768 {
            client.write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n").await?;
            return Ok(());
        }
        let n = tokio::time::timeout(Duration::from_secs(15), client.read(&mut tmp)).await
            .map_err(|_| SecoError::Timeout("读取 HTTP 代理头超时".into()))??;
        if n == 0 {
            return Ok(());
        }
        raw.extend_from_slice(&tmp[..n]);
    }

    let head_str = String::from_utf8_lossy(&raw[..header_end]).into_owned();
    let rest_body = raw[header_end..].to_vec();
    let mut lines = head_str.split("\r\n");
    let first_line = lines.next().unwrap_or("");
    let parts: Vec<&str> = first_line.split_whitespace().collect();
    if parts.len() < 3 {
        client.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n").await?;
        return Ok(());
    }
    let method = parts[0];
    let uri = parts[1];
    let http_ver = parts[2];
    let raw_headers = &head_str[first_line.len() + 2..head_str.len() - 4];

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = parse_host_port(uri, 443);
        match open_stream(&stack, &policy, &host, port, listen_port).await {
            Ok(mut inner) => {
                client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await?;
                if !rest_body.is_empty() {
                    inner.write_all(&rest_body).await?;
                }
                relay_bidirectional(&mut client, &mut inner, stop_rx, None).await;
            }
            Err(e) => {
                (policy.log)(format!("CONNECT {host}:{port} 失败: {e}"));
                let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n").await;
            }
        }
        return Ok(());
    }

    let host_header = raw_headers
        .split("\r\n")
        .find_map(|l| l.split_once(':').and_then(|(k, v)| k.trim().eq_ignore_ascii_case("host").then(|| v.trim())));
    let (host, port, target_path) = match parse_http_target(uri, host_header) {
        Ok(t) => t,
        Err(msg) => {
            client.write_all(format!("HTTP/1.1 400 Bad Request\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}", msg.len()).as_bytes()).await?;
            return Ok(());
        }
    };

    match open_stream(&stack, &policy, &host, port, listen_port).await {
        Ok(mut inner) => {
            let (out, is_upgrade) = build_forward_head(method, &target_path, http_ver, raw_headers, &format!("{host}:{port}"));
            if !tokio::time::timeout(Duration::from_secs(20), inner.write_all(&out)).await.map(|r| r.is_ok()).unwrap_or(false) {
                let _ = client.write_all(b"HTTP/1.1 504 Gateway Timeout\r\nConnection: close\r\n\r\n").await;
                return Ok(());
            }
            if !rest_body.is_empty() {
                if !tokio::time::timeout(Duration::from_secs(20), inner.write_all(&rest_body)).await.map(|r| r.is_ok()).unwrap_or(false) {
                    return Ok(());
                }
            }
            let cap = if is_upgrade { None } else { Some(HTTP_TOTAL_TIMEOUT) };
            relay_bidirectional(&mut client, &mut inner, stop_rx, cap).await;
        }
        Err(e) => {
            (policy.log)(format!("HTTP 分流连接 {host}:{port} 失败: {e}"));
            let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n").await;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cidr_matching_boundaries() {
        let rules = vec![RouteEntry { addr: Ipv4Addr::new(10, 20, 0, 0), prefix_len: 16 }];
        assert!(cidr_list_contains(&rules, Ipv4Addr::new(10, 20, 8, 1)));
        assert!(!cidr_list_contains(&rules, Ipv4Addr::new(10, 21, 0, 1)));
        assert!(!cidr_list_contains(&rules, Ipv4Addr::new(172, 16, 8, 1)));
    }

    #[test]
    fn http_target_absolute_origin_and_query() {
        assert_eq!(parse_http_target("http://example.com:8080/a?b=1", None).unwrap(), ("example.com".into(), 8080, "/a?b=1".into()));
        assert_eq!(parse_http_target("http://example.com?x=2", None).unwrap(), ("example.com".into(), 80, "/?x=2".into()));
        assert_eq!(parse_http_target("/local", Some("10.0.0.1:5000")).unwrap(), ("10.0.0.1".into(), 5000, "/local".into()));
        assert!(parse_http_target("https://example.com/", None).is_err());
    }

    #[test]
    fn forward_headers_strip_hop_by_hop_and_set_close() {
        let raw = "Host: 10.0.0.1\r\nProxy-Connection: keep-alive\r\nConnection: keep-alive\r\nKeep-Alive: timeout=5\r\nX-Custom: yes\r\n\r\n";
        let (bytes, upgrade) = build_forward_head("GET", "/x", "HTTP/1.1", raw, "10.0.0.1");
        let s = String::from_utf8(bytes).unwrap();
        assert!(!upgrade);
        assert!(s.contains("X-Custom: yes\r\n"));
        assert!(!s.to_ascii_lowercase().contains("proxy-connection"));
        assert!(!s.to_ascii_lowercase().contains("keep-alive:"));
        assert!(s.contains("Connection: close\r\n\r\n"));
    }

    #[test]
    fn websocket_upgrade_preserves_upgrade_headers() {
        let raw = "Host: 10.0.0.1\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: abc\r\n";
        let (bytes, upgrade) = build_forward_head("GET", "/ws", "HTTP/1.1", raw, "10.0.0.1");
        let s = String::from_utf8(bytes).unwrap();
        assert!(upgrade);
        assert!(s.contains("Upgrade: websocket\r\n"));
        assert!(s.contains("Connection: Upgrade\r\n"));
        assert!(s.contains("Sec-WebSocket-Key: abc\r\n"));
    }
}
