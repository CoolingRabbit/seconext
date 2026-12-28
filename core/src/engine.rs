use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;

use crate::config::{ClientConfig, NetworkConfig, RouteEntry};
use crate::error::Result;
use crate::netstack::{spawn_netstack, NetStackHandle};
use crate::proxy::{start_proxy, AccessPolicy, ProxyHandle};
use crate::session::{connect_tunnel, MfaCallback, TunnelEvent, TunnelHandle};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemProxyOptions {
    pub listen: String,
    #[serde(default)]
    pub routes: Vec<String>,
    #[serde(default)]
    pub full_tunnel: bool,
}

impl Default for SystemProxyOptions {
    fn default() -> Self {
        Self { listen: "127.0.0.1:1080".into(), routes: Vec::new(), full_tunnel: false }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
    State { state: String, detail: Option<String> },
    Log { message: String },
    Network { config: NetworkConfig },
    Ready { listen: String, vip: String },
    Stopped { error: Option<String> },
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct TrafficSample {
    pub tx_bytes: u64,
    pub rx_bytes: u64,
    pub uptime_secs: u64,
}

pub struct TrafficCounters {
    tx_bytes: AtomicU64,
    rx_bytes: AtomicU64,
    started_at: Instant,
}

impl TrafficCounters {
    pub fn sample(&self) -> TrafficSample {
        TrafficSample {
            tx_bytes: self.tx_bytes.load(Ordering::Relaxed),
            rx_bytes: self.rx_bytes.load(Ordering::Relaxed),
            uptime_secs: self.started_at.elapsed().as_secs(),
        }
    }
}

pub struct RunningSession {
    pub options: SystemProxyOptions,
    pub generation: crate::config::ProtocolMode,
    pub network: NetworkConfig,
    pub listen_addr: String,
    pub startup_logs: Vec<String>,
    sysproxy_managed: bool,
    events_tx: broadcast::Sender<EngineEvent>,
    event_task: Option<JoinHandle<()>>,
    bridge_task: Option<JoinHandle<()>>,
    tunnel_task: Option<JoinHandle<()>>,
    io_tasks: Vec<JoinHandle<()>>,
    counters: Arc<TrafficCounters>,
    tunnel_stop: watch::Sender<bool>,
    runner_stop: watch::Sender<bool>,
    proxy: Option<ProxyHandle>,
    _netstack: Option<Arc<NetStackHandle>>,
    stopped: bool,
}

impl RunningSession {
    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.events_tx.subscribe()
    }

    pub fn traffic(&self) -> TrafficSample {
        self.counters.sample()
    }

    pub fn mark_system_proxy_managed(&mut self) {
        self.sysproxy_managed = true;
    }

    pub async fn stop(mut self) {
        self.do_stop().await;
    }

    async fn do_stop(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        let _ = self.runner_stop.send(true);
        let _ = self.tunnel_stop.send(true);
        if let Some(p) = self.proxy.take() {
            p.stop();
            drop(p);
        }
        if self.sysproxy_managed {
            self.sysproxy_managed = false;
            let _ = tokio::task::spawn_blocking(|| {
                let _ = crate::sysproxy::restore_backup_if_present();
            })
            .await;
        }
        if let Some(b) = self.bridge_task.take() {
            b.abort();
        }
        for t in self.io_tasks.drain(..) {
            t.abort();
        }
        if let Some(mut t) = self.tunnel_task.take() {
            if tokio::time::timeout(std::time::Duration::from_secs(5), &mut t).await.is_err() {
                t.abort();
            }
        }
        if let Some(t) = self.event_task.take() {
            t.abort();
        }
        let _ = self.events_tx.send(EngineEvent::Stopped { error: None });
    }
}

impl Drop for RunningSession {
    fn drop(&mut self) {
        let _ = self.runner_stop.send(true);
        let _ = self.tunnel_stop.send(true);
        if self.sysproxy_managed {
            self.sysproxy_managed = false;
            let _ = crate::sysproxy::restore_backup_if_present();
        }
        if let Some(t) = self.tunnel_task.take() {
            t.abort();
        }
        if let Some(b) = self.bridge_task.take() {
            b.abort();
        }
        for t in self.io_tasks.drain(..) {
            t.abort();
        }
        if let Some(t) = self.event_task.take() {
            t.abort();
        }
    }
}

pub async fn start_session(
    cfg: ClientConfig,
    password: String,
    options: SystemProxyOptions,
    mfa_cb: Option<MfaCallback>,
) -> Result<RunningSession> {
    let session: TunnelHandle = connect_tunnel(cfg.clone(), password, mfa_cb).await?;
    let network = session.network.clone();
    let mtu = cfg.mtu.unwrap_or(if network.udp_port.is_some() { 1240 } else { 1300 }) as usize;

    let generation = session.generation;
    let TunnelHandle { network: _, generation: _, tx, mut rx, mut events, stop_tx, task: tunnel_task } = session;

    let (events_tx, _) = broadcast::channel(512);
    let counters = Arc::new(TrafficCounters {
        tx_bytes: AtomicU64::new(0),
        rx_bytes: AtomicU64::new(0),
        started_at: Instant::now(),
    });
    let (up_tx, mut up_rx) = mpsc::channel::<Vec<u8>>(1024);
    let (down_tx, down_rx) = mpsc::channel::<Vec<u8>>(1024);
    let uplink_dst = tx;

    let up_counter = counters.clone();
    let uplink_task = tokio::spawn(async move {
        while let Some(pkt) = up_rx.recv().await {
            up_counter.tx_bytes.fetch_add(pkt.len() as u64, Ordering::Relaxed);
            if uplink_dst.send(pkt).await.is_err() {
                break;
            }
        }
    });

    let down_counter = counters.clone();
    let downlink_task = tokio::spawn(async move {
        while let Some(pkt) = rx.recv().await {
            down_counter.rx_bytes.fetch_add(pkt.len() as u64, Ordering::Relaxed);
            if down_tx.send(pkt).await.is_err() {
                break;
            }
        }
    });

    let (runner_stop_tx, runner_stop_rx) = watch::channel(false);
    let mut initial_events = Vec::new();
    while let Ok(ev) = events.try_recv() {
        initial_events.push(ev);
    }
    let startup_logs: Vec<String> = initial_events
        .iter()
        .filter_map(|ev| match ev {
            TunnelEvent::Log { message } => Some(message.clone()),
            _ => None,
        })
        .collect();
    let events_tx_fwd = events_tx.clone();
    let event_fwd = tokio::spawn(async move {
        let forward = |ev: TunnelEvent| -> bool {
            match ev {
                TunnelEvent::Log { message } => {
                    let _ = events_tx_fwd.send(EngineEvent::Log { message });
                }
                TunnelEvent::State { state, detail } => {
                    let _ = events_tx_fwd.send(EngineEvent::State { state, detail });
                }
                TunnelEvent::Network { config } => {
                    let _ = events_tx_fwd.send(EngineEvent::Network { config });
                }
                TunnelEvent::Closed { error } => {
                    let _ = events_tx_fwd.send(EngineEvent::Stopped { error });
                    return false;
                }
            }
            true
        };
        for ev in initial_events {
            if !forward(ev) {
                return;
            }
        }
        let mut events = events;
        while let Some(ev) = events.recv().await {
            if !forward(ev) {
                break;
            }
        }
    });

    let dns_servers = if !network.dns.is_empty() {
        network.dns.clone()
    } else if !cfg.custom_dns.is_empty() {
        cfg.custom_dns.clone()
    } else {
        vec![std::net::Ipv4Addr::new(8, 8, 8, 8)]
    };
    let stack = Arc::new(spawn_netstack(network.vip, mtu, dns_servers, down_rx, up_tx.clone()));
    let log_arc: Arc<dyn Fn(String) + Send + Sync> = Arc::new(|m: String| eprintln!("[seco-proxy] {m}"));

    let rule_strs: Vec<String> = if options.full_tunnel {
        vec!["0.0.0.0/0".to_string()]
    } else if !options.routes.is_empty() {
        options.routes.clone()
    } else if !network.routes.is_empty() {
        network.routes.iter().map(RouteEntry::cidr).collect()
    } else {
        vec!["0.0.0.0/0".to_string()]
    };
    let mut parsed_rules: Vec<RouteEntry> = rule_strs.iter().filter_map(|s| crate::session::parse_cidr(s).ok()).collect();
    if parsed_rules.is_empty() {
        parsed_rules = crate::session::parse_cidr("0.0.0.0/0").into_iter().collect();
    }
    let policy = AccessPolicy { tunnel_cidrs: parsed_rules, log: log_arc };
    let proxy = start_proxy(&options.listen, stack.clone(), policy).await?;
    let listen_actual = proxy.listen_addr.to_string();

    let link_events_tx = events_tx.clone();
    let mut link_rx = runner_stop_rx;
    let link_tunnel_stop = stop_tx.clone();
    let bridge = tokio::spawn(async move {
        if link_rx.changed().await.is_ok() {
            let _ = link_tunnel_stop.send(true);
            let _ = link_events_tx.send(EngineEvent::Stopped { error: None });
        }
    });

    let _ = events_tx.send(EngineEvent::Ready { listen: listen_actual.clone(), vip: network.vip.to_string() });

    Ok(RunningSession {
        generation,
        options: SystemProxyOptions { listen: listen_actual.clone(), routes: rule_strs, full_tunnel: options.full_tunnel },
        network,
        listen_addr: listen_actual,
        startup_logs,
        sysproxy_managed: false,
        events_tx,
        event_task: Some(event_fwd),
        bridge_task: Some(bridge),
        tunnel_task: Some(tunnel_task),
        io_tasks: vec![uplink_task, downlink_task],
        counters,
        tunnel_stop: stop_tx,
        runner_stop: runner_stop_tx,
        proxy: Some(proxy),
        _netstack: Some(stack),
        stopped: false,
    })
}
