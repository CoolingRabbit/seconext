mod bridge;
mod text_input;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bridge::{Bridge, Profile, UiEvent};
use gpui::{
    actions, canvas, div, linear, point, prelude::*, px, rgba, size,
    svg, Animation, AnimationExt, App, AppContext, Bounds, ClickEvent, Context, Div, Entity, Focusable,
    FontWeight, KeyBinding, LineCap, LineJoin, Path, PathBuilder, PathPromptOptions, PathStyle,
    Pixels, ScrollHandle, StrokeOptions, Subscription, TitlebarOptions, Window,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowOptions,
};
use gpui_platform::application;
use text_input::TextInput;

actions!(seco_gui, [SubmitAction, QuitApp]);

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO_URL: &str = "https://github.com/CoolingRabbit/seconext";

const ICON_POWER: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round"><path d="M12 3v8"/><path d="M6.3 6.5a8 8 0 1 0 11.4 0"/></svg>"#;
const ICON_GRID: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="white" stroke="white" stroke-width="2"><rect x="3.5" y="3.5" width="7" height="7" rx="2"/><rect x="13.5" y="3.5" width="7" height="7" rx="2"/><rect x="3.5" y="13.5" width="7" height="7" rx="2"/><rect x="13.5" y="13.5" width="7" height="7" rx="2"/></svg>"#;
const ICON_DOC: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="8" y1="13" x2="16" y2="13"/><line x1="8" y1="17" x2="14" y2="17"/></svg>"#;
const ICON_LOGS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 17l6-5-6-5m8 10h8"/></svg>"#;
const ICON_INFO: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><line x1="12" y1="11" x2="12" y2="16"/><circle cx="12" cy="7.5" r="0.8" fill="white"/></svg>"#;
const ICON_PLUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>"#;
const ICON_CHECK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>"#;
const ICON_SLIDERS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round"><line x1="4" y1="7" x2="20" y2="7"/><circle cx="9" cy="7" r="2.4" fill="white"/><line x1="4" y1="17" x2="20" y2="17"/><circle cx="15" cy="17" r="2.4" fill="white"/></svg>"#;
const ICON_CHEVRON_RIGHT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6"/></svg>"#;

#[derive(Clone, Copy)]
struct Theme {
    bg: u32,
    rail_bg: u32,
    card: u32,
    card_sub: u32,
    border: u32,
    text: u32,
    muted: u32,
    dim: u32,
    accent: u32,
    accent_hover: u32,
    accent_soft: u32,
    accent_text: u32,
    success: u32,
    success_soft: u32,
    danger: u32,
    danger_soft: u32,
    btn2_bg: u32,
    btn2_hover: u32,
    track: u32,
    backdrop: u32,
    toast_bg: u32,
}

impl Theme {
    fn from_dark(is_dark: bool) -> Self {
        if is_dark {
            Self {
                bg: 0x111318ee,
                rail_bg: 0x111318ee,
                card: 0x1d2027ef,
                card_sub: 0x272a34e8,
                border: 0xffffff14,
                text: 0xf4f6faff,
                muted: 0xa6adbdff,
                dim: 0x767f93ff,
                accent: 0x3b82f6ff,
                accent_hover: 0x2563ebff,
                accent_soft: 0x3b82f62b,
                accent_text: 0x74a9ffff,
                success: 0x34d399ff,
                success_soft: 0x34d39924,
                danger: 0xfb7185ff,
                danger_soft: 0xfb718524,
                btn2_bg: 0xffffff12,
                btn2_hover: 0xffffff20,
                track: 0xffffff1f,
                backdrop: 0x05070cc8,
                toast_bg: 0x252936fa,
            }
        } else {
            Self {
                bg: 0xf4f6fbef,
                rail_bg: 0xf4f6fbef,
                card: 0xffffffea,
                card_sub: 0xf1f4faff,
                border: 0x0f172a16,
                text: 0x111827ff,
                muted: 0x4b5563ff,
                dim: 0x6b7280ff,
                accent: 0x2563ebff,
                accent_hover: 0x1d4ed8ff,
                accent_soft: 0x2563eb1a,
                accent_text: 0x1d4ed8ff,
                success: 0x059669ff,
                success_soft: 0x0596691a,
                danger: 0xe11d48ff,
                danger_soft: 0xe11d4816,
                btn2_bg: 0x0f172a0c,
                btn2_hover: 0x0f172a18,
                track: 0x0f172a1c,
                backdrop: 0x0f172a4f,
                toast_bg: 0xfffffff2,
            }
        }
    }

    fn card(&self) -> Div {
        div()
            .bg(rgba(self.card))
            .border_1()
            .border_color(rgba(self.border))
            .rounded_3xl()
    }

    fn status_pill(&self, text: impl Into<String>, bg: u32, fg: u32) -> Div {
        div()
            .px_3()
            .py(px(4.))
            .rounded_full()
            .bg(rgba(bg))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgba(fg))
            .child(text.into())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PageView {
    Home,
    Profiles,
    Advanced,
    Logs,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbeContext {
    Wizard,
    Advanced,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FocusTarget {
    WName,
    WGateway,
    WUser,
    FUser,
    FPassword,
}

fn is_dark_appearance(a: WindowAppearance) -> bool {
    matches!(a, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

fn icon(data: &[u8], size_px: f32, color: u32) -> gpui::Svg {
    svg().data(data).size(px(size_px)).text_color(rgba(color))
}

fn sparkline_path(
    origin: gpui::Point<Pixels>,
    w: f32,
    h: f32,
    vals: &VecDeque<f32>,
    max_v: f32,
    close_bottom: bool,
) -> Option<Path> {
    let n = vals.len();
    if n < 2 || w <= 2.0 || h <= 2.0 {
        return None;
    }
    let scale_y = |v: f32| -> f32 {
        let r = (v.max(0.0) / max_v).min(1.0);
        h - 3.0 - r * (h - 8.0)
    };
    let step_x = (w - 4.0) / (n - 1) as f32;
    let mut b = if close_bottom { PathBuilder::fill() } else { PathBuilder::stroke(px(2.0)) };
    let p0x = origin.x + px(2.0);
    b.move_to(point(p0x, origin.y + px(scale_y(*vals.front().unwrap()))));
    for (i, v) in vals.iter().enumerate().skip(1) {
        let x = origin.x + px(2.0 + step_x * i as f32);
        b.line_to(point(x, origin.y + px(scale_y(*v))));
    }
    if close_bottom {
        b.line_to(point(origin.x + px(w - 2.0), origin.y + px(h)));
        b.line_to(point(p0x, origin.y + px(h)));
        b.close();
    } else {
        // 为填充路径提供平滑闭环即可，线条样式由 stroke_path 使用 StrokeOptions 覆盖圆角端点
    }
    b.build().ok()
}

fn line_stroke_path(
    origin: gpui::Point<Pixels>,
    w: f32,
    h: f32,
    vals: &VecDeque<f32>,
    max_v: f32,
) -> Option<Path> {
    let n = vals.len();
    if n < 2 || w <= 2.0 || h <= 2.0 {
        return None;
    }
    let scale_y = |v: f32| -> f32 {
        let r = (v.max(0.0) / max_v).min(1.0);
        h - 3.0 - r * (h - 8.0)
    };
    let step_x = (w - 4.0) / (n - 1) as f32;
    let mut b = PathBuilder::stroke(px(2.0)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: 2.0,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
    }));
    b.move_to(point(origin.x + px(2.0), origin.y + px(scale_y(*vals.front().unwrap()))));
    for (i, v) in vals.iter().enumerate().skip(1) {
        b.line_to(point(origin.x + px(2.0 + step_x * i as f32), origin.y + px(scale_y(*v))));
    }
    b.build().ok()
}

fn fmt_rate(bytes_per_sec: f32) -> String {
    let v = bytes_per_sec.max(0.0) as f64;
    if v < 1024.0 {
        format!("{v:.0} B/s")
    } else if v < 1024.0 * 1024.0 {
        format!("{:.1} KB/s", v / 1024.0)
    } else {
        format!("{:.2} MB/s", v / (1024.0 * 1024.0))
    }
}

fn fmt_bytes(n: u64) -> String {
    let v = n as f64;
    if v < 1024.0 {
        format!("{n} B")
    } else if v < 1024.0 * 1024.0 {
        format!("{:.1} KB", v / 1024.0)
    } else if v < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} MB", v / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", v / (1024.0 * 1024.0 * 1024.0))
    }
}

fn fmt_uptime(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
}

struct AppView {
    bridge: Bridge,
    profiles: Vec<Profile>,
    selected_id: String,
    dark_mode: bool,
    _appearance_sub: Subscription,

    w_name: Entity<TextInput>,
    w_gateway: Entity<TextInput>,
    w_user: Entity<TextInput>,
    w_password: Entity<TextInput>,

    f_name: Entity<TextInput>,
    f_gateway: Entity<TextInput>,
    f_user: Entity<TextInput>,
    f_password: Entity<TextInput>,
    f_domain: Entity<TextInput>,
    f_listen: Entity<TextInput>,
    f_routes: Entity<TextInput>,
    f_ca: Entity<TextInput>,
    f_pin: Entity<TextInput>,
    f_mfa: Entity<TextInput>,

    adv_protocol: String,
    adv_transport: String,
    adv_full_tunnel: bool,
    adv_tls12_only: bool,
    adv_probe_busy: bool,
    adv_probe_note: Option<String>,
    adv_editing_id: String,
    adv_back: PageView,
    delete_confirm: bool,

    show_wizard: bool,
    wiz_step: u8,
    wiz_busy: bool,
    wiz_error: Option<String>,
    wiz_protocol_applied: String,
    wiz_pin_applied: String,
    wiz_summary_line: String,
    probe_context: ProbeContext,
    probe_seq: u64,
    active_probe_token: u64,

    view: PageView,
    view_gen: u64,
    focus_target: Option<FocusTarget>,

    connected: bool,
    connecting: bool,
    status_state: String,
    status_detail: Option<String>,
    session_vip: String,
    connected_since: Option<Instant>,
    rx_rate: f32,
    tx_rate: f32,
    rx_total: u64,
    tx_total: u64,
    last_sample: Option<(u64, u64, Instant)>,
    gateway_latency_ms: Option<u32>,
    rx_hist: VecDeque<f32>,
    tx_hist: VecDeque<f32>,
    gen_label: String,
    dns_ready: bool,
    routes_summary: String,
    connected_id: String,
    connected_label: String,
    error_message: Option<String>,

    mfa_prompt: Option<String>,
    toast: Option<String>,
    toast_error: bool,
    toast_at: Option<Instant>,
    logs: VecDeque<String>,
    log_scroll: ScrollHandle,
    logs_dirty: bool,
}

impl AppView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        window.set_background_appearance(WindowBackgroundAppearance::Blurred);
        let dark_mode = is_dark_appearance(window.appearance());
        let appearance_sub = cx.observe_window_appearance(window, |this, window, cx| {
            this.dark_mode = is_dark_appearance(window.appearance());
            cx.notify();
        });

        let profiles = bridge::load_profiles();
        let selected_id = profiles.first().map(|p| p.id.clone()).unwrap_or_default();
        let blank = Profile::default();
        let first = profiles.first().cloned().unwrap_or(blank);

        let mut mk = |label: &str, masked: bool, val: &str, cx: &mut Context<Self>| {
            let e = cx.new(|cx| TextInput::new(label, masked, cx));
            e.update(cx, |input, cx| input.set_text(val, window, cx));
            e
        };

        let mut view = Self {
            bridge: Bridge::new(),
            profiles,
            selected_id: selected_id.clone(),
            dark_mode,
            _appearance_sub: appearance_sub,

            w_name: mk("例如：公司内网", false, "", cx),
            w_gateway: mk("例如：vpn.example.com:10443", false, "", cx),
            w_user: mk("输入 VPN 用户名", false, "", cx),
            w_password: mk("输入 VPN 密码", true, "", cx),

            f_name: mk("连接名称", false, &first.name, cx),
            f_gateway: mk("vpn.example.com:10443", false, &first.gateway, cx),
            f_user: mk("VPN 用户名", false, &first.username, cx),
            f_password: mk("VPN 密码", true, "", cx),
            f_domain: mk("留空默认使用网关地址", false, &first.domain, cx),
            f_listen: mk("127.0.0.1:1080", false, &first.listen, cx),
            f_routes: mk("如 10.20.0.0/16, 192.168.1.0/24", false, &first.custom_routes, cx),
            f_ca: mk("可选：企业私有 CA 的 PEM 文件路径", false, &first.ca_file, cx),
            f_pin: mk("可选：网关证书 SHA-256 指纹", false, &first.pin_sha256, cx),
            f_mfa: mk("输入验证码", false, "", cx),

            adv_protocol: first.protocol.clone(),
            adv_transport: first.transport.clone(),
            adv_full_tunnel: first.full_tunnel,
            adv_tls12_only: first.tls1_2_only,
            adv_probe_busy: false,
            adv_probe_note: None,
            adv_editing_id: first.id.clone(),
            adv_back: PageView::Profiles,
            delete_confirm: false,

            show_wizard: false,
            wiz_step: 1,
            wiz_busy: false,
            wiz_error: None,
            wiz_protocol_applied: "auto".into(),
            wiz_pin_applied: String::new(),
            wiz_summary_line: String::new(),
            probe_context: ProbeContext::Advanced,
            probe_seq: 0,
            active_probe_token: 0,

            view: PageView::Home,
            view_gen: 0,
            focus_target: None,

            connected: false,
            connecting: false,
            status_state: "disconnected".into(),
            status_detail: None,
            session_vip: String::new(),
            connected_since: None,
            rx_rate: 0.0,
            tx_rate: 0.0,
            rx_total: 0,
            tx_total: 0,
            last_sample: None,
            gateway_latency_ms: None,
            rx_hist: VecDeque::from(vec![0.0; 60]),
            tx_hist: VecDeque::from(vec![0.0; 60]),
            gen_label: "自动识别".into(),
            dns_ready: false,
            routes_summary: "连接后自动获取".into(),
            connected_id: String::new(),
            connected_label: String::new(),
            error_message: None,

            mfa_prompt: None,
            toast: None,
            toast_error: false,
            toast_at: None,
            logs: VecDeque::new(),
            log_scroll: ScrollHandle::new(),
            logs_dirty: false,
        };
        view.f_password.update(cx, |i, cx| i.set_text(&bridge::load_password(&view.selected_id), window, cx));
        if let Ok(true) = seco_core::sysproxy::restore_backup_if_present() {
            view.log("检测到上次异常退出遗留的系统代理备份，已自动还原原系统代理");
        }
        view.log("SecoNext 已就绪（华为 SSL VPN · 无感系统代理 · 跟随系统外观）");

        cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(60)).await;
                let r = view.update_in(cx, |view, window, cx| {
                    view.poll_events(window, cx);
                    if let Some(at) = view.toast_at {
                        if at.elapsed() >= Duration::from_secs(4) {
                            view.toast = None;
                            view.toast_at = None;
                            cx.notify();
                        }
                    }
                });
                if r.is_err() {
                    break;
                }
            }
        })
        .detach();

        view
    }

    fn log(&mut self, msg: impl Into<String>) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let local = secs % 86400 + 8 * 3600;
        self.logs.push_back(format!("[{:02}:{:02}:{:02}] {}", (local / 3600) % 24, (local / 60) % 60, local % 60, msg.into()));
        while self.logs.len() > 400 {
            self.logs.pop_front();
        }
        self.logs_dirty = true;
    }

    fn show_toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some(msg.into());
        self.toast_error = is_error;
        self.toast_at = Some(Instant::now());
    }

    fn switch_view(&mut self, view: PageView, cx: &mut Context<Self>) {
        if self.view != view {
            self.view = view;
            self.view_gen = self.view_gen.wrapping_add(1);
            self.delete_confirm = false;
            if view == PageView::Logs {
                self.logs_dirty = true;
            }
            cx.notify();
        }
    }

    fn poll_events(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut any = false;
        while let Ok(ev) = self.bridge.rx.try_recv() {
            any = true;
            match ev {
                UiEvent::Log(m) => self.log(m),
                UiEvent::State { state, detail } => {
                    self.connecting = matches!(state.as_str(), "connecting" | "reconnecting");
                    if state == "error" {
                        self.connected = false;
                        self.connecting = false;
                        self.connected_since = None;
                    }
                    self.status_state = state;
                    self.status_detail = detail;
                }
                UiEvent::SessionStarted { vip, listen_addr, routes_desc, dns, protocol_gen, dns_ready, routes_count, full_tunnel } => {
                    self.connected = true;
                    self.connecting = false;
                    self.status_state = "connected".into();
                    self.status_detail = None;
                    self.error_message = None;
                    self.session_vip = vip.clone();
                    self.connected_since = Some(Instant::now());
                    self.rx_rate = 0.0;
                    self.tx_rate = 0.0;
                    self.rx_total = 0;
                    self.tx_total = 0;
                    self.last_sample = None;
                    self.gateway_latency_ms = None;
                    self.rx_hist = VecDeque::from(vec![0.0; 60]);
                    self.tx_hist = VecDeque::from(vec![0.0; 60]);
                    self.gen_label = protocol_gen;
                    self.dns_ready = dns_ready;
                    self.routes_summary = if full_tunnel {
                        "全隧道（所有地址）已生效".to_string()
                    } else {
                        format!("{routes_count} 条内网网段已生效")
                    };
                    self.mfa_prompt = None;
                    self.log(format!("无感系统代理已生效：{listen_addr}，虚拟 IP {vip}，DNS {}", dns.join("/")));
                    self.log(format!("分流网段：{routes_desc}"));
                }
                UiEvent::SessionStats { tx_bytes, rx_bytes, gateway_latency_ms } => {
                    if let Some((ptx, prx, at)) = self.last_sample {
                        let dt = at.elapsed().as_secs_f32().max(0.05);
                        let r_down = (rx_bytes.saturating_sub(prx) as f32 / dt).max(0.0);
                        let r_up = (tx_bytes.saturating_sub(ptx) as f32 / dt).max(0.0);
                        self.rx_rate = if self.rx_rate == 0.0 { r_down } else { self.rx_rate * 0.4 + r_down * 0.6 };
                        self.tx_rate = if self.tx_rate == 0.0 { r_up } else { self.tx_rate * 0.4 + r_up * 0.6 };
                    }
                    self.last_sample = Some((tx_bytes, rx_bytes, Instant::now()));
                    self.rx_total = rx_bytes;
                    self.tx_total = tx_bytes;
                    self.rx_hist.push_back(self.rx_rate);
                    self.tx_hist.push_back(self.tx_rate);
                    while self.rx_hist.len() > 60 {
                        self.rx_hist.pop_front();
                    }
                    while self.tx_hist.len() > 60 {
                        self.tx_hist.pop_front();
                    }
                    if gateway_latency_ms.is_some() {
                        self.gateway_latency_ms = gateway_latency_ms;
                    }
                }
                UiEvent::SessionStopped { error } => {
                    self.connected = false;
                    self.connecting = false;
                    self.mfa_prompt = None;
                    self.session_vip.clear();
                    self.connected_since = None;
                    self.rx_rate = 0.0;
                    self.tx_rate = 0.0;
                    self.rx_total = 0;
                    self.tx_total = 0;
                    self.last_sample = None;
                    self.gateway_latency_ms = None;
                    self.rx_hist = VecDeque::from(vec![0.0; 60]);
                    self.tx_hist = VecDeque::from(vec![0.0; 60]);
                    self.gen_label = "自动识别".into();
                    self.dns_ready = false;
                    self.routes_summary = "连接后自动获取".into();
                    self.status_state = "disconnected".into();
                    self.status_detail = None;
                    if let Some(e) = error {
                        self.log(format!("连接结束: {e}"));
                        self.status_state = "error".into();
                        self.error_message = Some(e);
                    } else {
                        self.error_message = None;
                    }
                }
                UiEvent::MfaRequired { prompt } => {
                    self.log(format!("需要二次验证: {prompt}"));
                    self.mfa_prompt = Some(prompt);
                    self.f_mfa.update(cx, |i, cx| i.set_text("", window, cx));
                    window.focus(&self.f_mfa.focus_handle(cx), cx);
                }
                UiEvent::ProbeDone { token, result } => {
                    if token != self.active_probe_token {
                        continue;
                    }
                    match self.probe_context {
                        ProbeContext::Wizard => {
                            self.wiz_busy = false;
                            match result {
                                Ok(info) => {
                                    let (gen, label) = match info.detected_protocol.as_str() {
                                        "legacy" => ("legacy", "Legacy 代际"),
                                        "v1" => ("v1", "V1 代际（新版加密协议）"),
                                        _ => ("auto", "连接时自动识别"),
                                    };
                                    self.wiz_protocol_applied = gen.into();
                                    let pin_note = if !info.system_ca_trusted && !info.leaf_sha256.is_empty() {
                                        self.wiz_pin_applied = info.leaf_sha256.clone();
                                        "自签证书指纹已自动固定"
                                    } else {
                                        self.wiz_pin_applied.clear();
                                        "证书链受系统信任"
                                    };
                                    self.wiz_summary_line = format!("{label} · {} · {pin_note}", info.tls_version);
                                    self.wiz_error = None;
                                    self.wiz_step = 2;
                                    self.log(format!("向导自动识别完成：{}（{}，CA 信任={}）", info.detected_protocol, info.tls_version, info.system_ca_trusted));
                                    self.focus_target = Some(FocusTarget::WUser);
                                }
                                Err(e) => {
                                    self.wiz_error = Some(e.clone());
                                    self.log(format!("向导探测网关失败: {e}"));
                                }
                            }
                        }
                        ProbeContext::Advanced => {
                            self.adv_probe_busy = false;
                            match result {
                                Ok(info) => {
                                    if !info.leaf_sha256.is_empty() {
                                        self.f_pin.update(cx, |i, cx| i.set_text(&info.leaf_sha256, window, cx));
                                    }
                                    if info.detected_protocol == "legacy" || info.detected_protocol == "v1" {
                                        self.adv_protocol = info.detected_protocol.clone();
                                    }
                                    self.adv_probe_note = Some(format!(
                                        "探测成功：代际 {}，{}，证书指纹已填入（保存后生效）",
                                        info.detected_protocol, info.tls_version
                                    ));
                                    self.show_toast("探测完成，已应用识别结果", false);
                                }
                                Err(e) => {
                                    self.adv_probe_note = Some(format!("探测失败：{e}"));
                                    self.show_toast(format!("探测失败: {e}"), true);
                                }
                            }
                        }
                    }
                }
            }
        }
        if self.view == PageView::Logs && self.logs_dirty {
            self.logs_dirty = false;
            self.log_scroll.scroll_to_bottom();
        }
        if any {
            cx.notify();
        }
    }

    fn current_selected_profile(&self) -> Option<Profile> {
        self.profiles.iter().find(|p| p.id == self.selected_id).cloned()
    }

    fn set_text(input: &Entity<TextInput>, val: &str, window: &mut Window, cx: &mut Context<Self>) {
        input.update(cx, |i, cx| i.set_text(val, window, cx));
    }

    fn open_advanced_for(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if (self.connected || self.connecting) && self.connected_id != id {
            self.show_toast("请先断开当前连接再编辑其他配置", true);
            cx.notify();
            return;
        }
        let Some(p) = self.profiles.iter().find(|x| x.id == id).cloned() else { return };
        if self.view != PageView::Advanced {
            self.adv_back = self.view;
        }
        self.adv_editing_id = p.id.clone();
        Self::set_text(&self.f_name, &p.name, window, cx);
        Self::set_text(&self.f_gateway, &p.gateway, window, cx);
        Self::set_text(&self.f_user, &p.username, window, cx);
        Self::set_text(&self.f_password, &bridge::load_password(&p.id), window, cx);
        Self::set_text(&self.f_domain, &p.domain, window, cx);
        Self::set_text(&self.f_listen, &p.listen, window, cx);
        Self::set_text(&self.f_routes, &p.custom_routes, window, cx);
        Self::set_text(&self.f_ca, &p.ca_file, window, cx);
        Self::set_text(&self.f_pin, &p.pin_sha256, window, cx);
        self.adv_protocol = p.protocol;
        self.adv_transport = p.transport;
        self.adv_full_tunnel = p.full_tunnel;
        self.adv_tls12_only = p.tls1_2_only;
        self.adv_probe_busy = false;
        self.adv_probe_note = None;
        self.delete_confirm = false;
        self.switch_view(PageView::Advanced, cx);
    }

    fn open_wizard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        Self::set_text(&self.w_name, "", _window, cx);
        Self::set_text(&self.w_gateway, "", _window, cx);
        Self::set_text(&self.w_user, "", _window, cx);
        Self::set_text(&self.w_password, "", _window, cx);
        self.wiz_step = 1;
        self.wiz_busy = false;
        self.wiz_error = None;
        self.wiz_protocol_applied = "auto".into();
        self.wiz_pin_applied.clear();
        self.wiz_summary_line.clear();
        self.show_wizard = true;
        self.focus_target = Some(FocusTarget::WName);
        cx.notify();
    }

    fn close_wizard(&mut self, cx: &mut Context<Self>) {
        if self.wiz_busy {
            self.active_probe_token = 0;
            self.wiz_busy = false;
        }
        self.show_wizard = false;
        self.wiz_step = 1;
        self.wiz_error = None;
        cx.notify();
    }

    fn do_wizard_next(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.wiz_busy {
            return;
        }
        let name = self.w_name.read(cx).value().trim().to_string();
        let gw = self.w_gateway.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.wiz_error = Some("请先给这个连接起一个名称，例如「公司内网」".into());
            cx.notify();
            return;
        }
        if gw.is_empty() {
            self.wiz_error = Some("请填写远程网关地址（支持域名或 IP，可带端口）".into());
            cx.notify();
            return;
        }
        self.probe_seq += 1;
        self.active_probe_token = self.probe_seq;
        self.probe_context = ProbeContext::Wizard;
        self.wiz_busy = true;
        self.wiz_error = None;
        self.log(format!("正在探测网关 {gw} 并自动识别协议代际…"));
        self.bridge.probe(gw, self.active_probe_token);
        cx.notify();
    }

    fn do_wizard_finish(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let name = self.w_name.read(cx).value().trim().to_string();
        let gateway = self.w_gateway.read(cx).value().trim().to_string();
        let username = self.w_user.read(cx).value().trim().to_string();
        let password = self.w_password.read(cx).value();
        if username.is_empty() || password.is_empty() {
            self.show_toast("请完整填写用户名和密码", true);
            cx.notify();
            return;
        }
        let mut p = Profile {
            name,
            gateway,
            username,
            protocol: self.wiz_protocol_applied.clone(),
            pin_sha256: self.wiz_pin_applied.clone(),
            ..Default::default()
        };
        if let Err(e) = p.to_client_config().pin_hex() {
            self.show_toast(e, true);
            return;
        }
        if p.name.is_empty() {
            p.name = "新连接".into();
        }
        let id = p.id.clone();
        if let Err(e) = bridge::save_password(&id, &password) {
            self.show_toast(format!("密码保存失败: {e}"), true);
            self.log(format!("本地密码文件写入失败: {e}"));
            cx.notify();
            return;
        }
        self.profiles.push(p.clone());
        self.selected_id = id.clone();
        self.adv_editing_id = id;
        if let Err(e) = bridge::save_profiles(&self.profiles) {
            self.show_toast(format!("配置保存失败: {e}"), true);
        } else {
            self.show_toast(format!("已添加「{}」，凭据已保存在本机", p.name), false);
        }
        self.log(format!("新建配置「{}」完成（协议 {}）", p.name, p.protocol_label()));
        self.wiz_busy = false;
        self.wiz_step = 1;
        self.show_wizard = false;
        self.switch_view(PageView::Home, cx);
        cx.notify();
    }

    fn save_advanced(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let id = self.adv_editing_id.clone();
        let base = self.profiles.iter().find(|p| p.id == id).cloned().unwrap_or_default();
        let gateway = self.f_gateway.read(cx).value().trim().to_string();
        if gateway.is_empty() {
            self.show_toast("远程网关不能为空", true);
            cx.notify();
            return;
        }
        let listen = self.f_listen.read(cx).value().trim().to_string();
        let p = Profile {
            id: base.id.clone(),
            name: {
                let n = self.f_name.read(cx).value().trim().to_string();
                if n.is_empty() { "未命名连接".into() } else { n }
            },
            gateway,
            username: self.f_user.read(cx).value().trim().to_string(),
            domain: self.f_domain.read(cx).value().trim().to_string(),
            protocol: self.adv_protocol.clone(),
            transport: self.adv_transport.clone(),
            listen: if listen.is_empty() { "127.0.0.1:1080".into() } else { listen },
            custom_routes: self.f_routes.read(cx).value(),
            full_tunnel: self.adv_full_tunnel,
            ca_file: self.f_ca.read(cx).value().trim().to_string(),
            pin_sha256: self.f_pin.read(cx).value().trim().to_string(),
            tls1_2_only: self.adv_tls12_only,
        };
        if let Err(e) = p.to_client_config().pin_hex() {
            self.show_toast(e, true);
            cx.notify();
            return;
        }
        if let Err(e) = bridge::save_password(&p.id, &self.f_password.read(cx).value()) {
            self.show_toast(format!("保存密码失败: {e}"), true);
            cx.notify();
            return;
        }
        if let Some(slot) = self.profiles.iter_mut().find(|x| x.id == p.id) {
            *slot = p.clone();
        } else {
            self.profiles.push(p.clone());
        }
        self.selected_id = p.id.clone();
        if let Err(e) = bridge::save_profiles(&self.profiles) {
            self.show_toast(format!("保存失败: {e}"), true);
        } else {
            let note = if self.connected { "配置已保存（当前连接下次重连生效）" } else { "配置已保存" };
            self.show_toast(note, false);
            self.log(format!("保存配置「{}」", p.name));
            let back = self.adv_back;
            self.switch_view(back, cx);
        }
    }

    fn delete_current_advanced(&mut self, cx: &mut Context<Self>) {
        if self.connected || self.connecting {
            self.show_toast("请先断开连接再删除配置", true);
            cx.notify();
            return;
        }
        let id = self.adv_editing_id.clone();
        let Some(idx) = self.profiles.iter().position(|p| p.id == id) else { return };
        if !self.delete_confirm {
            self.delete_confirm = true;
            cx.notify();
            return;
        }
        let removed = self.profiles.remove(idx);
        bridge::delete_password(&removed.id);
        let _ = bridge::save_profiles(&self.profiles);
        self.delete_confirm = false;
        if let Some(next) = self.profiles.get(idx.saturating_sub(1).min(self.profiles.len().saturating_sub(1))).or_else(|| self.profiles.first()) {
            self.selected_id = next.id.clone();
        } else {
            self.selected_id.clear();
        }
        self.log(format!("已删除配置「{}」", removed.name));
        self.show_toast(format!("已删除「{}」", removed.name), false);
        self.switch_view(PageView::Profiles, cx);
    }

    fn do_toggle_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.connected || self.connecting {
            self.bridge.disconnect();
            self.connected = false;
            self.connecting = false;
            self.connected_since = None;
            self.session_vip.clear();
            self.rx_rate = 0.0;
            self.tx_rate = 0.0;
            self.rx_total = 0;
            self.tx_total = 0;
            self.last_sample = None;
            self.gateway_latency_ms = None;
            self.rx_hist = VecDeque::from(vec![0.0; 60]);
            self.tx_hist = VecDeque::from(vec![0.0; 60]);
            self.gen_label = "自动识别".into();
            self.dns_ready = false;
            self.routes_summary = "连接后自动获取".into();
            self.status_state = "disconnected".into();
            self.status_detail = None;
            self.error_message = None;
            self.mfa_prompt = None;
            self.log("用户主动断开连接");
            cx.notify();
            return;
        }
        let Some(p) = self.current_selected_profile() else {
            self.open_wizard(window, cx);
            return;
        };
        let pw = bridge::load_password(&p.id);
        if p.gateway.trim().is_empty() || p.username.trim().is_empty() || pw.is_empty() {
            self.open_advanced_for(&p.id, window, cx);
            if p.username.trim().is_empty() {
                self.focus_target = Some(FocusTarget::FUser);
            } else {
                self.focus_target = Some(FocusTarget::FPassword);
            }
            self.show_toast("首次使用请补充用户名和密码（只保存在本机）", false);
            return;
        }
        self.connecting = true;
        self.connected = false;
        self.status_state = "connecting".into();
        self.status_detail = Some("正在与网关建立加密隧道…".into());
        self.error_message = None;
        self.mfa_prompt = None;
        self.connected_id = p.id.clone();
        self.connected_label = p.name.clone();
        self.log(format!("启动无感系统代理连接「{}」（{}）", p.name, p.gateway));
        self.bridge.connect(p, pw);
        cx.notify();
    }

    fn on_toggle_connect_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.do_toggle_connect(window, cx);
    }

    fn do_submit_mfa(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.f_mfa.read(cx).value().trim().to_string();
        if self.mfa_prompt.is_some() && !code.is_empty() {
            self.bridge.submit_mfa(code);
            self.mfa_prompt = None;
            Self::set_text(&self.f_mfa, "", window, cx);
            self.log("已提交二次验证码");
            cx.notify();
        }
    }

    fn on_action_submit(&mut self, _: &SubmitAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.mfa_prompt.is_some() {
            self.do_submit_mfa(window, cx);
            return;
        }
        if self.show_wizard {
            if self.wiz_step == 1 {
                self.do_wizard_next(window, cx);
            } else {
                self.do_wizard_finish(window, cx);
            }
            return;
        }
        if self.view == PageView::Home {
            self.do_toggle_connect(window, cx);
        }
    }

    fn on_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let profiles = self.profiles.clone();
        if profiles.is_empty() {
            self.show_toast("当前没有可导出的配置", true);
            cx.notify();
            return;
        }
        let count = profiles.len();
        let dir = downloads_dir().unwrap_or_else(bridge::config_dir);
        let receiver = cx.prompt_for_new_path(&dir, Some("seconext-profiles.json"));
        cx.spawn_in(window, async move |view, cx| {
            if let Ok(Ok(Some(path))) = receiver.await {
                let path = if path.extension().and_then(|e| e.to_str()) == Some("json") { path } else { path.with_extension("json") };
                let result = bridge::export_profiles_json(&profiles).and_then(|json| {
                    std::fs::write(&path, format!("{json}\n")).map_err(|e| format!("写入失败: {e}"))
                });
                let _ = view.update_in(cx, |this, _, cx| {
                    match result {
                        Ok(()) => {
                            this.log(format!("已导出配置到 {}", path.display()));
                            this.show_toast(format!("已导出 {count} 个配置（不含用户名与密码）"), false);
                        }
                        Err(e) => this.show_toast(format!("导出失败: {e}"), true),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn on_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.connected || self.connecting {
            self.show_toast("请先断开连接再导入配置", true);
            cx.notify();
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("导入 SecoNext 配置".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(path) = paths.into_iter().next() {
                    let parsed = std::fs::read_to_string(&path)
                        .map_err(|e| format!("读取文件失败: {e}"))
                        .and_then(|raw| bridge::import_profiles_json(&raw));
                    let _ = view.update_in(cx, |this, _window, cx| {
                        match parsed {
                            Ok(imported) => {
                                let count = imported.len();
                                if let Some(first) = imported.first() {
                                    this.selected_id = first.id.clone();
                                }
                                this.profiles.extend(imported);
                                let _ = bridge::save_profiles(&this.profiles);
                                this.log(format!("从 {} 导入 {count} 个配置", path.display()));
                                this.show_toast(format!("已导入 {count} 个配置（不含账号密码，请补充本机凭据）"), false);
                            }
                            Err(e) => this.show_toast(e, true),
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn render_rail(&mut self, cx: &mut Context<Self>, t: &Theme) -> Div {
        let items = [
            (PageView::Home, "rail-home", "主页", ICON_GRID),
            (PageView::Profiles, "rail-profiles", "配置", ICON_DOC),
            (PageView::Logs, "rail-logs", "日志", ICON_LOGS),
        ];
        let mut nav_body = div()
            .flex_1()
            .w_full()
            .bg(rgba(t.rail_bg))
            .border_r_1()
            .border_color(rgba(t.border))
            .pt(px(8.))
            .pb_5()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.));

        for (pv, id, label, ic) in items {
            let active = self.view == pv || (pv == PageView::Profiles && self.view == PageView::Advanced);
            nav_body = nav_body.child(rail_item(cx, t, id, label, ic, active, move |this, _, _, cx| this.switch_view(pv, cx)));
        }

        nav_body = nav_body.child(div().flex_1()).child(
            rail_item(cx, t, "rail-about", "关于", ICON_INFO, self.view == PageView::About, |this, _, _, cx| this.switch_view(PageView::About, cx)),
        );

        div()
            .w(px(72.))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .child(div().h(px(58.)).w_full().flex_shrink_0().bg(rgba(t.rail_bg)))
            .child(nav_body)
    }

    fn page_header(&self, title: &str, subtitle: String, actions: gpui::AnyElement, t: &Theme) -> Div {
        div()
            .pt(px(24.))
            .px_7()
            .pb_5()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().text_size(px(26.)).font_weight(FontWeight::BOLD).text_color(rgba(t.text)).child(title.to_string()))
                    .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child(subtitle)),
            )
            .child(actions)
    }

    fn render_home(&mut self, cx: &mut Context<Self>, t: &Theme) -> gpui::AnyElement {
        let actions = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                pill_btn("home-new", "+ 新建连接", true, t, cx.listener(|this, _, window, cx| this.open_wizard(window, cx))),
            )
            .child(if self.profiles.is_empty() {
                div().into_any_element()
            } else {
                pill_btn("home-adv", "高级配置", false, t, cx.listener(|this, _, window, cx| {
                    if let Some(p) = this.current_selected_profile() {
                        this.open_advanced_for(&p.id, window, cx);
                    }
                })).into_any_element()
            });

        let header = self.page_header("主页", "无感系统代理 · 内网自动分流".into(), actions.into_any_element(), t);

        if self.profiles.is_empty() {
            let empty = t.card()
                .mx_7()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_4()
                .mb_7()
                .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(t.text)).child("还没有连接配置"))
                .child(div().text_size(px(13.)).text_color(rgba(t.muted)).child("点击右上角「新建连接」，两步引导完成设置"))
                .child(pill_btn("empty-wiz", "+ 新建连接", true, t, cx.listener(|this, _, window, cx| this.open_wizard(window, cx))));
            return div().flex_1().min_h(px(0.)).flex().flex_col().child(header).child(empty).into_any_element();
        }

        let display_name = if (self.connected || self.connecting) && !self.connected_label.is_empty() {
            self.connected_label.clone()
        } else {
            self.current_selected_profile().map(|p| p.name).unwrap_or_else(|| "未选择".into())
        };
        let status_label = match self.status_state.as_str() {
            "connected" => "已连接",
            "connecting" | "reconnecting" => "正在连接",
            "error" => "连接异常",
            _ => "未连接",
        };
        let (badge_bg, badge_fg) = match self.status_state.as_str() {
            "connected" => (t.success_soft, t.success),
            "connecting" | "reconnecting" => (t.accent_soft, t.accent_text),
            "error" => (t.danger_soft, t.danger),
            _ => (t.btn2_bg, t.muted),
        };

        let power_bg = if self.connected { t.success } else { t.accent };
        let outer_ring_bg = if self.connected { t.success_soft } else { t.accent_soft };
        let power_core = div()
            .w(px(78.))
            .h(px(78.))
            .rounded_full()
            .bg(rgba(power_bg))
            .hover(|s| s.bg(rgba(if self.connected { 0x10b981ff } else { t.accent_hover })))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(ICON_POWER, 32., 0xffffffff));

        let power_wrap = div()
            .w(px(96.))
            .h(px(96.))
            .rounded_full()
            .bg(rgba(outer_ring_bg))
            .flex()
            .items_center()
            .justify_center()
            .child(power_core);

        let power_outer = div()
            .id("home-power-btn")
            .cursor_pointer()
            .flex_shrink_0()
            .on_click(cx.listener(Self::on_toggle_connect_click))
            .child(power_wrap);

        let mut main_card = t.card()
            .flex_1()
            .min_w(px(0.))
            .h(px(218.))
            .p(px(24.))
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(icon(ICON_SLIDERS, 15., t.muted))
                            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.muted)).child("状态"))
                            .child(t.status_pill(status_label, badge_bg, badge_fg)),
                    )
                    .child(
                        div()
                            .id("home-goto-profiles")
                            .h(px(32.))
                            .px_3()
                            .rounded_xl()
                            .bg(rgba(t.btn2_bg))
                            .hover(|s| s.bg(rgba(t.btn2_hover)))
                            .cursor_pointer()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .on_click(cx.listener(|this, _, _, cx| this.switch_view(PageView::Profiles, cx)))
                            .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.text)).child(format!("配置：{display_name}")))
                            .child(icon(ICON_CHEVRON_RIGHT, 13., t.muted)),
                    ),
            );

        let vip_val = if self.connected && !self.session_vip.is_empty() { self.session_vip.clone() } else { "—".into() };
        let uptime_val = self.connected_since.map(|s| fmt_uptime(s.elapsed().as_secs())).unwrap_or_else(|| "--:--:--".into());
        let sub_text = if self.connecting {
            self.status_detail.clone().unwrap_or_else(|| "正在建立加密隧道…".into())
        } else if self.connected {
            "点击右侧圆钮断开连接".into()
        } else {
            "点击右侧圆钮一键连接".into()
        };

        main_card = main_card.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child("分配的虚拟 IP"))
                                .child(div().text_size(px(28.)).font_weight(FontWeight::BOLD).text_color(rgba(t.text)).child(vip_val)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_6()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .child(div().text_size(px(11.)).text_color(rgba(t.muted)).child("运行时长"))
                                        .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(t.text)).child(uptime_val)),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .child(div().text_size(px(11.)).text_color(rgba(t.muted)).child("提示"))
                                        .child(div().text_size(px(13.)).text_color(rgba(t.muted)).child(sub_text)),
                                ),
                        ),
                )
                .child(if self.connecting {
                    power_outer.with_animation("power-connecting-pulse", Animation::new(Duration::from_millis(800)).repeat().with_easing(linear), |el, delta| el.opacity(0.55 + 0.45 * delta)).into_any_element()
                } else {
                    power_outer.into_any_element()
                }),
        );

        let proxy_state_pill = if self.connected {
            t.status_pill("已生效", t.success_soft, t.success)
        } else {
            t.status_pill("未开启", t.btn2_bg, t.muted)
        };
        let sys_card = t.card()
            .w(px(276.))
            .flex_shrink_0()
            .h(px(218.))
            .p(px(22.))
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.text)).child("系统代理"))
                    .child(proxy_state_pill),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(info_sub_row(t, "内网网段", "走 VPN 隧道"))
                    .child(info_sub_row(t, "其他公网", "本机直连")),
            );

        let lat_text = self.gateway_latency_ms.map(|ms| format!("{ms} ms")).unwrap_or_else(|| "—".into());
        let lat_sub = match self.gateway_latency_ms {
            Some(ms) if ms < 60 => "链路延迟良好",
            Some(ms) if ms < 150 => "链路延迟一般",
            Some(_) => "链路延迟较高",
            None => if self.connected { "正在测量网关延迟…" } else { "连接后自动测量" },
        };
        let lat_color = match self.gateway_latency_ms {
            Some(ms) if ms < 60 => t.success,
            Some(ms) if ms < 150 => 0xf59e0bff,
            Some(_) => t.danger,
            None => t.muted,
        };
        let total_all = self.rx_total.saturating_add(self.tx_total);

        let speed_card = t.card()
            .flex_1()
            .min_w(px(0.))
            .h(px(114.))
            .p(px(20.))
            .flex()
            .flex_col()
            .justify_between()
            .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.muted)).child("实时速率"))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_5()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_size(px(11.)).text_color(rgba(t.muted)).child("↓ 下载"))
                            .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).text_color(rgba(t.text)).child(fmt_rate(self.rx_rate))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_size(px(11.)).text_color(rgba(t.muted)).child("↑ 上传"))
                            .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).text_color(rgba(t.text)).child(fmt_rate(self.tx_rate))),
                    ),
            );

        let lat_card = t.card()
            .flex_1()
            .min_w(px(0.))
            .h(px(114.))
            .p(px(20.))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.muted)).child("网关延迟"))
                    .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(rgba(lat_color))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().text_size(px(24.)).font_weight(FontWeight::BOLD).text_color(rgba(t.text)).child(lat_text))
                    .child(div().text_size(px(11.)).text_color(rgba(t.muted)).child(lat_sub)),
            );

        let traffic_card = t.card()
            .flex_1()
            .min_w(px(0.))
            .h(px(114.))
            .p(px(20.))
            .flex()
            .flex_col()
            .justify_between()
            .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.muted)).child("累计总流量"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().text_size(px(24.)).font_weight(FontWeight::BOLD).text_color(rgba(t.text)).child(fmt_bytes(total_all)))
                    .child(div().text_size(px(11.)).text_color(rgba(t.muted)).child(format!("↓ {} · ↑ {}", fmt_bytes(self.rx_total), fmt_bytes(self.tx_total)))),
            );

        let mut body = div()
            .flex_1()
            .min_h(px(0.))
            .px_7()
            .pb_7()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().flex().flex_row().items_center().gap_4().child(main_card).child(sys_card))
            .child(div().flex().flex_row().items_center().gap_4().child(speed_card).child(lat_card).child(traffic_card))
            .child(self.render_trend_and_summary(cx, &t));

        if let Some(err) = self.error_message.clone() {
            body = body.child(
                div()
                    .p_4()
                    .rounded_2xl()
                    .bg(rgba(t.danger_soft))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(div().flex_1().text_size(px(12.)).text_color(rgba(t.danger)).child(format!("连接未成功：{err}")))
                    .child(pill_btn("home-err-logs", "查看日志", false, t, cx.listener(|this, _, _, cx| this.switch_view(PageView::Logs, cx)))),
            );
        }

        div().flex_1().min_h(px(0.)).flex().flex_col().child(header).child(body).into_any_element()
    }

    fn render_trend_and_summary(&self, _cx: &mut Context<Self>, t: &Theme) -> Div {
        let c_down = t.accent;
        let c_up: u32 = 0x14b8a6ff;
        let grid_col = t.track;
        let peak = self.rx_hist.iter().chain(self.tx_hist.iter()).cloned().fold(0.0_f32, f32::max);
        let max_v = peak.max(1024.0);

        let hist_rx = self.rx_hist.clone();
        let hist_tx = self.tx_hist.clone();
        let chart = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let o = bounds.origin;
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                if w < 10.0 || h < 10.0 {
                    return;
                }
                for frac in [0.33_f32, 0.66, 1.0] {
                    let y = o.y + px(h * frac);
                    let mut g = PathBuilder::stroke(px(1.));
                    g.move_to(point(o.x + px(2.0), y));
                    g.line_to(point(o.x + px(w - 2.0), y));
                    if let Ok(gp) = g.build() {
                        window.paint_path(gp, rgba(grid_col));
                    }
                }
                if let Some(fill_p) = sparkline_path(o, w, h, &hist_rx, max_v, true) {
                    window.paint_path(fill_p, rgba((c_down & 0xffffff00) | 0x1c));
                }
                if let Some(line_tx) = line_stroke_path(o, w, h, &hist_tx, max_v) {
                    window.paint_path(line_tx, rgba(c_up));
                }
                if let Some(line_rx) = line_stroke_path(o, w, h, &hist_rx, max_v) {
                    window.paint_path(line_rx, rgba(c_down));
                }
            },
        )
        .flex_1()
        .min_h(px(0.))
        .w_full();

        let legend_dot = |col: u32, label: &str| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(rgba(col)))
                .child(div().text_size(px(11.)).text_color(rgba(t.muted)).child(label.to_string()))
        };

        let trend_card = t.card()
            .flex_1()
            .min_w(px(0.))
            .h(px(150.))
            .p(px(18.))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_4()
                            .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.text)).child("速率走势"))
                            .child(legend_dot(c_down, "↓ 下载"))
                            .child(legend_dot(c_up, "↑ 上传")),
                    )
                    .child(div().text_size(px(11.)).text_color(rgba(t.muted)).child(format!("峰值 {}", fmt_rate(peak)))),
            )
            .child(chart);

        let summary_row = |label: &str, val: String, dot: Option<u32>| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child(label.to_string()))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.))
                        .child(if let Some(col) = dot {
                            div().w(px(6.)).h(px(6.)).rounded_full().bg(rgba(col)).into_any_element()
                        } else {
                            div().w(px(0.)).h(px(0.)).into_any_element()
                        })
                        .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.text)).child(val)),
                )
        };

        let summary_card = t.card()
            .w(px(324.))
            .flex_shrink_0()
            .h(px(150.))
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.text)).child("隧道状态摘要"))
            .child(
                div()
                    .flex_1()
                    .rounded_2xl()
                    .bg(rgba(t.card_sub))
                    .px_3()
                    .py(px(6.))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(summary_row("协议代际", self.gen_label.clone(), None))
                    .child(summary_row("内网 DNS", if self.dns_ready { "已就绪".into() } else { "未获取".into() }, Some(if self.dns_ready { t.success } else { t.dim })))
                    .child(summary_row("分流规则", self.routes_summary.clone(), None)),
            );

        div().flex().flex_row().items_center().gap_4().child(trend_card).child(summary_card)
    }

    fn render_profiles(&mut self, cx: &mut Context<Self>, t: &Theme) -> gpui::AnyElement {
        let plus_circle = div()
            .id("profiles-add-btn")
            .w(px(44.))
            .h(px(44.))
            .rounded_full()
            .bg(rgba(t.btn2_bg))
            .border_1()
            .border_color(rgba(t.border))
            .hover(|s| s.bg(rgba(t.btn2_hover)))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, window, cx| this.open_wizard(window, cx)))
            .child(icon(ICON_PLUS, 20., t.text));

        let header = self.page_header("配置", "点击卡片左侧切换当前连接；使用右侧按钮连接或调整参数".into(), plus_circle.into_any_element(), t);

        let mut list = div().flex().flex_col().gap_3();
        for p in &self.profiles {
            let id = p.id.clone();
            let id_conn = id.clone();
            let id_adv = id.clone();
            let is_sel = p.id == self.selected_id;
            let is_conn = self.connected && self.connected_id == p.id;
            let sub = if is_conn {
                "当前连接正在使用此配置".to_string()
            } else if is_sel {
                "当前默认连接".to_string()
            } else {
                "华为 SSL VPN 连接".to_string()
            };

            let check_badge: gpui::AnyElement = if is_sel || is_conn {
                div()
                    .w(px(26.))
                    .h(px(26.))
                    .rounded_full()
                    .bg(rgba(t.accent))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(ICON_CHECK, 15., 0xffffffff))
                    .into_any_element()
            } else {
                div()
                    .w(px(24.))
                    .h(px(24.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgba(t.track))
                    .into_any_element()
            };

            let row = div()
                .w_full()
                .rounded_3xl()
                .bg(rgba(if is_sel { t.accent_soft } else { t.card }))
                .border_1()
                .border_color(rgba(if is_sel { t.accent } else { t.border }))
                .px_5()
                .py(px(18.))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .id(format!("profile-pick-{id}"))
                        .flex_1()
                        .min_w(px(0.))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if (this.connected || this.connecting) && this.selected_id != id {
                                this.show_toast("请先断开当前连接再切换配置", true);
                                cx.notify();
                                return;
                            }
                            this.selected_id = id.clone();
                            this.error_message = None;
                            cx.notify();
                        }))
                        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(t.text)).child(p.name.clone()))
                        .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child(sub)),
                )
                .child(check_badge)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(pill_btn(
                            &format!("card-connect-{id_conn}"),
                            if is_conn { "断开" } else { "连接" },
                            is_conn,
                            t,
                            cx.listener(move |this, _, window, cx| {
                                if !this.connected && !this.connecting {
                                    this.selected_id = id_conn.clone();
                                    this.switch_view(PageView::Home, cx);
                                }
                                this.do_toggle_connect(window, cx);
                            }),
                        ))
                        .child(
                            div()
                                .id(format!("adv-btn-{id_adv}"))
                                .h(px(36.))
                                .px_3()
                                .rounded_xl()
                                .bg(rgba(t.btn2_bg))
                                .hover(|s| s.bg(rgba(t.btn2_hover)))
                                .cursor_pointer()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(5.))
                                .on_click(cx.listener(move |this, _, window, cx| this.open_advanced_for(&id_adv, window, cx)))
                                .child(icon(ICON_SLIDERS, 13., t.muted))
                                .child(div().text_size(px(12.)).text_color(rgba(t.text)).child("高级配置")),
                        ),
                );

            list = list.child(row);
        }

        if self.profiles.is_empty() {
            list = list.child(
                div()
                    .p_8()
                    .rounded_3xl()
                    .bg(rgba(t.card))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .child(div().text_size(px(15.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.text)).child("暂无连接配置"))
                    .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child("点击右上角 + 按钮通过引导创建第一个华为 SSL VPN 连接")),
            );
        }

        div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .px_7()
                    .pb_6()
                    .child(
                        div()
                            .id("profiles-scroll")
                            .size_full()
                            .overflow_scroll()
                            .child(div().max_w(px(820.)).w_full().child(list)),
                    ),
            )
            .into_any_element()
    }

    fn render_advanced(&mut self, cx: &mut Context<Self>, t: &Theme) -> gpui::AnyElement {
        let editing_name = self.f_name.read(cx).value();
        let actions = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(pill_btn("adv-cancel", "取消", false, t, cx.listener(|this, _, _, cx| {
                let back = this.adv_back;
                this.switch_view(back, cx);
            })))
            .child(pill_btn("adv-save-top", "保存修改", true, t, cx.listener(|this, _, window, cx| this.save_advanced(window, cx))));

        let header = self.page_header("高级配置", format!("正在编辑：{editing_name} · 默认参数一般无需修改"), actions.into_any_element(), t);

        let proto_seg = segmented(cx, t, "adv-proto", &[("auto", "自动识别"), ("legacy", "Legacy"), ("v1", "V1")], &self.adv_protocol, |this, v| this.adv_protocol = v.to_string());
        let trans_seg = segmented(cx, t, "adv-trans", &[("auto", "自动"), ("tcp", "TCP"), ("udp", "UDP")], &self.adv_transport, |this, v| this.adv_transport = v.to_string());

        let probe_btn: gpui::AnyElement = if self.adv_probe_busy {
            div().h(px(36.)).px_3().rounded_lg().bg(rgba(t.btn2_bg)).opacity(0.6).flex().items_center().text_size(px(12.)).text_color(rgba(t.muted)).child("探测中…").into_any_element()
        } else {
            div()
                .id("adv-probe-btn")
                .h(px(36.))
                .px_3()
                .rounded_lg()
                .bg(rgba(t.btn2_bg))
                .hover(|s| s.bg(rgba(t.btn2_hover)))
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgba(t.text))
                .on_click(cx.listener(|this, _, _window, cx| {
                    let gw = this.f_gateway.read(cx).value().trim().to_string();
                    if gw.is_empty() {
                        this.show_toast("请先填写远程网关", true);
                        cx.notify();
                        return;
                    }
                    this.probe_seq += 1;
                    this.active_probe_token = this.probe_seq;
                    this.probe_context = ProbeContext::Advanced;
                    this.adv_probe_busy = true;
                    this.adv_probe_note = None;
                    this.bridge.probe(gw, this.active_probe_token);
                    cx.notify();
                }))
                .child("探测并填入")
                .into_any_element()
        };

        let pin_row = div()
            .flex()
            .flex_row()
            .items_end()
            .gap_2()
            .child(div().flex_1().min_w(px(0.)).child(field_block(t, "证书指纹（SHA-256）", &self.f_pin)))
            .child(probe_btn);

        let card_basic = t.card()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(card_title(t, "基础信息与登录凭据"))
            .child(div().flex().flex_row().gap_4().child(div().flex_1().min_w(px(0.)).child(field_block(t, "配置名称", &self.f_name))).child(div().flex_1().min_w(px(0.)).child(field_block(t, "远程网关", &self.f_gateway))))
            .child(div().flex().flex_row().gap_4().child(div().flex_1().min_w(px(0.)).child(field_block(t, "用户名", &self.f_user))).child(div().flex_1().min_w(px(0.)).child(field_block(t, "密码", &self.f_password))))
            .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child("密码仅保存在本机 ~/.config/seco-next/credentials.json（0600 权限），不使用系统钥匙串。"));

        let card_net = t.card()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(card_title(t, "协议与分流"))
            .child(div().flex().flex_row().gap_4().child(div().flex_1().child(labeled_control(t, "协议代际", proto_seg))).child(div().flex_1().child(labeled_control(t, "隧道传输方式", trans_seg))))
            .child(toggle_row(cx, t, "adv-ft", "全隧道模式", "开启后所有地址都走 VPN 隧道（默认仅内网网段走隧道）", self.adv_full_tunnel, |this| this.adv_full_tunnel = !this.adv_full_tunnel))
            .child(toggle_row(cx, t, "adv-tls12", "限制最高 TLS 1.2", "兼容官方 SecoClient 老网关指纹，通常保持开启", self.adv_tls12_only, |this| this.adv_tls12_only = !this.adv_tls12_only))
            .child(field_block(t, "进隧道的自定义网段", &self.f_routes))
            .child(div().text_size(px(11.)).text_color(rgba(t.dim)).child("逗号分隔 CIDR（如 10.0.0.0/8, 172.16.8.0/24）；留空自动使用网关下发的内网路由。"))
            .child(field_block(t, "认证域（可选）", &self.f_domain));

        let card_cert = t.card()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(card_title(t, "本地端口与证书"))
            .child(field_block(t, "本地代理监听地址", &self.f_listen))
            .child(pin_row)
            .child(field_block(t, "自定义 CA 证书路径（可选）", &self.f_ca));
        let card_cert = if let Some(note) = self.adv_probe_note.clone() {
            card_cert.child(div().text_size(px(12.)).text_color(rgba(if note.starts_with("探测成功") { t.success } else { t.danger })).child(note))
        } else { card_cert };

        let delete_btn: gpui::AnyElement = if self.profiles.is_empty() {
            div().into_any_element()
        } else {
            div()
                .id("adv-delete-btn")
                .h(px(36.))
                .px_4()
                .rounded_xl()
                .bg(rgba(t.danger_soft))
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgba(t.danger))
                .on_click(cx.listener(|this, _, _, cx| this.delete_current_advanced(cx)))
                .child(if self.delete_confirm { "再点一次确认删除" } else { "删除此配置" })
                .into_any_element()
        };

        let card_io = t.card()
            .p_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(card_title(t, "配置导入导出与删除"))
            .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child("导出文件只包含网关与连接参数，不包含用户名、密码等个人凭据。"))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .pt_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(pill_btn("adv-import", "导入配置", false, t, cx.listener(|this, _, window, cx| this.on_import(window, cx))))
                            .child(pill_btn("adv-export", "导出配置", false, t, cx.listener(|this, _, window, cx| this.on_export(window, cx)))),
                    )
                    .child(delete_btn),
            );

        div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .px_7()
                    .pb_6()
                    .child(
                        div()
                            .id("adv-scroll")
                            .size_full()
                            .overflow_scroll()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_4()
                                    .pb_2()
                                    .child(card_basic)
                                    .child(card_net)
                                    .child(card_cert)
                                    .child(card_io),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_about(&self, _cx: &mut Context<Self>, t: &Theme) -> gpui::AnyElement {
        let header = self.page_header("关于", format!("SecoNext v{APP_VERSION}"), div().into_any_element(), t);

        let ref_row = |name: &str, desc: &str, url_label: &str, url: &'static str| {
            div()
                .py(px(6.))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(t.text)).child(name.to_string()))
                        .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child(desc.to_string())),
                )
                .child(
                    div()
                        .id(format!("link-{}", name.replace(' ', "-")))
                        .px_3()
                        .py(px(6.))
                        .rounded_xl()
                        .bg(rgba(t.btn2_bg))
                        .hover(|s| s.bg(rgba(t.btn2_hover)))
                        .cursor_pointer()
                        .text_size(px(11.))
                        .text_color(rgba(t.accent_text))
                        .on_click(move |_, _, cx| cx.open_url(url))
                        .child(url_label.to_string()),
                )
        };

        let proto_card = t.card()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap_2()
            .child(card_title(t, "协议支持与参考内容"))
            .child(
                div()
                    .p_3()
                    .rounded_2xl()
                    .bg(rgba(t.card_sub))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(info_kv(t, "协议类型", "华为 SVN / USG SSL VPN（SecoClient / UniVPN NEM 协议）"))
                    .child(info_kv(t, "协议代际", "Legacy 与 V1（新建向导自动识别，支持手动指定）"))
                    .child(info_kv(t, "传输与认证", "TCP / UDP 数据面、二次验证码（MFA）、SHA-256 证书指纹固定")),
            )
            .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(t.muted)).pt_2().child("参考内容"))
            .child(ref_row("UniSpoke", "Legacy / V1 帧命令、UDP 密钥协商、模式 3 报文布局与重连流程参考（MIT）", "github.com/NixaVulpi/UniSpoke", "https://github.com/NixaVulpi/UniSpoke"))
            .child(ref_row("univpn-cli", "V1 密码认证 TLV 头、二次认证流程与证书指纹固定设计参考（MIT）", "github.com/howtomakeaname/univpn-cli", "https://github.com/howtomakeaname/univpn-cli"))
            .child(ref_row("Zed · GPUI", "原生界面框架与文本输入框基础实现参考（Apache-2.0）", "github.com/zed-industries/zed", "https://github.com/zed-industries/zed"));

        let dev_card = t.card()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap_2()
            .child(card_title(t, "开发者仓库与信息"))
            .child(
                div()
                    .py(px(4.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(div().text_size(px(13.)).text_color(rgba(t.muted)).child("开发者"))
                    .child(
                        div()
                            .id("dev-github-link")
                            .cursor_pointer()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgba(t.accent_text))
                            .on_click(|_, _, cx| cx.open_url("https://github.com/CoolingRabbit"))
                            .child("CoolingRabbit"),
                    ),
            )
            .child(
                div()
                    .py(px(4.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .py(px(4.))
                    .child(div().text_size(px(13.)).text_color(rgba(t.muted)).child("项目仓库"))
                    .child(
                        div()
                            .id("repo-link")
                            .cursor_pointer()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgba(t.accent_text))
                            .on_click(|_, _, cx| cx.open_url(REPO_URL))
                            .child(REPO_URL),
                    ),
            );

        div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .px_7()
                    .pb_6()
                    .child(
                        div()
                            .id("about-scroll")
                            .size_full()
                            .overflow_scroll()
                            .child(div().flex().flex_col().gap_4().pb_2().child(proto_card).child(dev_card)),
                    ),
            )
            .into_any_element()
    }

    fn render_logs(&mut self, cx: &mut Context<Self>, t: &Theme) -> gpui::AnyElement {
        let header = self.page_header(
            "运行日志",
            "记录连接过程、分流规则与系统代理状态".into(),
            pill_btn("logs-clear", "清空日志", false, t, cx.listener(|this, _, _, cx| {
                this.logs.clear();
                cx.notify();
            })).into_any_element(),
            t,
        );
        let mut list = div().flex().flex_col().gap(px(4.)).p_5();
        for line in &self.logs {
            let color = if line.contains("失败") || line.contains("错误") || line.contains("异常") {
                rgba(t.danger)
            } else if line.contains("已") || line.contains("建立") || line.contains("成功") {
                rgba(t.success)
            } else {
                rgba(t.muted)
            };
            list = list.child(div().text_size(px(12.)).text_color(color).child(line.clone()));
        }

        div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .px_7()
                    .pb_6()
                    .child(
                        div()
                            .id("logs-scroll")
                            .size_full()
                            .rounded_3xl()
                            .bg(rgba(t.card))
                            .border_1()
                            .border_color(rgba(t.border))
                            .overflow_scroll()
                            .track_scroll(&self.log_scroll)
                            .child(list),
                    ),
            )
            .into_any_element()
    }

    fn render_wizard_modal(&mut self, cx: &mut Context<Self>, t: &Theme) -> gpui::AnyElement {
        let step = self.wiz_step;
        let progress = div()
            .flex()
            .flex_row()
            .gap_2()
            .w_full()
            .child(div().flex_1().h(px(4.)).rounded_full().bg(rgba(t.accent)))
            .child(div().flex_1().h(px(4.)).rounded_full().bg(rgba(if step >= 2 { t.accent } else { t.track })));

        let card_title = if step == 1 { "新建连接" } else { "输入登录凭据" };
        let card_sub = if step == 1 {
            "填写名称和网关后，协议代际与证书信任会自动识别".to_string()
        } else {
            "凭据仅保存在本机私有配置中（不调用钥匙串）".to_string()
        };

        let content: gpui::AnyElement = if step == 1 {
            let mut col = div()
                .flex()
                .flex_col()
                .gap_4()
                .child(field_block(t, "配置名称", &self.w_name))
                .child(field_block(t, "远程网关", &self.w_gateway));
            if let Some(err) = self.wiz_error.clone() {
                col = col.child(
                    div()
                        .p_3()
                        .rounded_xl()
                        .bg(rgba(t.danger_soft))
                        .text_size(px(12.))
                        .text_color(rgba(t.danger))
                        .child(format!("无法识别该网关：{err}")),
                );
            }
            col.into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .p_3()
                        .rounded_xl()
                        .bg(rgba(t.success_soft))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(icon(ICON_CHECK, 16., t.success))
                        .child(div().text_size(px(12.)).text_color(rgba(t.text)).child(self.wiz_summary_line.clone())),
                )
                .child(field_block(t, "用户名", &self.w_user))
                .child(field_block(t, "密码", &self.w_password))
                .into_any_element()
        };

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .pt_2()
            .child(pill_btn("wiz-cancel", "取消", false, t, cx.listener(|this, _, _, cx| this.close_wizard(cx))))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(if step == 2 {
                        pill_btn("wiz-prev", "上一步", false, t, cx.listener(|this, _, window, cx| {
                            this.wiz_step = 1;
                            this.wiz_error = None;
                            this.focus_target = Some(FocusTarget::WGateway);
                            let _ = window;
                            cx.notify();
                        })).into_any_element()
                    } else {
                        div().into_any_element()
                    })
                    .child(if step == 1 {
                        let busy = self.wiz_busy;
                        pill_btn_disabled_aware(
                            "wiz-next",
                            if busy { "正在识别网关…" } else { "下一步" },
                            true,
                            busy,
                            t,
                            cx.listener(|this, _, window, cx| this.do_wizard_next(window, cx)),
                        )
                    } else {
                        pill_btn("wiz-finish", "完成并保存", true, t, cx.listener(|this, _, window, cx| this.do_wizard_finish(window, cx)))
                    }),
            );

        let card = t.card()
            .w(px(520.))
            .p(px(26.))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap_4()
            .child(progress)
            .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).text_color(rgba(t.text)).child(card_title))
            .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child(card_sub))
            .child(content)
            .child(footer);

        div().absolute().inset_0().bg(rgba(t.backdrop)).flex().items_center().justify_center().child(card).into_any_element()
    }

    fn render_mfa_modal(&mut self, cx: &mut Context<Self>, t: &Theme) -> gpui::AnyElement {
        let prompt = self.mfa_prompt.clone().unwrap_or_default();
        let card = t.card()
            .w(px(400.))
            .p_6()
            .shadow_lg()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().text_size(px(17.)).font_weight(FontWeight::BOLD).text_color(rgba(t.text)).child("二次身份验证"))
            .child(div().text_size(px(13.)).text_color(rgba(t.muted)).child(prompt))
            .child(self.f_mfa.clone())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap_2()
                    .child(pill_btn("mfa-cancel", "取消连接", false, t, cx.listener(|this, _, _, cx| {
                        this.mfa_prompt = None;
                        this.bridge.disconnect();
                        cx.notify();
                    })))
                    .child(pill_btn("mfa-confirm", "确认", true, t, cx.listener(|this, _, window, cx| this.do_submit_mfa(window, cx)))),
            );
        div().absolute().inset_0().bg(rgba(t.backdrop)).flex().items_center().justify_center().child(card).into_any_element()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(target) = self.focus_target.take() {
            let handle = match target {
                FocusTarget::WName => self.w_name.focus_handle(cx),
                FocusTarget::WGateway => self.w_gateway.focus_handle(cx),
                FocusTarget::WUser => self.w_user.focus_handle(cx),
                FocusTarget::FUser => self.f_user.focus_handle(cx),
                FocusTarget::FPassword => self.f_password.focus_handle(cx),
            };
            window.focus(&handle, cx);
        }

        let t = Theme::from_dark(self.dark_mode);
        let rail = self.render_rail(cx, &t);
        let page: gpui::AnyElement = match self.view {
            PageView::Home => self.render_home(cx, &t),
            PageView::Profiles => self.render_profiles(cx, &t),
            PageView::Advanced => self.render_advanced(cx, &t),
            PageView::Logs => self.render_logs(cx, &t),
            PageView::About => self.render_about(cx, &t),
        };
        let page_id: gpui::ElementId = match self.view {
            PageView::Home => ("p-home", self.view_gen).into(),
            PageView::Profiles => ("p-prof", self.view_gen).into(),
            PageView::Advanced => ("p-adv", self.view_gen).into(),
            PageView::Logs => ("p-logs", self.view_gen).into(),
            PageView::About => ("p-about", self.view_gen).into(),
        };

        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .bg(rgba(t.bg))
            .on_action(cx.listener(Self::on_action_submit))
            .child(rail)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.))
                            .flex()
                            .flex_col()
                            .child(page)
                            .with_animation(page_id, Animation::new(Duration::from_millis(160)).with_easing(|x: f32| 1.0 - (1.0 - x).powi(3)), |el, delta| el.opacity(0.3 + 0.7 * delta)),
                    ),
            );

        if self.show_wizard {
            root = root.child(self.render_wizard_modal(cx, &t));
        }
        if self.mfa_prompt.is_some() {
            root = root.child(self.render_mfa_modal(cx, &t));
        }
        if let Some(msg) = self.toast.clone() {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(20.))
                    .left(px(72.))
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px_4()
                            .py(px(9.))
                            .rounded_full()
                            .bg(rgba(t.toast_bg))
                            .border_1()
                            .border_color(rgba(if self.toast_error { t.danger } else { t.border }))
                            .shadow_lg()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgba(if self.toast_error { t.danger } else { t.text }))
                            .child(msg),
                    ),
            );
        }
        root
    }
}

fn rail_item(
    cx: &mut Context<AppView>,
    t: &Theme,
    id: &'static str,
    label: &str,
    icon_data: &[u8],
    active: bool,
    on_click: impl Fn(&mut AppView, &ClickEvent, &mut Window, &mut Context<AppView>) + 'static,
) -> gpui::AnyElement {
    let base = div()
        .id(id)
        .relative()
        .w(px(56.))
        .h(px(50.))
        .rounded_2xl()
        .cursor_pointer()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(3.))
        .bg(if active { rgba(t.btn2_hover) } else { rgba(0x00000000) })
        .hover(|s| s.bg(rgba(t.btn2_bg)))
        .on_click(cx.listener(move |this, ev, window, cx| on_click(this, ev, window, cx)))
        .child(if active {
            div().absolute().left(px(0.)).top(px(14.)).w(px(3.)).h(px(22.)).rounded_full().bg(rgba(t.accent))
        } else {
            div().w(px(0.)).h(px(0.))
        })
        .child(icon(icon_data, 18., if active { t.accent } else { t.muted }))
        .child(div().text_size(px(10.)).font_weight(if active { FontWeight::MEDIUM } else { FontWeight::NORMAL }).text_color(if active { rgba(t.accent_text) } else { rgba(t.muted) }).child(label.to_string()));
    base.into_any_element()
}

fn pill_btn(
    id: &str,
    label: &str,
    primary: bool,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::AnyElement {
    let bg = if primary { t.accent } else { t.btn2_bg };
    let hover_bg = if primary { t.accent_hover } else { t.btn2_hover };
    let fg = if primary { 0xffffffff } else { t.text };
    div()
        .id(gpui::SharedString::from(id.to_string()))
        .h(px(36.))
        .px_4()
        .rounded_xl()
        .bg(rgba(bg))
        .hover(|s| s.bg(rgba(hover_bg)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .font_weight(if primary { FontWeight::MEDIUM } else { FontWeight::NORMAL })
        .text_color(rgba(fg))
        .on_click(move |ev, window, cx| on_click(ev, window, cx))
        .child(label.to_string())
        .into_any_element()
}

fn pill_btn_disabled_aware(
    id: &str,
    label: &str,
    primary: bool,
    disabled: bool,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::AnyElement {
    let bg = if primary { t.accent } else { t.btn2_bg };
    let fg = if primary { 0xffffffff } else { t.text };
    let mut b = div()
        .id(gpui::SharedString::from(id.to_string()))
        .h(px(36.))
        .px_4()
        .rounded_xl()
        .bg(rgba(bg))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgba(fg))
        .flex()
        .items_center()
        .justify_center();
    if disabled {
        b = b.opacity(0.6);
    } else {
        b = b.cursor_pointer().hover(|s| s.bg(rgba(t.accent_hover))).on_click(move |ev, window, cx| on_click(ev, window, cx));
    }
    b.child(label.to_string()).into_any_element()
}

fn info_sub_row(t: &Theme, label: &str, val: &str) -> Div {
    div()
        .p_3()
        .rounded_2xl()
        .bg(rgba(t.card_sub))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.text)).child(label.to_string()))
        .child(div().text_size(px(12.)).text_color(rgba(t.muted)).child(val.to_string()))
}

fn info_kv(t: &Theme, label: &str, val: &str) -> Div {
    div()
        .flex()
        .flex_row()
        .gap_4()
        .child(div().w(px(72.)).flex_shrink_0().text_size(px(12.)).text_color(rgba(t.muted)).child(label.to_string()))
        .child(div().flex_1().text_size(px(12.)).text_color(rgba(t.text)).child(val.to_string()))
}

fn field_block(t: &Theme, label: &str, input: &Entity<TextInput>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.muted)).child(label.to_string()))
        .child(input.clone())
}

fn card_title(t: &Theme, text: &str) -> Div {
    div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(t.text)).child(text.to_string())
}

fn labeled_control(t: &Theme, label: &str, ctrl: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.muted)).child(label.to_string()))
        .child(ctrl)
}

fn segmented(cx: &mut Context<AppView>, t: &Theme, group_id: &'static str, options: &[(&str, &str)], current: &str, apply: fn(&mut AppView, &str)) -> Div {
    let mut row = div().w_full().p_1().gap_1().rounded_xl().bg(rgba(t.btn2_bg)).flex().flex_row();
    for (i, (key, label)) in options.iter().enumerate() {
        let k = key.to_string();
        let active = *key == current;
        row = row.child(
            div()
                .id((group_id, i))
                .flex_1()
                .py(px(6.))
                .rounded_lg()
                .text_size(px(12.))
                .text_center()
                .font_weight(if active { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                .cursor_pointer()
                .bg(if active { rgba(t.card) } else { rgba(0x00000000) })
                .text_color(if active { rgba(t.accent_text) } else { rgba(t.muted) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    apply(this, &k);
                    cx.notify();
                }))
                .child(label.to_string()),
        );
    }
    row
}

fn toggle_row(
    cx: &mut Context<AppView>,
    t: &Theme,
    id: &'static str,
    label: &str,
    desc: &str,
    on: bool,
    toggle: fn(&mut AppView),
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(rgba(t.text)).child(label.to_string()))
                .child(div().text_size(px(11.)).text_color(rgba(t.muted)).child(desc.to_string())),
        )
        .child(
            div()
                .id(id)
                .w(px(44.))
                .h(px(25.))
                .rounded_full()
                .bg(rgba(if on { t.accent } else { t.track }))
                .p(px(3.))
                .cursor_pointer()
                .flex()
                .flex_row()
                .on_click(cx.listener(move |this, _, _, cx| {
                    toggle(this);
                    cx.notify();
                }))
                .child(div().w(px(19.)).h(px(19.)).ml(if on { px(19.) } else { px(0.) }).rounded_full().bg(rgba(0xffffffff))),
        )
}

fn downloads_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let dl = home.join("Downloads");
    Some(if dl.is_dir() { dl } else { home })
}

fn main() {
    application().run(|cx: &mut App| {
        cx.set_window_appearance(None);
        cx.bind_keys([
            KeyBinding::new("backspace", text_input::Backspace, Some("TextInput")),
            KeyBinding::new("delete", text_input::Delete, Some("TextInput")),
            KeyBinding::new("left", text_input::Left, Some("TextInput")),
            KeyBinding::new("right", text_input::Right, Some("TextInput")),
            KeyBinding::new("shift-left", text_input::SelectLeft, Some("TextInput")),
            KeyBinding::new("shift-right", text_input::SelectRight, Some("TextInput")),
            KeyBinding::new("cmd-a", text_input::SelectAll, Some("TextInput")),
            KeyBinding::new("cmd-v", text_input::Paste, Some("TextInput")),
            KeyBinding::new("cmd-c", text_input::Copy, Some("TextInput")),
            KeyBinding::new("cmd-x", text_input::Cut, Some("TextInput")),
            KeyBinding::new("home", text_input::Home, Some("TextInput")),
            KeyBinding::new("end", text_input::End, Some("TextInput")),
            KeyBinding::new("enter", SubmitAction, Some("TextInput")),
            KeyBinding::new("cmd-q", QuitApp, None),
        ]);
        cx.on_action(|_: &QuitApp, cx| {
            let _ = seco_core::sysproxy::restore_backup_if_present();
            cx.quit();
        });
        cx.on_window_closed(|cx, _| {
            let _ = seco_core::sysproxy::restore_backup_if_present();
            cx.quit();
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(980.), px(720.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: None,
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(12.), px(16.))),
                }),
                window_background: WindowBackgroundAppearance::Blurred,
                ..Default::default()
            },
            |window, cx| cx.new(|cx| AppView::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
