use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use seco_core::config::RouteEntry;
use seco_core::netstack::{spawn_netstack, NetStackHandle};
use seco_core::proxy::{start_proxy, AccessPolicy, ProxyHandle};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestEnv {
    proxy: ProxyHandle,
    proxy_addr: String,
    origin_port: u16,
    upstream_heads: Arc<Mutex<Vec<String>>>,
    upstream_bodies: Arc<Mutex<Vec<Vec<u8>>>>,
    _net_keepers: (tokio::sync::mpsc::Sender<Vec<u8>>, tokio::sync::mpsc::Receiver<Vec<u8>>),
    _origin_task: tokio::task::JoinHandle<()>,
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        self.proxy.stop();
    }
}

async fn start_env() -> TestEnv {
    let (from_tunnel_tx, from_tunnel_rx) = tokio::sync::mpsc::channel(64);
    let (to_tunnel_tx, to_tunnel_rx) = tokio::sync::mpsc::channel(64);
    let stack: Arc<NetStackHandle> = Arc::new(spawn_netstack(
        Ipv4Addr::new(10, 255, 255, 1),
        1300,
        vec![],
        from_tunnel_rx,
        to_tunnel_tx,
    ));

    let upstream_heads: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let upstream_bodies: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
    let h1 = upstream_heads.clone();
    let b1 = upstream_bodies.clone();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin_port = listener.local_addr().unwrap().port();
    let origin_task = tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else { break };
            let h = h1.clone();
            let b = b1.clone();
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut tmp = [0u8; 2048];
                loop {
                    match tokio::time::timeout(Duration::from_secs(4), s.read(&mut tmp)).await {
                        Ok(Ok(0)) | Ok(Err(_)) | Err(_) => return,
                        Ok(Ok(n)) => raw.extend_from_slice(&tmp[..n]),
                    }
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head_end = pos + 4;
                        let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
                        let cl = head
                            .split("\r\n")
                            .filter_map(|l| l.split_once(':'))
                            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                            .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        while raw.len() < head_end + cl {
                            match tokio::time::timeout(Duration::from_secs(4), s.read(&mut tmp)).await {
                                Ok(Ok(n)) if n > 0 => raw.extend_from_slice(&tmp[..n]),
                                _ => break,
                            }
                        }
                        h.lock().unwrap().push(head);
                        b.lock().unwrap().push(raw[head_end..(head_end + cl).min(raw.len())].to_vec());
                        let body = format!("OK_{origin_port}");
                        let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                        let _ = s.write_all(resp.as_bytes()).await;
                        let _ = s.shutdown().await;
                        return;
                    }
                }
            });
        }
    });

    let policy = AccessPolicy {
        tunnel_cidrs: vec![RouteEntry { addr: Ipv4Addr::new(10, 99, 0, 0), prefix_len: 16 }],
        log: Arc::new(|_| {}),
    };
    let proxy = start_proxy("127.0.0.1:0", stack, policy).await.unwrap();
    let proxy_addr = proxy.listen_addr.to_string();

    TestEnv {
        proxy,
        proxy_addr,
        origin_port,
        upstream_heads,
        upstream_bodies,
        _net_keepers: (from_tunnel_tx, to_tunnel_rx),
        _origin_task: origin_task,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn http_proxy_strips_hop_headers_and_closes_client_cleanly() {
    let env = start_env().await;
    let port = env.origin_port;

    let mut c = TcpStream::connect(&env.proxy_addr).await.unwrap();
    let req = format!(
        "POST http://127.0.0.1:{port}/echo?x=1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nProxy-Connection: keep-alive\r\nConnection: keep-alive\r\nKeep-Alive: timeout=60\r\nX-Custom: kept\r\nContent-Length: 10\r\n\r\nhello-body"
    );
    c.write_all(req.as_bytes()).await.unwrap();

    let mut buf = Vec::new();
    tokio::time::timeout(Duration::from_secs(8), c.read_to_end(&mut buf))
        .await
        .expect("proxy did not close client socket after response")
        .unwrap();
    let text = String::from_utf8_lossy(&buf);
    assert!(text.starts_with("HTTP/1.1 200 OK"), "unexpected response: {text}");
    assert!(text.ends_with(&format!("OK_{}", env.origin_port)), "body incomplete: {text}");

    let heads = env.upstream_heads.lock().unwrap();
    assert_eq!(heads.len(), 1);
    let up = heads[0].to_ascii_lowercase();
    assert!(heads[0].starts_with("POST /echo?x=1 HTTP/1.1\r\n"), "request line not rewritten to origin form: {}", heads[0]);
    assert!(up.contains("\nconnection: close\r\n") || up.contains("\r\nconnection: close\r\n"), "missing Connection: close upstream: {}", heads[0]);
    assert!(!up.contains("proxy-connection"), "Proxy-Connection leaked upstream");
    assert!(!up.contains("keep-alive: timeout=60"), "Keep-Alive header leaked upstream");
    assert!(heads[0].contains("X-Custom: kept"));
    assert_eq!(&*env.upstream_bodies.lock().unwrap()[0], b"hello-body");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn http_proxy_handles_32_concurrent_requests_without_stalling() {
    let env = start_env().await;
    let mut handles = Vec::new();
    for i in 0..32 {
        let addr = env.proxy_addr.clone();
        let origin_port = env.origin_port;
        handles.push(tokio::spawn(async move {
            let mut c = TcpStream::connect(&addr).await.unwrap();
            let port = origin_port;
            let req = format!("GET http://127.0.0.1:{port}/item/{i} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: keep-alive\r\n\r\n");
            c.write_all(req.as_bytes()).await.unwrap();
            let mut buf = Vec::new();
            tokio::time::timeout(Duration::from_secs(8), c.read_to_end(&mut buf)).await.unwrap().unwrap();
            assert!(String::from_utf8_lossy(&buf).starts_with("HTTP/1.1 200 OK"));
        }));
    }
    tokio::time::timeout(Duration::from_secs(15), futures_join(handles))
        .await
        .expect("concurrent requests stalled");
    assert_eq!(env.upstream_heads.lock().unwrap().len(), 32);
}

async fn futures_join(handles: Vec<tokio::task::JoinHandle<()>>) {
    for h in handles {
        h.await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn socks5_udp_associate_rejected_immediately_for_tcp_fallback() {
    let env = start_env().await;
    let mut c = TcpStream::connect(&env.proxy_addr).await.unwrap();
    c.write_all(&[5, 1, 0]).await.unwrap();
    let mut g = [0u8; 2];
    tokio::time::timeout(Duration::from_secs(3), c.read_exact(&mut g)).await.unwrap().unwrap();
    assert_eq!(g, [5, 0]);

    c.write_all(&[5, 3, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
    let mut rep = [0u8; 10];
    tokio::time::timeout(Duration::from_secs(3), c.read_exact(&mut rep)).await.unwrap().unwrap();
    assert_eq!(rep[0], 5);
    assert_eq!(rep[1], 7, "UDP ASSOCIATE must be rejected with command-not-supported so clients fall back to TCP");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn proxy_rejects_self_loop_target() {
    let env = start_env().await;
    let proxy_port = env.proxy_addr.rsplit_once(':').unwrap().1;
    let mut c = TcpStream::connect(&env.proxy_addr).await.unwrap();
    c.write_all(format!("GET http://127.0.0.1:{proxy_port}/ HTTP/1.1\r\nHost: 127.0.0.1:{proxy_port}\r\n\r\n").as_bytes()).await.unwrap();
    let mut buf = [0u8; 256];
    let n = tokio::time::timeout(Duration::from_secs(5), c.read(&mut buf)).await.unwrap().unwrap();
    assert!(String::from_utf8_lossy(&buf[..n]).starts_with("HTTP/1.1 502"), "self-loop must be rejected with 502");
}
