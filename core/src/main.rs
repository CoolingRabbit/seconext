use std::io::Read;
use std::sync::Arc;

use clap::{Parser, Subcommand, ValueEnum};
use seco_core::config::{ClientConfig, ProtocolMode, TransportMode};
use seco_core::engine::{start_session, SystemProxyOptions};
use seco_core::session::MfaCallback;
use seco_core::tls::{dial_tls, probe_gateway};

#[derive(Parser, Debug)]
#[command(name = "seco-core", version, about = "华为 SVN SSL VPN 引擎（Legacy/V1，无感系统代理自动分流）")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum ProtocolArg {
    Auto,
    Legacy,
    V1,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum TransportArg {
    Auto,
    Tcp,
    Udp,
}

#[derive(Parser, Debug, Clone)]
struct ConnArgs {
    /// 远程网关地址（host 或 host:port，默认端口 10443）
    #[arg(long, short = 'g')]
    gateway: String,
    /// VPN 用户名
    #[arg(long, short = 'u')]
    user: String,
    /// 认证域（默认取网关主机名）
    #[arg(long)]
    domain: Option<String>,
    /// 自定义客户端网卡 MAC（默认自动读取本机真实物理网卡 MAC）
    #[arg(long)]
    mac: Option<String>,
    /// Legacy 请求头 OS 标识（默认 Mac64）
    #[arg(long)]
    client_os: Option<String>,
    /// 开放 TLS 1.3（默认限制 TLS 1.2 以匹配官方 SecoClient）
    #[arg(long, action = clap::ArgAction::SetTrue)]
    tls13: bool,
    /// 协议代际模式
    #[arg(long, value_enum, default_value = "auto")]
    protocol: ProtocolArg,
    /// 外层传输模式
    #[arg(long, value_enum, default_value = "auto")]
    transport: TransportArg,
    /// 自定义企业 CA PEM 文件
    #[arg(long)]
    ca: Option<String>,
    /// 叶子证书 SHA-256 指纹（pin-sha256）
    #[arg(long)]
    pin: Option<String>,
    /// 外层 HTTP CONNECT 代理（如 127.0.0.1:7890）
    #[arg(long)]
    outer_proxy: Option<String>,
    /// 从标准输入读取密码（不暴露在命令行参数和进程列表中）
    #[arg(long, action = clap::ArgAction::SetTrue)]
    password_stdin: bool,
    /// 状态事件 JSON 输出文件
    #[arg(long)]
    pub status_file: Option<String>,
    /// 检测到该文件出现时优雅停止并还原系统代理退出
    #[arg(long)]
    pub stop_file: Option<String>,
    /// MFA 验证码文件交换前缀（写 .prompt，读 .code）
    #[arg(long)]
    pub mfa_file: Option<String>,
}

impl ConnArgs {
    fn base_cfg(&self) -> ClientConfig {
        ClientConfig {
            gateway: self.gateway.clone(),
            username: self.user.clone(),
            domain: self.domain.clone(),
            mac: self.mac.clone(),
            client_os: self.client_os.clone(),
            tls1_2_only: !self.tls13,
            protocol_mode: match self.protocol {
                ProtocolArg::Auto => ProtocolMode::Auto,
                ProtocolArg::Legacy => ProtocolMode::Legacy,
                ProtocolArg::V1 => ProtocolMode::V1,
            },
            transport: match self.transport {
                TransportArg::Auto => TransportMode::Auto,
                TransportArg::Tcp => TransportMode::Tcp,
                TransportArg::Udp => TransportMode::Udp,
            },
            ca_file: self.ca.clone(),
            pin_sha256: self.pin.clone(),
            outer_proxy: self.outer_proxy.clone(),
            ..Default::default()
        }
    }

    fn read_password(&self) -> seco_core::Result<String> {
        if self.password_stdin {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            Ok(s.trim_end_matches(['\r', '\n']).to_string())
        } else if let Ok(p) = std::env::var("SECO_PASSWORD") {
            Ok(p)
        } else {
            rpassword::prompt_password("VPN 密码: ").map_err(|e| seco_core::SecoError::Config(format!("读取密码失败: {e}")))
        }
    }
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// 探测网关 TLS 证书指纹与华为协议代际（不发送账号密码）
    Probe {
        #[arg(long, short = 'g')]
        gateway: String,
        #[arg(long)]
        ca: Option<String>,
        #[arg(long)]
        pin: Option<String>,
    },
    /// 启动无感系统代理：自动接管 macOS 系统代理并分流，Ctrl+C 自动还原
    #[command(alias = "proxy")]
    Connect {
        #[command(flatten)]
        conn: ConnArgs,
        #[arg(long, default_value = "127.0.0.1:1080")]
        listen: String,
        /// 走隧道的内网网段（可重复；默认使用网关下发路由）
        #[arg(long = "route")]
        routes: Vec<String>,
        #[arg(long, action = clap::ArgAction::SetTrue)]
        full_tunnel: bool,
        #[arg(long = "dns")]
        dns: Vec<std::net::Ipv4Addr>,
    },
}

fn make_mfa_cb(interactive: bool, mfa_file: Option<String>) -> Option<MfaCallback> {
    if let Some(base) = mfa_file {
        return Some(Arc::new(move |prompt: String| {
            let base = base.clone();
            Box::pin(async move {
                let prompt_path = format!("{base}.prompt");
                let code_path = format!("{base}.code");
                let _ = std::fs::remove_file(&code_path);
                if std::fs::write(format!("{prompt_path}.tmp"), &prompt).and_then(|_| std::fs::rename(format!("{prompt_path}.tmp"), &prompt_path)).is_err() {
                    return None;
                }
                let start = std::time::Instant::now();
                while start.elapsed() < std::time::Duration::from_secs(115) {
                    if let Ok(code) = std::fs::read_to_string(&code_path) {
                        let c = code.trim().to_string();
                        let _ = std::fs::remove_file(&code_path);
                        let _ = std::fs::remove_file(&prompt_path);
                        if !c.is_empty() {
                            return Some(c);
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }
                None
            })
        }));
    }
    if !interactive {
        return None;
    }
    Some(Arc::new(|prompt: String| {
        Box::pin(async move {
            eprintln!("[MFA] {prompt}");
            match rpassword::prompt_password("请输入验证码: ") {
                Ok(code) if !code.trim().is_empty() => Some(code.trim().to_string()),
                _ => None,
            }
        })
    }))
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let code = match run(cli).await {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("[seco-core] 错误: {e}");
            1
        }
    };
    std::process::exit(code);
}

async fn run(cli: Cli) -> seco_core::Result<()> {
    match cli.command {
        Commands::Probe { gateway, ca, pin } => {
            let info = probe_gateway(&gateway).await?;
            println!("{}", serde_json::to_string_pretty(&info).unwrap());
            if ca.is_some() || pin.is_some() {
                let mut cfg = ClientConfig::default();
                cfg.gateway = gateway;
                cfg.ca_file = ca;
                cfg.pin_sha256 = pin;
                match dial_tls(&cfg).await {
                    Ok(tls) => {
                        drop(tls);
                        eprintln!("✅ 自定义 CA/指纹验证通过");
                    }
                    Err(e) => {
                        eprintln!("❌ 自定义 CA/指纹验证失败: {e}");
                        std::process::exit(2);
                    }
                }
            }
        }
        Commands::Connect { conn, listen, routes, full_tunnel, dns } => {
            let mut cfg = conn.base_cfg();
            cfg.custom_dns = dns;
            cfg.custom_routes = routes.clone();
            cfg.full_tunnel = full_tunnel;
            let password = conn.read_password()?;
            let mfa_cb = make_mfa_cb(true, conn.mfa_file.clone());
            let options = SystemProxyOptions { listen, routes, full_tunnel };
            let mut session = start_session(cfg, password, options, mfa_cb).await?;

            let port = session.listen_addr.rsplit_once(':').and_then(|(_, p)| p.parse::<u16>().ok()).unwrap_or(1080);
            match tokio::task::spawn_blocking(move || seco_core::sysproxy::apply(port)).await {
                Ok(Ok(_)) => session.mark_system_proxy_managed(),
                Ok(Err(e)) => {
                    session.stop().await;
                    return Err(seco_core::SecoError::Config(format!("设置系统代理失败: {e}")));
                }
                Err(e) => {
                    session.stop().await;
                    return Err(seco_core::SecoError::Config(format!("系统代理任务异常: {e}")));
                }
            }

            let ready = serde_json::json!({
                "event": "ready",
                "mode": "system_proxy",
                "listen": session.listen_addr,
                "vip": session.network.vip.to_string(),
                "dns": session.network.dns,
            });
            emit_status(&conn.status_file, &ready);
            println!("{ready}");
            eprintln!("[seco-core] 无感系统代理已生效，按 Ctrl+C 断开并还原系统代理");
            supervise_until_done(&conn.stop_file, &session).await;
            emit_status(&conn.status_file, &serde_json::json!({"event": "stopped"}));
            session.stop().await;
            let _ = tokio::task::spawn_blocking(|| seco_core::sysproxy::restore_backup_if_present()).await;
            cleanup_mfa_files(&conn.mfa_file);
            eprintln!("[seco-core] 已断开并还原系统代理");
        }
    }
    Ok(())
}

async fn wait_signals() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut term = signal(SignalKind::terminate()).expect("sigterm");
        let mut hup = signal(SignalKind::hangup()).expect("sighup");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
            _ = hup.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

fn emit_status(file: &Option<String>, value: &serde_json::Value) {
    if let Some(path) = file {
        if let Ok(s) = serde_json::to_string(value) {
            let tmp = format!("{path}.tmp");
            if std::fs::write(&tmp, format!("{s}\n")).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }
}

fn cleanup_mfa_files(base: &Option<String>) {
    if let Some(b) = base {
        let _ = std::fs::remove_file(format!("{b}.prompt"));
        let _ = std::fs::remove_file(format!("{b}.code"));
    }
}

async fn supervise_until_done(stop_file: &Option<String>, session: &seco_core::RunningSession) {
    let mut ev_rx = session.subscribe();
    let stop_path = stop_file.clone();
    let file_stop = async move {
        if let Some(p) = stop_path {
            loop {
                if std::path::Path::new(&p).exists() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            }
        } else {
            std::future::pending::<()>().await;
        }
    };
    let engine_closed = async move {
        loop {
            match ev_rx.recv().await {
                Ok(seco_core::EngineEvent::Stopped { .. }) | Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            }
        }
    };
    tokio::select! {
        _ = wait_signals() => {}
        _ = file_stop => {}
        _ = engine_closed => {}
    }
}
