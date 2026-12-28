use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use seco_core::config::{ClientConfig, ProtocolMode, TransportMode};
use seco_core::engine::{start_session, EngineEvent, RunningSession, SystemProxyOptions};
use seco_core::session::MfaCallback;
use seco_core::tls::{probe_gateway, TlsProbeInfo};
use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, Mutex as TokioMutex};

pub const EXPORT_FORMAT: &str = "seconext.profiles";
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_name")]
    pub name: String,
    #[serde(default)]
    pub gateway: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub domain: String,
    #[serde(default = "default_auto")]
    pub protocol: String,
    #[serde(default = "default_auto")]
    pub transport: String,
    #[serde(default = "default_listen")]
    pub listen: String,
    #[serde(default)]
    pub custom_routes: String,
    #[serde(default)]
    pub full_tunnel: bool,
    #[serde(default)]
    pub ca_file: String,
    #[serde(default)]
    pub pin_sha256: String,
    #[serde(default = "default_tls12_only")]
    pub tls1_2_only: bool,
}

fn default_name() -> String { "新连接".into() }
fn default_auto() -> String { "auto".into() }
fn default_listen() -> String { "127.0.0.1:1080".into() }
fn default_tls12_only() -> bool { true }

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: default_name(),
            gateway: String::new(),
            username: String::new(),
            domain: String::new(),
            protocol: "auto".into(),
            transport: "auto".into(),
            listen: default_listen(),
            custom_routes: String::new(),
            full_tunnel: false,
            ca_file: String::new(),
            pin_sha256: String::new(),
            tls1_2_only: true,
        }
    }
}

fn new_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("p{:x}{:x}", nanos, NEXT_ID.fetch_add(1, Ordering::Relaxed))
}

impl Profile {
    pub fn routes_list(&self) -> Vec<String> {
        self.custom_routes
            .split([',', ';', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect()
    }

    pub fn protocol_label(&self) -> &'static str {
        match self.protocol.as_str() {
            "legacy" => "Legacy",
            "v1" => "V1",
            _ => "自动识别",
        }
    }

    pub fn to_client_config(&self) -> ClientConfig {
        ClientConfig {
            gateway: self.gateway.trim().to_string(),
            username: self.username.trim().to_string(),
            domain: if self.domain.trim().is_empty() { None } else { Some(self.domain.trim().to_string()) },
            protocol_mode: match self.protocol.as_str() {
                "legacy" => ProtocolMode::Legacy,
                "v1" => ProtocolMode::V1,
                _ => ProtocolMode::Auto,
            },
            transport: match self.transport.as_str() {
                "tcp" => TransportMode::Tcp,
                "udp" => TransportMode::Udp,
                _ => TransportMode::Auto,
            },
            ca_file: if self.ca_file.trim().is_empty() { None } else { Some(self.ca_file.trim().to_string()) },
            pin_sha256: if self.pin_sha256.trim().is_empty() { None } else { Some(self.pin_sha256.trim().to_string()) },
            custom_routes: self.routes_list(),
            full_tunnel: self.full_tunnel,
            tls1_2_only: self.tls1_2_only,
            ..Default::default()
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ExportProfile {
    name: String,
    gateway: String,
    #[serde(default)]
    domain: String,
    #[serde(default = "default_auto")]
    protocol: String,
    #[serde(default = "default_auto")]
    transport: String,
    #[serde(default = "default_listen")]
    listen: String,
    #[serde(default)]
    custom_routes: String,
    #[serde(default)]
    full_tunnel: bool,
    #[serde(default)]
    ca_file: String,
    #[serde(default)]
    pin_sha256: String,
    #[serde(default = "default_tls12_only")]
    tls1_2_only: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct ProfileBundle {
    format: String,
    version: u32,
    profiles: Vec<ExportProfile>,
}

pub fn export_profiles_json(profiles: &[Profile]) -> Result<String, String> {
    let items = profiles
        .iter()
        .map(|p| ExportProfile {
            name: p.name.clone(),
            gateway: p.gateway.clone(),
            domain: p.domain.clone(),
            protocol: p.protocol.clone(),
            transport: p.transport.clone(),
            listen: p.listen.clone(),
            custom_routes: p.custom_routes.clone(),
            full_tunnel: p.full_tunnel,
            ca_file: p.ca_file.clone(),
            pin_sha256: p.pin_sha256.clone(),
            tls1_2_only: p.tls1_2_only,
        })
        .collect();
    serde_json::to_string_pretty(&ProfileBundle {
        format: EXPORT_FORMAT.into(),
        version: 2,
        profiles: items,
    })
    .map_err(|e| e.to_string())
}

pub fn import_profiles_json(raw: &str) -> Result<Vec<Profile>, String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| format!("不是有效的 JSON 文件: {e}"))?;
    let list = match &value {
        serde_json::Value::Array(arr) => arr.clone(),
        serde_json::Value::Object(obj) => {
            if let Some(serde_json::Value::Array(arr)) = obj.get("profiles") {
                arr.clone()
            } else if obj.get("gateway").is_some() {
                vec![value.clone()]
            } else {
                return Err("JSON 中未找到 profiles 配置列表".into());
            }
        }
        _ => return Err("不支持的配置 JSON 结构".into()),
    };
    if list.is_empty() {
        return Err("导入文件中没有配置项".into());
    }
    let mut out = Vec::new();
    for item in list.into_iter().take(64) {
        if !item.is_object() {
            continue;
        }
        let mut p: Profile = serde_json::from_value(item).map_err(|e| format!("配置项格式错误: {e}"))?;
        p.id = new_id();
        p.username = String::new();
        if p.name.trim().is_empty() {
            p.name = default_name();
        }
        out.push(p);
    }
    if out.is_empty() {
        return Err("未解析到有效配置项".into());
    }
    Ok(out)
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(".config").join("seco-next")
}

fn profiles_file() -> PathBuf {
    config_dir().join("profiles.json")
}

fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private_file(path: &Path, data: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        ensure_private_dir(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, path)
}

pub fn load_profiles() -> Vec<Profile> {
    match std::fs::read_to_string(profiles_file()) {
        Ok(s) => normalize_profiles(serde_json::from_str::<Vec<Profile>>(&s).unwrap_or_default()),
        Err(_) => Vec::new(),
    }
}

fn normalize_profiles(mut list: Vec<Profile>) -> Vec<Profile> {
    let mut seen = HashSet::new();
    for p in &mut list {
        if p.id.is_empty() || !seen.insert(p.id.clone()) {
            p.id = new_id();
            seen.insert(p.id.clone());
        }
    }
    list
}

pub fn save_profiles(profiles: &[Profile]) -> std::io::Result<()> {
    let data = serde_json::to_string_pretty(profiles).unwrap_or_else(|_| "[]".into());
    write_private_file(&profiles_file(), &data)
}

fn passwords_file_in(dir: &Path) -> PathBuf {
    dir.join("credentials.json")
}

fn load_passwords_from(dir: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(passwords_file_in(dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_passwords_to(dir: &Path, map: &HashMap<String, String>) -> std::io::Result<()> {
    let data = serde_json::to_string_pretty(map).unwrap_or_else(|_| "{}".into());
    write_private_file(&passwords_file_in(dir), &data)
}

pub fn load_password(id: &str) -> String {
    load_passwords_from(&config_dir()).get(id).cloned().unwrap_or_default()
}

pub fn save_password(id: &str, password: &str) -> std::io::Result<()> {
    let dir = config_dir();
    let mut map = load_passwords_from(&dir);
    if password.is_empty() {
        map.remove(id);
    } else {
        map.insert(id.to_string(), password.to_string());
    }
    save_passwords_to(&dir, &map)
}

pub fn delete_password(id: &str) {
    let dir = config_dir();
    let mut map = load_passwords_from(&dir);
    if map.remove(id).is_some() {
        let _ = save_passwords_to(&dir, &map);
    }
}

pub enum UiEvent {
    Log(String),
    State { state: String, detail: Option<String> },
    SessionStarted { vip: String, listen_addr: String, routes_desc: String, dns: Vec<String>, protocol_gen: String, dns_ready: bool, routes_count: usize, full_tunnel: bool },
    SessionStats { tx_bytes: u64, rx_bytes: u64, gateway_latency_ms: Option<u32> },
    SessionStopped { error: Option<String> },
    MfaRequired { prompt: String },
    ProbeDone { token: u64, result: std::result::Result<TlsProbeInfo, String> },
}

struct ActiveSession {
    id: u64,
    session: RunningSession,
}

async fn measure_tcp_rtt(host_port: &str) -> Option<u32> {
    let start = tokio::time::Instant::now();
    match tokio::time::timeout(std::time::Duration::from_secs(3), tokio::net::TcpStream::connect(host_port)).await {
        Ok(Ok(stream)) => {
            let ms = start.elapsed().as_millis().min(u32::MAX as u128) as u32;
            drop(stream);
            Some(ms.max(1))
        }
        _ => None,
    }
}

pub struct Bridge {
    rt: Arc<tokio::runtime::Runtime>,
    pub tx: mpsc::Sender<UiEvent>,
    pub rx: mpsc::Receiver<UiEvent>,
    session: Arc<TokioMutex<Option<ActiveSession>>>,
    mfa_oneshot: Arc<Mutex<Option<oneshot::Sender<String>>>>,
    next_run_id: AtomicU64,
    connect_epoch: Arc<AtomicU64>,
}

impl Default for Bridge {
    fn default() -> Self {
        Self::new()
    }
}

impl Bridge {
    pub fn new() -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .expect("tokio runtime");
        let (tx, rx) = mpsc::channel();
        Self {
            rt: Arc::new(rt),
            tx,
            rx,
            session: Arc::new(TokioMutex::new(None)),
            mfa_oneshot: Arc::new(Mutex::new(None)),
            next_run_id: AtomicU64::new(1),
            connect_epoch: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn connect(&self, profile: Profile, password: String) {
        let rt = self.rt.clone();
        let tx = self.tx.clone();
        let slot = self.session.clone();
        let mfa_slot = self.mfa_oneshot.clone();
        let epoch_ref = self.connect_epoch.clone();
        let my_epoch = epoch_ref.fetch_add(1, Ordering::Relaxed) + 1;
        let run_id = self.next_run_id.fetch_add(1, Ordering::Relaxed);

        rt.spawn(async move {
            if let Some(old) = slot.lock().await.take() {
                old.session.stop().await;
            }
            let _ = tx.send(UiEvent::State { state: "connecting".into(), detail: Some("正在与华为网关建立 TLS 连接…".into()) });

            let mfa_tx_ui = tx.clone();
            let mfa_cb: MfaCallback = Arc::new(move |prompt: String| {
                let mfa_tx_ui = mfa_tx_ui.clone();
                let mfa_slot = mfa_slot.clone();
                Box::pin(async move {
                    let (send_tx, recv_rx) = oneshot::channel::<String>();
                    if let Ok(mut guard) = mfa_slot.lock() {
                        *guard = Some(send_tx);
                    }
                    let _ = mfa_tx_ui.send(UiEvent::MfaRequired { prompt });
                    recv_rx.await.ok()
                })
            });

            let listen = if profile.listen.trim().is_empty() { "127.0.0.1:1080".to_string() } else { profile.listen.trim().to_string() };
            let options = SystemProxyOptions {
                listen,
                routes: profile.routes_list(),
                full_tunnel: profile.full_tunnel,
            };
            let cfg = profile.to_client_config();
            let gw_probe_target = format!("{}:{}", cfg.host(), cfg.port());
            match start_session(cfg, password, options, Some(mfa_cb)).await {
                Ok(mut session) => {
                    if epoch_ref.load(Ordering::Relaxed) != my_epoch {
                        session.stop().await;
                        let _ = tx.send(UiEvent::SessionStopped { error: None });
                        return;
                    }
                    for l in &session.startup_logs {
                        let _ = tx.send(UiEvent::Log(l.clone()));
                    }
                    let routes_desc = if session.options.full_tunnel {
                        "全隧道（所有地址走隧道）".to_string()
                    } else {
                        format!("{}（共 {} 条网段）", session.options.routes.join("，"), session.options.routes.len())
                    };
                    let _ = tx.send(UiEvent::Log(format!("无感系统代理分流规则（走隧道的网段）: {routes_desc}")));

                    let listen_actual = session.listen_addr.clone();
                    let vip = session.network.vip.to_string();
                    let dns: Vec<String> = session.network.dns.iter().map(|d| d.to_string()).collect();

                    let port = listen_actual.rsplit_once(':').and_then(|(_, p)| p.parse::<u16>().ok()).unwrap_or(1080);
                    match tokio::task::spawn_blocking(move || seco_core::sysproxy::apply(port)).await {
                        Ok(Ok(_)) => {
                            session.mark_system_proxy_managed();
                            let _ = tx.send(UiEvent::Log("已接管 macOS 系统代理（断开或退出自动还原）".into()));
                        }
                        other => {
                            let msg = match other {
                                Ok(Err(e)) => e,
                                _ => "系统代理设置任务异常".to_string(),
                            };
                            session.stop().await;
                            let _ = tx.send(UiEvent::SessionStopped { error: Some(format!("无法设置系统代理: {msg}")) });
                            return;
                        }
                    }

                    let protocol_gen = match session.generation {
                        seco_core::config::ProtocolMode::V1 => "V1".to_string(),
                        seco_core::config::ProtocolMode::Legacy => "Legacy".to_string(),
                        seco_core::config::ProtocolMode::Auto => "自动识别".to_string(),
                    };
                    let dns_ready = !session.network.dns.is_empty();
                    let routes_count = session.options.routes.len();
                    let full_tunnel = session.options.full_tunnel;
                    let mut ev_rx = session.subscribe();
                    {
                        let mut g = slot.lock().await;
                        *g = Some(ActiveSession { id: run_id, session });
                    }
                    let _ = tx.send(UiEvent::SessionStarted {
                        vip,
                        listen_addr: listen_actual,
                        routes_desc,
                        dns,
                        protocol_gen,
                        dns_ready,
                        routes_count,
                        full_tunnel,
                    });

                    let lat_slot = Arc::new(AtomicU32::new(0));
                    let lat_for_task = lat_slot.clone();
                    let lat_task = tokio::spawn(async move {
                        loop {
                            if let Some(ms) = measure_tcp_rtt(&gw_probe_target).await {
                                lat_for_task.store(ms, Ordering::Relaxed);
                            }
                            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                        }
                    });
                    let mut stats_ticker = tokio::time::interval(std::time::Duration::from_secs(1));
                    stats_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

                    loop {
                        tokio::select! {
                            _ = stats_ticker.tick() => {
                                if let Ok(g) = slot.try_lock() {
                                    if let Some(entry) = g.as_ref().filter(|a| a.id == run_id) {
                                        let st = entry.session.traffic();
                                        let ms = lat_slot.load(Ordering::Relaxed);
                                        let _ = tx.send(UiEvent::SessionStats {
                                            tx_bytes: st.tx_bytes,
                                            rx_bytes: st.rx_bytes,
                                            gateway_latency_ms: if ms == 0 { None } else { Some(ms) },
                                        });
                                    }
                                }
                            }
                            ev = ev_rx.recv() => {
                                match ev {
                                    Ok(EngineEvent::Log { message }) => { let _ = tx.send(UiEvent::Log(message)); }
                                    Ok(EngineEvent::State { state, detail }) => {
                                        if state != "connected" {
                                            let _ = tx.send(UiEvent::State { state, detail });
                                        }
                                    }
                                    Ok(EngineEvent::Stopped { error }) => {
                                        let _ = tx.send(UiEvent::SessionStopped { error });
                                        break;
                                    }
                                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                        let _ = tx.send(UiEvent::SessionStopped { error: None });
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }

                    lat_task.abort();
                    let entry = {
                        let mut g = slot.lock().await;
                        if g.as_ref().map(|a| a.id) == Some(run_id) {
                            g.take()
                        } else {
                            None
                        }
                    };
                    if let Some(entry) = entry {
                        entry.session.stop().await;
                    }
                    if let Ok(Ok(true)) = tokio::task::spawn_blocking(|| seco_core::sysproxy::restore_backup_if_present()).await {
                        let _ = tx.send(UiEvent::Log("已自动还原系统代理".into()));
                    }
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("连接失败: {e}")));
                    let _ = tx.send(UiEvent::SessionStopped { error: Some(e.to_string()) });
                }
            }
        });
    }

    pub fn submit_mfa(&self, code: String) {
        if code.trim().is_empty() {
            return;
        }
        if let Ok(mut g) = self.mfa_oneshot.lock() {
            if let Some(tx) = g.take() {
                let _ = tx.send(code.trim().to_string());
            }
        }
    }

    pub fn disconnect(&self) {
        self.connect_epoch.fetch_add(1, Ordering::Relaxed);
        let slot = self.session.clone();
        let tx = self.tx.clone();
        let rt = self.rt.clone();
        rt.spawn(async move {
            if let Some(entry) = slot.lock().await.take() {
                let _ = tx.send(UiEvent::Log("正在断开连接…".into()));
                entry.session.stop().await;
            }
            if let Ok(Ok(true)) = tokio::task::spawn_blocking(|| seco_core::sysproxy::restore_backup_if_present()).await {
                let _ = tx.send(UiEvent::Log("已还原之前的 macOS 系统代理设置".into()));
            }
            let _ = tx.send(UiEvent::SessionStopped { error: None });
        });
    }

    pub fn probe(&self, gateway: String, token: u64) {
        if gateway.trim().is_empty() {
            let _ = self.tx.send(UiEvent::ProbeDone { token, result: Err("请先填写远程网关地址".into()) });
            return;
        }
        let rt = self.rt.clone();
        let tx = self.tx.clone();
        rt.spawn(async move {
            let r = probe_gateway(gateway.trim()).await;
            let _ = tx.send(UiEvent::ProbeDone { token, result: r.map_err(|e| e.to_string()) });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_and_import_strip_credentials() {
        let mut a = Profile {
            name: "公司网关".into(),
            gateway: "vpn.example.com:10443".into(),
            username: "secret_account".into(),
            pin_sha256: "ab".repeat(32),
            custom_routes: "10.0.0.0/8".into(),
            ..Default::default()
        };
        a.id = "original-id".into();
        let b = Profile { name: "第二线路".into(), gateway: "203.0.113.9:443".into(), ..Default::default() };
        let json = export_profiles_json(&[a.clone(), b]).unwrap();

        assert!(!json.contains("secret_account"));
        assert!(!json.contains("username"));
        assert!(!json.contains("password"));
        assert!(!json.contains("work_mode"));
        assert!(!json.contains("vendor"));
        assert!(!json.contains("original-id"));
        assert!(json.contains("vpn.example.com:10443"));

        let injected = json.replace("\"name\": \"公司网关\"", "\"name\": \"公司网关\", \"username\": \"evil_user\", \"password\": \"evil_pw\"");
        let imported = import_profiles_json(&injected).unwrap();
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].name, "公司网关");
        assert_eq!(imported[0].pin_sha256, "ab".repeat(32));
        assert!(imported.iter().all(|p| p.username.is_empty()));
        assert!(imported.iter().all(|p| p.id != "original-id"));
        assert!(import_profiles_json("{\"foo\":1}").is_err());
        assert!(import_profiles_json("not json").is_err());
    }

    #[test]
    fn local_password_store_permissions_and_lifecycle() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("seco-pw-test-{}-{nanos}", std::process::id()));
        assert!(load_passwords_from(&dir).is_empty());

        let mut map = HashMap::new();
        map.insert("p1".to_string(), "secret-pass-123".to_string());
        save_passwords_to(&dir, &map).unwrap();
        assert_eq!(load_passwords_from(&dir).get("p1").map(String::as_str), Some("secret-pass-123"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dmode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            let fmode = std::fs::metadata(passwords_file_in(&dir)).unwrap().permissions().mode() & 0o777;
            assert_eq!(dmode, 0o700, "config dir must be 0700");
            assert_eq!(fmode, 0o600, "credentials file must be 0600");
        }

        let profiles_data = serde_json::to_string(&vec![Profile { id: "p1".into(), username: "u".into(), ..Default::default() }]).unwrap();
        assert!(!profiles_data.contains("secret-pass-123"), "profiles.json serialization must never contain password");

        map.remove("p1");
        save_passwords_to(&dir, &map).unwrap();
        assert!(!load_passwords_from(&dir).contains_key("p1"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tcp_rtt_probe_measures_local_listener() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            let srv = tokio::spawn(async move {
                for _ in 0..3 {
                    if let Ok((s, _)) = listener.accept().await {
                        drop(s);
                    }
                }
            });
            for _ in 0..3 {
                let ms = measure_tcp_rtt(&addr).await;
                assert!(ms.is_some() && ms.unwrap() < 1000, "local TCP RTT should be measurable and fast: {ms:?}");
            }
            srv.abort();
        });
    }

    #[test]
    fn legacy_profile_with_extra_fields_normalizes_to_system_proxy_only() {
        let raw = r#"[{"id":"x1","name":"LegacySample","vendor":"huawei","work_mode":"vpn","gateway":"example.com:5443","username":"u"}]"#;
        let list: Vec<Profile> = serde_json::from_str(raw).unwrap();
        let norm = normalize_profiles(list);
        assert_eq!(norm.len(), 1);
        assert_eq!(norm[0].gateway, "example.com:5443");
        assert_eq!(norm[0].username, "u");
    }
}
