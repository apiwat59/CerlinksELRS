#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! CerLinks ELRS Simulator.
//!
//! Page 1 sets a CerlinksELRS TX to start its radio at power-on (the "Auto Start"
//! CRSF parameter) and shows the link. Page 2 is a virtual joystick that sends
//! CRSF RC_CHANNELS frames over USB serial to the TX module in place of a handset.

mod crsf;
mod link;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Key, Pos2, Rect, Sense, Stroke,
    StrokeKind,
};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const KANIT_REGULAR: &[u8] = include_bytes!("../assets/fonts/Kanit-Regular-ui.ttf");
const KANIT_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Kanit-Medium-ui.ttf");
const KANIT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Kanit-SemiBold-ui.ttf");

const W: f32 = 1200.0;
const H: f32 = 760.0;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BAUDS: [u32; 7] = [115200, 400000, 420000, 460800, 921600, 1870000, 5250000];
const RATES: [u32; 5] = [50, 100, 150, 250, 500];

// stick indices (AETR)
const ROLL: usize = 0;
const PITCH: usize = 1;
const THR: usize = 2;
const YAW: usize = 3;

#[derive(Clone, Copy)]
struct Theme {
    bg: Color32,
    side: Color32,
    card: Color32,
    edge: Color32,
    line: Color32,
    text: Color32,
    dim: Color32,
    faint: Color32,
    brand: Color32,
    brand_hi: Color32,
    soft: Color32,
    soft_hi: Color32,
    tile: Color32,
    field: Color32,
    track: Color32,
    good: Color32,
    good_soft: Color32,
    bad: Color32,
    warn: Color32,
    warn_soft: Color32,
    off: Color32,
}

const LIGHT: Theme = Theme {
    bg: Color32::from_rgb(0xF3, 0xF4, 0xF9),
    side: Color32::WHITE,
    card: Color32::WHITE,
    edge: Color32::from_rgb(0xDC, 0xDF, 0xEC),
    line: Color32::from_rgb(0xE1, 0xE4, 0xF0),
    text: Color32::from_rgb(0x1C, 0x1F, 0x32),
    dim: Color32::from_rgb(0x69, 0x6E, 0x84),
    faint: Color32::from_rgb(0x8A, 0x8F, 0xA6),
    brand: Color32::from_rgb(0x39, 0x40, 0x9A),
    brand_hi: Color32::from_rgb(0x4A, 0x52, 0xB8),
    soft: Color32::from_rgb(0xE9, 0xEB, 0xF9),
    soft_hi: Color32::from_rgb(0xDD, 0xE0, 0xF5),
    tile: Color32::from_rgb(0xEE, 0xF0, 0xFB),
    field: Color32::from_rgb(0xF7, 0xF8, 0xFC),
    track: Color32::from_rgb(0xEE, 0xF0, 0xF6),
    good: Color32::from_rgb(0x1E, 0x8E, 0x4E),
    good_soft: Color32::from_rgb(0xE3, 0xF4, 0xEA),
    bad: Color32::from_rgb(0xCD, 0x34, 0x34),
    warn: Color32::from_rgb(0xB0, 0x6A, 0x08),
    warn_soft: Color32::from_rgb(0xFD, 0xF1, 0xE2),
    off: Color32::from_rgb(0xC9, 0xCD, 0xDD),
};

const DARK: Theme = Theme {
    bg: Color32::from_rgb(0x13, 0x15, 0x22),
    side: Color32::from_rgb(0x1A, 0x1D, 0x2E),
    card: Color32::from_rgb(0x1C, 0x1F, 0x32),
    edge: Color32::from_rgb(0x2D, 0x31, 0x4B),
    line: Color32::from_rgb(0x33, 0x37, 0x55),
    text: Color32::from_rgb(0xE8, 0xEA, 0xF6),
    dim: Color32::from_rgb(0x9C, 0xA2, 0xC0),
    faint: Color32::from_rgb(0x7A, 0x80, 0x9E),
    brand: Color32::from_rgb(0x5C, 0x65, 0xD6),
    brand_hi: Color32::from_rgb(0x6F, 0x78, 0xE6),
    soft: Color32::from_rgb(0x2A, 0x2E, 0x50),
    soft_hi: Color32::from_rgb(0x34, 0x39, 0x62),
    tile: Color32::from_rgb(0x25, 0x29, 0x4A),
    field: Color32::from_rgb(0x22, 0x25, 0x3C),
    track: Color32::from_rgb(0x2A, 0x2D, 0x45),
    good: Color32::from_rgb(0x3C, 0xC0, 0x78),
    good_soft: Color32::from_rgb(0x18, 0x3A, 0x2A),
    bad: Color32::from_rgb(0xF0, 0x5A, 0x5A),
    warn: Color32::from_rgb(0xF0, 0xA8, 0x40),
    warn_soft: Color32::from_rgb(0x3C, 0x2E, 0x16),
    off: Color32::from_rgb(0x44, 0x48, 0x66),
};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Sim,
    Joy,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Tx,
    Rx,
}

#[derive(Clone, Copy, PartialEq)]
enum Input {
    Mouse,
    Keyboard,
    Gamepad,
}

#[derive(Clone, Copy, PartialEq)]
enum Drop {
    Port,
    Baud,
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Good,
    Warn,
    Info,
}

struct ParamRead {
    next: u8,
    total: u8,
    chunk: u8,
    buf: Vec<u8>,
    sent: Instant,
    tries: u8,
}

struct Toast {
    msg: String,
    tone: Tone,
    at: Instant,
}

struct App {
    th: Theme,
    dark: bool,
    page: Page,
    logo: Option<egui::TextureHandle>,
    link: link::Link,

    ports: Vec<(String, String)>,
    port: String,
    baud: u32,
    connected: Option<String>,
    connected_at: Option<Instant>,
    device: Option<crsf::DeviceInfo>,
    params: Vec<crsf::Param>,
    reading: Option<ParamRead>,
    /// the board answered ping but not parameter reads (e.g. stock ELRS over USB)
    params_unsupported: bool,
    last_ping: Instant,
    stats: Option<(crsf::LinkStats, Instant)>,
    rx_channels: Option<([u16; 16], Instant)>,

    want_role: Role,
    auto_start: bool,

    input: Input,
    sticks: [f32; 4],
    arm: bool,
    mode: usize,
    ch7: bool,
    ch8: bool,
    gilrs: Option<gilrs::Gilrs>,
    pad_name: Option<String>,

    drop: Option<Drop>,
    toast: Option<Toast>,
}

// ---------------------------------------------------------------- settings

fn settings_path() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    base.join("CerLinks").join("elrs-sim.json")
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        setup_fonts(&cc.egui_ctx);
        let logo = image::load_from_memory(LOGO_PNG).ok().map(|img| {
            let img = img.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            cc.egui_ctx.load_texture(
                "logo",
                egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
                egui::TextureOptions::LINEAR,
            )
        });
        let mut app = App {
            th: LIGHT,
            dark: false,
            page: Page::Sim,
            logo,
            link: link::Link::spawn(cc.egui_ctx.clone()),
            ports: Vec::new(),
            port: String::new(),
            baud: 460800,
            connected: None,
            connected_at: None,
            device: None,
            params: Vec::new(),
            reading: None,
            params_unsupported: false,
            last_ping: Instant::now(),
            stats: None,
            rx_channels: None,
            want_role: Role::Tx,
            auto_start: true,
            input: Input::Mouse,
            sticks: [0.0, 0.0, -1.0, 0.0],
            arm: false,
            mode: 0,
            ch7: false,
            ch8: false,
            gilrs: gilrs::Gilrs::new().ok(),
            pad_name: None,
            drop: None,
            toast: None,
        };
        app.load_settings();
        if std::env::args().any(|a| a == "--page=joy") {
            app.page = Page::Joy;
        }
        app.th = if app.dark { DARK } else { LIGHT };
        app.scan_ports();
        app
    }

    fn load_settings(&mut self) {
        let Ok(s) = std::fs::read_to_string(settings_path()) else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) else { return };
        if let Some(p) = v["port"].as_str() {
            self.port = p.to_string();
        }
        if let Some(b) = v["baud"].as_u64() {
            self.baud = b as u32;
        }
        if let Some(a) = v["auto_start"].as_bool() {
            self.auto_start = a;
        }
        if let Some(d) = v["dark"].as_bool() {
            self.dark = d;
        }
        if let Some(h) = v["hz"].as_u64() {
            self.link.shared.hz.store(h as u32, Ordering::Relaxed);
        }
        self.want_role = if v["role"].as_str() == Some("rx") { Role::Rx } else { Role::Tx };
        self.input = match v["input"].as_str() {
            Some("keyboard") => Input::Keyboard,
            Some("gamepad") => Input::Gamepad,
            _ => Input::Mouse,
        };
    }

    fn save_settings(&self) {
        let v = serde_json::json!({
            "port": self.port,
            "baud": self.baud,
            "auto_start": self.auto_start,
            "dark": self.dark,
            "hz": self.link.shared.hz.load(Ordering::Relaxed),
            "role": if self.want_role == Role::Rx { "rx" } else { "tx" },
            "input": match self.input { Input::Mouse => "mouse", Input::Keyboard => "keyboard", Input::Gamepad => "gamepad" },
        });
        let path = settings_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, serde_json::to_string_pretty(&v).unwrap_or_default());
    }

    fn scan_ports(&mut self) {
        self.ports = serialport::available_ports()
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let desc = match p.port_type {
                    serialport::SerialPortType::UsbPort(u) => u.product.unwrap_or_else(|| "USB".into()),
                    serialport::SerialPortType::BluetoothPort => "Bluetooth".into(),
                    _ => String::new(),
                };
                // Windows appends " (COMx)" to the product name
                let desc = desc.split(" (COM").next().unwrap_or("").to_string();
                (p.port_name, desc)
            })
            .collect();
        if self.port.is_empty() || !self.ports.iter().any(|(n, _)| *n == self.port) {
            if let Some((n, _)) = self.ports.first() {
                self.port = n.clone();
            }
        }
    }

    fn toast(&mut self, msg: impl Into<String>, tone: Tone) {
        self.toast = Some(Toast { msg: msg.into(), tone, at: Instant::now() });
    }

    fn sending(&self) -> bool {
        self.link.shared.sending.load(Ordering::Relaxed)
    }

    fn device_role(&self) -> Option<Role> {
        self.device.as_ref().map(|d| if d.origin == crsf::ADDR_RX { Role::Rx } else { Role::Tx })
    }

    fn param(&self, name: &str) -> Option<&crsf::Param> {
        self.params.iter().find(|p| p.name.trim().eq_ignore_ascii_case(name))
    }

    fn param_text(&self, name: &str) -> Option<String> {
        let p = self.param(name)?;
        let o = p.options.get(p.value as usize)?;
        Some(o.split('(').next().unwrap_or(o).trim().to_string())
    }

    fn channels(&self) -> [u16; 16] {
        let us = |v: f32| (1500.0 + v * 512.0).round().clamp(988.0, 2012.0) as u16;
        let sw = |on: bool| if on { crsf::US_MAX } else { crsf::US_MIN };
        let mut ch = [crsf::US_MID; 16];
        ch[0] = us(self.sticks[ROLL]);
        ch[1] = us(self.sticks[PITCH]);
        ch[2] = us(self.sticks[THR]);
        ch[3] = us(self.sticks[YAW]);
        ch[4] = sw(self.arm);
        ch[5] = [crsf::US_MIN, crsf::US_MID, crsf::US_MAX][self.mode];
        ch[6] = sw(self.ch7);
        ch[7] = sw(self.ch8);
        ch
    }

    fn set_safe(&mut self) {
        self.sticks = [0.0, 0.0, -1.0, 0.0];
        self.arm = false;
    }

    // ------------------------------------------------------------ link

    fn connect(&mut self) {
        if self.port.is_empty() {
            self.toast("ไม่พบพอร์ต USB — เสียบบอร์ดแล้วลองอีกครั้ง", Tone::Warn);
            return;
        }
        self.link.send(link::Cmd::Open(self.port.clone(), self.baud));
        self.save_settings();
    }

    fn disconnect(&mut self) {
        self.link.send(link::Cmd::Close);
    }

    fn start_sending(&mut self, on: bool) {
        if on {
            if self.connected.is_none() {
                self.toast("ยังไม่ได้เชื่อมต่อบอร์ด", Tone::Warn);
                return;
            }
            if self.device_role() == Some(Role::Rx) {
                self.toast("บอร์ดนี้เป็นตัวรับ (RX) — ส่งค่าจอยได้เฉพาะตัวส่ง (TX)", Tone::Warn);
                return;
            }
            self.set_safe();
            *self.link.shared.channels.lock().unwrap() = self.channels();
            self.toast("เริ่มส่งค่าจอยแล้ว · คันเร่งต่ำสุด, ARM ปิด", Tone::Good);
        }
        self.link.shared.sending.store(on, Ordering::Relaxed);
    }

    fn request_param(&mut self) {
        let Some(dev) = self.device.as_ref().map(|d| d.origin) else { return };
        if let Some(r) = self.reading.as_mut() {
            r.sent = Instant::now();
            let f = crsf::param_read(dev, r.next, r.chunk);
            self.link.send(link::Cmd::Send(f));
        }
    }

    fn on_frame(&mut self, f: Vec<u8>) {
        let p = crsf::payload(&f).to_vec();
        match crsf::frame_type(&f) {
            crsf::T_DEVICE_INFO => {
                let Some(info) = crsf::device_info(&p) else { return };
                if !matches!(info.origin, crsf::ADDR_TX | crsf::ADDR_RX) {
                    return;
                }
                let same = self.device.as_ref().is_some_and(|d| d.origin == info.origin && d.name == info.name);
                if same {
                    return;
                }
                self.want_role = if info.origin == crsf::ADDR_RX { Role::Rx } else { Role::Tx };
                self.params.clear();
                self.reading = (info.params > 0).then(|| ParamRead {
                    next: 1,
                    total: info.params,
                    chunk: 0,
                    buf: Vec::new(),
                    sent: Instant::now(),
                    tries: 0,
                });
                self.device = Some(info);
                self.request_param();
            }
            crsf::T_PARAM_ENTRY => {
                if p.len() < 5 {
                    return;
                }
                let (idx, remaining, data) = (p[2], p[3], &p[4..]);
                let mut done = None;
                if let Some(r) = self.reading.as_mut().filter(|r| r.next == idx) {
                    r.buf.extend_from_slice(data);
                    r.tries = 0;
                    if remaining > 0 {
                        r.chunk += 1;
                    } else {
                        done = crsf::parse_param(idx, &r.buf);
                        r.buf.clear();
                        r.chunk = 0;
                        r.next += 1;
                    }
                } else if remaining == 0 {
                    // unsolicited update, e.g. after a write
                    done = crsf::parse_param(idx, data);
                }
                if let Some(param) = done {
                    if param.name.trim().eq_ignore_ascii_case("Auto Start") {
                        self.auto_start = param.value == 1;
                    }
                    match self.params.iter_mut().find(|q| q.id == param.id) {
                        Some(q) => *q = param,
                        None => self.params.push(param),
                    }
                }
                if self.reading.as_ref().is_some_and(|r| r.next > r.total) {
                    self.reading = None;
                } else if self.reading.as_ref().is_some_and(|r| r.next == idx || r.next == idx + 1) {
                    self.request_param();
                }
            }
            crsf::T_LINK_STATS => {
                if let Some(s) = crsf::link_stats(&p) {
                    self.stats = Some((s, Instant::now()));
                }
            }
            crsf::T_RC_CHANNELS => {
                if p.len() >= 22 {
                    let ch = crsf::unpack(&p).map(crsf::crsf_to_us);
                    self.rx_channels = Some((ch, Instant::now()));
                }
            }
            _ => {}
        }
    }

    fn poll_link(&mut self) {
        while let Ok(ev) = self.link.rx.try_recv() {
            match ev {
                link::Ev::Opened(name) => {
                    self.connected = Some(name);
                    self.connected_at = Some(Instant::now());
                    self.device = None;
                    self.params.clear();
                    self.reading = None;
                    self.params_unsupported = false;
                    self.stats = None;
                    self.rx_channels = None;
                    self.last_ping = Instant::now() - Duration::from_secs(5);
                }
                link::Ev::Closed(err) => {
                    let was = self.connected.take();
                    self.connected_at = None;
                    self.device = None;
                    self.reading = None;
                    self.stats = None;
                    if let Some(e) = err {
                        let what = if was.is_some() { "การเชื่อมต่อหลุด" } else { "เปิดพอร์ตไม่ได้" };
                        self.toast(format!("{what}: {e}"), Tone::Warn);
                    }
                }
                link::Ev::Frame(f) => self.on_frame(f),
            }
        }
        if self.connected.is_some() && self.device.is_none() && self.last_ping.elapsed() > Duration::from_millis(800) {
            self.last_ping = Instant::now();
            // a TX takes its own address as the sync byte, an RX the FC one
            self.link.send(link::Cmd::Send(crsf::ping(crsf::ADDR_TX)));
            self.link.send(link::Cmd::Send(crsf::ping(crsf::SYNC)));
        }
        let mut retry = false;
        if let Some(r) = self.reading.as_mut() {
            if r.sent.elapsed() > Duration::from_millis(400) {
                r.tries += 1;
                if r.tries > 4 {
                    if r.next >= 3 && self.params.is_empty() {
                        self.reading = None;
                        self.params_unsupported = true;
                        return;
                    }
                    r.next += 1;
                    r.chunk = 0;
                    r.buf.clear();
                    r.tries = 0;
                }
                retry = true;
            }
        }
        if self.reading.as_ref().is_some_and(|r| r.next > r.total) {
            self.reading = None;
        } else if retry {
            self.request_param();
        }
    }

    fn save_to_board(&mut self) {
        self.save_settings();
        let on = if self.auto_start { "เปิด" } else { "ปิด" };
        match self.device_role() {
            None => self.toast("ยังไม่ได้เชื่อมต่อบอร์ด — เก็บค่าไว้ในโปรแกรมแล้ว", Tone::Warn),
            Some(Role::Rx) => self.toast("ตัวรับ (RX) ฟังสัญญาณตั้งแต่บูตอยู่แล้ว ไม่ต้องตั้ง Auto Start", Tone::Info),
            Some(Role::Tx) => match self.param("Auto Start").map(|p| p.id) {
                Some(id) => {
                    self.link.send(link::Cmd::Send(crsf::param_write(crsf::ADDR_TX, id, self.auto_start as u8)));
                    if let Some(p) = self.params.iter_mut().find(|p| p.id == id) {
                        p.value = self.auto_start as u8;
                    }
                    self.toast(format!("บันทึกลงบอร์ดแล้ว · Auto Start: {on} · มีผลตอนจ่ายไฟครั้งหน้า"), Tone::Good);
                }
                None if self.params_unsupported => self.toast("บอร์ดไม่ตอบการอ่านค่าผ่าน USB — น่าจะยังเป็นเฟิร์มแวร์ ELRS เดิม ให้แฟลช CerlinksELRS v0.10.0 ก่อน", Tone::Warn),
                None if self.reading.is_some() => self.toast("กำลังอ่านค่าจากบอร์ด รอสักครู่แล้วกดอีกครั้ง", Tone::Info),
                None => self.toast("เฟิร์มแวร์บนบอร์ดยังไม่มี Auto Start — แฟลช CerlinksELRS v0.10.0 ขึ้นไปก่อน", Tone::Warn),
            },
        }
    }

    // ------------------------------------------------------------ input

    fn update_input(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let mut pad: Option<[f32; 4]> = None;
        if let Some(g) = self.gilrs.as_mut() {
            while g.next_event().is_some() {}
            self.pad_name = None;
            if let Some((_, gp)) = g.gamepads().find(|(_, gp)| gp.is_connected()) {
                self.pad_name = Some(gp.name().to_string());
                use gilrs::Axis;
                pad = Some([
                    gp.value(Axis::RightStickX),
                    gp.value(Axis::RightStickY),
                    gp.value(Axis::LeftStickY),
                    gp.value(Axis::LeftStickX),
                ]);
            }
        }
        match self.input {
            Input::Gamepad => {
                if let Some(v) = pad {
                    self.sticks = v.map(|x| x.clamp(-1.0, 1.0));
                }
            }
            Input::Keyboard => {
                let (w, s, a, d, up, down, left, right) = ctx.input(|i| {
                    (
                        i.key_down(Key::W),
                        i.key_down(Key::S),
                        i.key_down(Key::A),
                        i.key_down(Key::D),
                        i.key_down(Key::ArrowUp),
                        i.key_down(Key::ArrowDown),
                        i.key_down(Key::ArrowLeft),
                        i.key_down(Key::ArrowRight),
                    )
                });
                let axis = |v: &mut f32, neg: bool, pos: bool, rate: f32, spring: bool| {
                    if pos {
                        *v += rate * dt;
                    }
                    if neg {
                        *v -= rate * dt;
                    }
                    if spring && !pos && !neg {
                        *v *= (1.0 - 10.0 * dt).max(0.0);
                        if v.abs() < 0.01 {
                            *v = 0.0;
                        }
                    }
                    *v = v.clamp(-1.0, 1.0);
                };
                axis(&mut self.sticks[THR], s, w, 1.2, false);
                axis(&mut self.sticks[YAW], a, d, 3.0, true);
                axis(&mut self.sticks[PITCH], down, up, 3.0, true);
                axis(&mut self.sticks[ROLL], left, right, 3.0, true);
            }
            Input::Mouse => {}
        }
        *self.link.shared.channels.lock().unwrap() = self.channels();
    }
}

// ---------------------------------------------------------------- drawing helpers

fn fr(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
fn fmed(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
fn fsemi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
fn fmono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

fn rr(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

fn box_(p: &egui::Painter, r: Rect, radius: f32, fill: Color32, stroke: Option<(f32, Color32)>) {
    p.rect(
        r,
        CornerRadius::same(radius.round() as u8),
        fill,
        stroke.map(|(w, c)| Stroke::new(w, c)).unwrap_or(Stroke::NONE),
        StrokeKind::Inside,
    );
}

fn shadow(p: &egui::Painter, r: Rect, radius: f32, color: Color32, off_y: f32, blur: f32) {
    let s = egui::epaint::Shadow { offset: [0, off_y as i8], blur: blur as u8, spread: 0, color };
    p.add(s.as_shape(r, CornerRadius::same(radius.round() as u8)));
}

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0).round() as u8)
}

/// egui has no OpenType shaping, so a Thai tone mark after an upper vowel
/// (ตั้ ที่ อื่) or before sara am (น้ำ) would collide. The embedded Kanit is
/// patched with pre-stacked marks at U+F7A0.. (same fonts and mapping as
/// CerLinks VTX Switch) — swap them in here.
fn thai(s: &str) -> std::borrow::Cow<'_, str> {
    const UPPER: [char; 7] = ['\u{0E31}', '\u{0E34}', '\u{0E35}', '\u{0E36}', '\u{0E37}', '\u{0E47}', '\u{0E4D}'];
    let is_tone = |c: char| ('\u{0E48}'..='\u{0E4C}').contains(&c);
    let is_consonant = |c: char| ('\u{0E01}'..='\u{0E2E}').contains(&c);
    let is_tall = |c: char| matches!(c, '\u{0E1B}' | '\u{0E1D}' | '\u{0E1F}' | '\u{0E2C}');
    if !s.chars().any(|c| is_tone(c) || UPPER.contains(&c)) {
        return std::borrow::Cow::Borrowed(s);
    }
    let pua = |base: u32, k: u32| char::from_u32(base + k);
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 8);
    let mut tall = false;
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if is_consonant(c) {
            tall = is_tall(c);
            out.push(c);
        } else if let Some(j) = UPPER.iter().position(|&u| u == c) {
            out.push(if tall { pua(0xF7C0, j as u32).unwrap_or(c) } else { c });
        } else if is_tone(c) {
            let k = c as u32 - 0x0E48;
            let prev = if i > 0 { cs[i - 1] } else { '\0' };
            if cs.get(i + 1) == Some(&'\u{0E33}') && k < 4 {
                out.extend(pua(0xF7B0, k));
                out.push('\u{0E32}');
                i += 2;
                continue;
            }
            let mapped = match (prev, tall) {
                ('\u{0E31}' | '\u{0E4D}', false) => pua(0xF7A0, k),
                ('\u{0E34}'..='\u{0E37}', false) => pua(0xF7A8, k),
                ('\u{0E31}' | '\u{0E4D}', true) => pua(0xF7D0, k),
                ('\u{0E34}'..='\u{0E37}', true) => pua(0xF7D8, k),
                (_, true) => pua(0xF7C8, k),
                _ => None,
            };
            out.push(mapped.unwrap_or(c));
        } else {
            out.push(c);
        }
        i += 1;
    }
    std::borrow::Cow::Owned(out)
}

fn text(p: &egui::Painter, pos: Pos2, anchor: Align2, s: impl ToString, font: FontId, color: Color32) -> Rect {
    p.text(pos, anchor, thai(&s.to_string()), font, color)
}

fn text_wrap(p: &egui::Painter, pos: Pos2, s: &str, font: FontId, color: Color32, width: f32) -> f32 {
    let job = egui::text::LayoutJob::simple(thai(s).into_owned(), font, color, width);
    let galley = p.layout_job(job);
    let h = galley.size().y;
    p.galley(pos, galley, color);
    h
}

fn polyline(p: &egui::Painter, pts: &[Pos2], width: f32, color: Color32) {
    for w in pts.windows(2) {
        p.line_segment([w[0], w[1]], Stroke::new(width, color));
    }
    for pt in pts {
        p.circle_filled(*pt, width / 2.0, color);
    }
}

fn caret(p: &egui::Painter, c: Pos2, color: Color32) {
    polyline(p, &[c + vec2(-5.0, -2.5), c + vec2(0.0, 2.5), c + vec2(5.0, -2.5)], 1.8, color);
}

fn hit(ui: &egui::Ui, r: Rect, id: &str) -> egui::Response {
    ui.interact(r, ui.id().with(id), Sense::click()).on_hover_cursor(CursorIcon::PointingHand)
}

// ---------------------------------------------------------------- widgets

impl App {
    fn card(&self, p: &egui::Painter, r: Rect, title: &str) {
        box_(p, r, 16.0, self.th.card, Some((1.0, self.th.edge)));
        text(p, r.min + vec2(20.0, 14.0), Align2::LEFT_TOP, title, fsemi(15.0), self.th.text);
    }

    fn button(&self, ui: &egui::Ui, p: &egui::Painter, r: Rect, id: &str, label: &str, primary: bool) -> bool {
        let resp = hit(ui, r, id);
        let th = self.th;
        if primary {
            shadow(p, r, 14.0, alpha(th.brand, 0.25), 6.0, 14.0);
            box_(p, r, 14.0, if resp.hovered() { th.brand_hi } else { th.brand }, None);
            text(p, r.center(), Align2::CENTER_CENTER, label, fsemi(16.0), Color32::WHITE);
        } else {
            box_(p, r, if r.height() > 44.0 { 14.0 } else { 10.0 }, if resp.hovered() { th.soft_hi } else { th.soft }, None);
            let f = if r.height() > 44.0 { fmed(16.0) } else { fmed(14.0) };
            text(p, r.center(), Align2::CENTER_CENTER, label, f, th.brand);
        }
        resp.clicked()
    }

    fn toggle(&self, ui: &egui::Ui, p: &egui::Painter, at: Pos2, id: &str, on: bool, on_color: Color32) -> bool {
        let r = Rect::from_min_size(at, vec2(48.0, 26.0));
        let resp = hit(ui, r, id);
        box_(p, r, 13.0, if on { on_color } else { self.th.off }, None);
        let x = if on { r.right() - 13.0 } else { r.left() + 13.0 };
        p.circle_filled(pos2(x, r.center().y), 10.0, Color32::WHITE);
        resp.clicked()
    }

    fn checkbox(&self, ui: &egui::Ui, p: &egui::Painter, at: Pos2, id: &str, on: bool, title: &str, sub: &str) -> bool {
        let r = Rect::from_min_size(at, vec2(500.0, 44.0));
        let resp = hit(ui, r, id);
        let b = Rect::from_min_size(at + vec2(0.0, 2.0), vec2(22.0, 22.0));
        if on {
            box_(p, b, 6.0, self.th.brand, None);
            polyline(p, &[b.min + vec2(5.5, 11.0), b.min + vec2(9.5, 15.0), b.min + vec2(16.5, 7.0)], 2.2, Color32::WHITE);
        } else {
            box_(p, b, 6.0, self.th.card, Some((1.5, if resp.hovered() { self.th.brand } else { self.th.faint })));
        }
        text(p, at + vec2(34.0, 0.0), Align2::LEFT_TOP, title, fmed(14.0), self.th.text);
        text(p, at + vec2(34.0, 22.0), Align2::LEFT_TOP, sub, fr(12.0), self.th.dim);
        resp.clicked()
    }

    fn select_field(&self, ui: &egui::Ui, p: &egui::Painter, r: Rect, id: &str, label: &str) -> bool {
        let resp = hit(ui, r, id);
        box_(p, r, 10.0, self.th.field, Some((1.0, if resp.hovered() { self.th.brand } else { self.th.edge })));
        let clip = p.with_clip_rect(r.shrink2(vec2(10.0, 0.0)));
        text(&clip, pos2(r.left() + 14.0, r.center().y), Align2::LEFT_CENTER, label, fr(14.0), self.th.text);
        caret(p, pos2(r.right() - 18.0, r.center().y), self.th.dim);
        resp.clicked()
    }

    /// Drop-down list under `anchor`; returns the picked index.
    fn popup(&mut self, ctx: &egui::Context, anchor: Rect, items: &[String], selected: Option<usize>) -> Option<usize> {
        let th = self.th;
        let rows = items.len().max(1) as f32;
        let r = Rect::from_min_size(anchor.left_bottom() + vec2(0.0, 4.0), vec2(anchor.width().max(220.0), rows * 34.0 + 8.0));
        let mut picked = None;
        egui::Area::new(egui::Id::new("popup")).order(egui::Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(r.size(), Sense::hover());
            let p = ui.painter();
            shadow(p, rect, 10.0, Color32::from_black_alpha(40), 6.0, 16.0);
            box_(p, rect, 10.0, th.card, Some((1.0, th.edge)));
            if items.is_empty() {
                text(p, rect.min + vec2(14.0, 12.0), Align2::LEFT_TOP, "ไม่พบพอร์ต USB", fr(13.0), th.dim);
            }
            for (i, it) in items.iter().enumerate() {
                let ir = Rect::from_min_size(rect.min + vec2(4.0, 4.0 + i as f32 * 34.0), vec2(rect.width() - 8.0, 34.0));
                let resp = ui.interact(ir, ui.id().with(("item", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                let sel = selected == Some(i);
                if resp.hovered() || sel {
                    box_(p, ir, 8.0, th.soft, None);
                }
                let f = if sel { fmed(13.0) } else { fr(13.0) };
                text(p, pos2(ir.left() + 10.0, ir.center().y), Align2::LEFT_CENTER, it, f, if sel { th.brand } else { th.text });
                if resp.clicked() {
                    picked = Some(i);
                }
            }
        });
        if picked.is_some() {
            self.drop = None;
        } else if ctx.input(|i| i.pointer.any_click()) {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                if !r.contains(pos) && !anchor.contains(pos) {
                    self.drop = None;
                }
            }
        }
        picked
    }

    fn pill(&self, p: &egui::Painter, r: Rect, tone: Tone, label: &str) {
        let (bg, fg) = match tone {
            Tone::Good => (self.th.good_soft, self.th.good),
            Tone::Warn => (self.th.warn_soft, self.th.warn),
            Tone::Info => (self.th.soft, self.th.brand),
        };
        box_(p, r, 10.0, bg, None);
        p.circle_filled(pos2(r.left() + 22.0, r.center().y), 6.0, fg);
        text(p, pos2(r.left() + 38.0, r.center().y), Align2::LEFT_CENTER, label, fsemi(15.0), fg);
    }

    // ------------------------------------------------------------ chrome

    fn chrome(&mut self, ui: &egui::Ui, p: &egui::Painter, title: &str, sub: &str) {
        let th = self.th;
        let full = rr(0.0, 0.0, W, H);
        box_(p, full, 24.0, th.bg, None);
        p.rect(
            rr(0.0, 0.0, 232.0, H),
            CornerRadius { nw: 24, sw: 24, ne: 0, se: 0 },
            th.side,
            Stroke::new(1.0_f32, th.edge),
            StrokeKind::Inside,
        );
        p.rect(full, CornerRadius::same(24), Color32::TRANSPARENT, Stroke::new(1.0_f32, th.edge), StrokeKind::Inside);

        // drag the window by its header
        for (i, r) in [rr(0.0, 0.0, 232.0, 96.0), rr(232.0, 0.0, 720.0, 96.0)].into_iter().enumerate() {
            let resp = ui.interact(r, ui.id().with(("drag", i)), Sense::click_and_drag());
            if resp.drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
        }

        match (&self.logo, self.dark) {
            (Some(tex), false) => {
                p.image(tex.id(), rr(24.0, 30.0, 130.0, 26.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            _ => {
                text(p, pos2(24.0, 26.0), Align2::LEFT_TOP, "CerLinks", fsemi(26.0), th.text);
            }
        }
        text(p, pos2(26.0, 60.0), Align2::LEFT_TOP, "ELRS Simulator", fr(13.0), th.dim);

        let menu = [(Page::Sim, "จำลอง Handset / Remote"), (Page::Joy, "จอยจำลอง (USB Serial)")];
        for (i, (page, label)) in menu.into_iter().enumerate() {
            let r = rr(16.0, 108.0 + i as f32 * 48.0, 200.0, 40.0);
            let resp = hit(ui, r, label);
            let active = self.page == page;
            if active {
                shadow(p, r, 10.0, alpha(th.brand, 0.25), 6.0, 14.0);
                box_(p, r, 10.0, th.brand, None);
            } else if resp.hovered() {
                box_(p, r, 10.0, th.soft, None);
            }
            let fg = if active { Color32::WHITE } else { th.text };
            let ic = if active { Color32::WHITE } else { th.dim };
            let o = r.min + vec2(17.0, 11.0);
            if page == Page::Sim {
                let s = Stroke::new(1.8_f32, ic);
                p.rect_stroke(Rect::from_min_max(o + vec2(0.0, 7.0), o + vec2(16.0, 17.0)), CornerRadius::same(2), s, StrokeKind::Middle);
                p.line_segment([o + vec2(4.0, 7.0), o + vec2(12.0, 0.0)], s);
                p.line_segment([o + vec2(4.0, 12.0), o + vec2(7.0, 12.0)], s);
                p.line_segment([o + vec2(10.0, 12.0), o + vec2(12.0, 12.0)], s);
            } else {
                let s = Stroke::new(1.8_f32, ic);
                p.rect_stroke(Rect::from_min_max(o + vec2(0.0, 12.0), o + vec2(16.0, 17.0)), CornerRadius::same(2), s, StrokeKind::Middle);
                p.line_segment([o + vec2(8.0, 12.0), o + vec2(8.0, 5.5)], s);
                p.circle_stroke(o + vec2(8.0, 3.0), 2.6, s);
            }
            text(p, pos2(r.left() + 42.0, r.center().y), Align2::LEFT_CENTER, label, fr(14.0), fg);
            if resp.clicked() {
                self.page = page;
                self.drop = None;
            }
        }

        box_(p, rr(16.0, 672.0, 200.0, 64.0), 12.0, th.bg, None);
        text(p, pos2(30.0, 682.0), Align2::LEFT_TOP, "CerlinksELRS Simulator", fr(12.0), th.dim);
        text(p, pos2(30.0, 702.0), Align2::LEFT_TOP, format!("v{VERSION} · ต้องใช้ firmware v0.10.0+"), fsemi(12.0), th.brand);

        text(p, pos2(256.0, 24.0), Align2::LEFT_TOP, title, fsemi(28.0), th.text);
        text(p, pos2(256.0, 66.0), Align2::LEFT_TOP, sub, fr(14.0), th.dim);

        // theme switch
        let sw = rr(960.0, 24.0, 128.0, 36.0);
        box_(p, sw, 10.0, th.soft, None);
        for (i, (label, dark)) in [("สว่าง", false), ("มืด", true)].into_iter().enumerate() {
            let r = rr(964.0 + i as f32 * 60.0, 28.0, 60.0, 28.0);
            let resp = hit(ui, r, label);
            let on = self.dark == dark;
            if on {
                box_(p, r, 8.0, th.card, None);
            }
            let f = if on { fmed(13.0) } else { fr(13.0) };
            text(p, r.center(), Align2::CENTER_CENTER, label, f, if on { th.brand } else { th.dim });
            if resp.clicked() && !on {
                self.dark = dark;
                self.th = if dark { DARK } else { LIGHT };
                self.save_settings();
            }
        }
        let min = rr(1100.0, 24.0, 36.0, 36.0);
        let resp = hit(ui, min, "min");
        box_(p, min, 10.0, if resp.hovered() { th.soft_hi } else { th.soft }, None);
        box_(p, rr(1111.0, 41.0, 14.0, 2.5), 1.0, th.brand, None);
        if resp.clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        let close = rr(1144.0, 24.0, 36.0, 36.0);
        let resp = hit(ui, close, "close");
        box_(p, close, 10.0, if resp.hovered() { th.soft_hi } else { th.soft }, None);
        let c = close.center();
        let s = Stroke::new(2.5_f32, th.bad);
        p.line_segment([c + vec2(-6.0, -6.0), c + vec2(6.0, 6.0)], s);
        p.line_segment([c + vec2(6.0, -6.0), c + vec2(-6.0, 6.0)], s);
        if resp.clicked() {
            self.link.shared.sending.store(false, Ordering::Relaxed);
            self.save_settings();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // ------------------------------------------------------------ page 1

    fn page_sim(&mut self, ui: &egui::Ui, p: &egui::Painter) {
        let th = self.th;

        // connection
        let c = rr(256.0, 108.0, 560.0, 140.0);
        self.card(p, c, "การเชื่อมต่อ USB");
        text(p, pos2(276.0, 152.0), Align2::LEFT_TOP, "พอร์ต", fr(12.0), th.dim);
        text(p, pos2(542.0, 152.0), Align2::LEFT_TOP, "Baud", fr(12.0), th.dim);
        let port_r = rr(276.0, 170.0, 250.0, 40.0);
        let port_label = match self.ports.iter().find(|(n, _)| *n == self.port) {
            Some((n, d)) if !d.is_empty() => format!("{n} · {d}"),
            Some((n, _)) => n.clone(),
            None if self.port.is_empty() => "ไม่พบพอร์ต".into(),
            None => self.port.clone(),
        };
        let locked = self.connected.is_some();
        if self.select_field(ui, p, port_r, "port", &port_label) && !locked {
            self.scan_ports();
            self.drop = if self.drop == Some(Drop::Port) { None } else { Some(Drop::Port) };
        }
        let baud_r = rr(542.0, 170.0, 124.0, 40.0);
        if self.select_field(ui, p, baud_r, "baud", &self.baud.to_string()) && !locked {
            self.drop = if self.drop == Some(Drop::Baud) { None } else { Some(Drop::Baud) };
        }
        let btn = rr(680.0, 170.0, 116.0, 40.0);
        let label = if locked { "ตัดการเชื่อมต่อ" } else { "เชื่อมต่อ" };
        if self.button(ui, p, btn, "connect", label, false) {
            if locked {
                self.disconnect();
            } else {
                self.connect();
            }
        }
        let (dot, status) = match (&self.connected, &self.device) {
            (None, _) => (th.faint, "ยังไม่ได้เชื่อมต่อ · เลือกพอร์ตของบอร์ดแล้วกดเชื่อมต่อ".to_string()),
            (Some(port), None) => (th.warn, format!("เปิด {port} แล้ว · รอบอร์ดตอบ (CRSF ping)…")),
            (Some(port), Some(d)) => {
                let role = if d.origin == crsf::ADDR_RX { "RX" } else { "TX" };
                let extra = if self.params_unsupported {
                    " · อ่านค่าผ่าน USB ไม่ได้".to_string()
                } else if self.reading.is_some() {
                    format!(" · อ่านค่า {}/{}", self.params.len(), d.params)
                } else {
                    String::new()
                };
                (th.good, format!("พบบอร์ด {} บน {port} · เฟิร์มแวร์ที่ลงอยู่: {role}{extra}", d.name))
            }
        };
        p.circle_filled(pos2(280.0, 229.0), 4.0, dot);
        text(p, pos2(290.0, 229.0), Align2::LEFT_CENTER, status, fr(12.0), if dot == th.good { th.good } else { th.dim });

        // role
        let c = rr(256.0, 264.0, 560.0, 196.0);
        self.card(p, c, "บทบาทที่ต้องการจำลอง");
        let detected = self.device_role();
        let tiles = [
            (Role::Tx, "Handset (TX)", "ทำตัวเป็นรีโมตตัวส่ง ส่งค่าสติ๊ก 16 ช่องออกอากาศไปหาตัวรับที่ bind ไว้"),
            (Role::Rx, "Remote (RX)", "ทำตัวเป็นตัวรับ รับสัญญาณแล้วส่งออก CRSF / PWM ให้ FC"),
        ];
        for (i, (role, name, desc)) in tiles.into_iter().enumerate() {
            let r = rr(276.0 + i as f32 * 268.0, 314.0, 252.0, 128.0);
            let resp = hit(ui, r, name);
            let sel = self.want_role == role;
            box_(p, r, 12.0, if sel { th.tile } else { th.card }, Some(if sel { (2.0, th.brand) } else { (1.0, if resp.hovered() { th.brand } else { th.edge }) }));
            let rc = r.min + vec2(25.0, 26.0);
            p.circle_filled(rc, 9.0, th.card);
            p.circle_stroke(rc, 9.0, Stroke::new(2.0_f32, if sel { th.brand } else { th.faint }));
            if sel {
                p.circle_filled(rc, 4.0, th.brand);
            }
            text(p, r.min + vec2(44.0, 12.0), Align2::LEFT_TOP, name, fsemi(17.0), if sel { th.brand } else { th.text });
            text_wrap(p, r.min + vec2(16.0, 46.0), desc, fr(12.0), th.dim, 222.0);
            let note_at = r.min + vec2(16.0, 96.0);
            match detected {
                Some(d) if d == role => {
                    let chip = Rect::from_min_size(note_at, vec2(112.0, 22.0));
                    box_(p, chip, 11.0, th.brand, None);
                    text(p, chip.center(), Align2::CENTER_CENTER, "ใช้งานอยู่ตอนนี้", fmed(11.0), Color32::WHITE);
                }
                Some(_) if sel => {
                    let other = if role == Role::Rx { "RX" } else { "TX" };
                    text(p, note_at + vec2(0.0, 3.0), Align2::LEFT_TOP, format!("ต้องแฟลชเฟิร์มแวร์ {other} จากคู่เดียวกันก่อน"), fmed(11.0), th.warn);
                }
                _ => {
                    let other = if role == Role::Rx { "RX" } else { "TX" };
                    text(p, note_at + vec2(0.0, 3.0), Align2::LEFT_TOP, format!("สลับได้โดยแฟลชเฟิร์มแวร์ {other} จากคู่เดียวกัน"), fr(11.0), th.faint);
                }
            }
            if resp.clicked() {
                self.want_role = role;
                self.save_settings();
            }
        }

        // power-on behaviour
        let c = rr(256.0, 476.0, 560.0, 172.0);
        self.card(p, c, "ตอนเปิดเครื่อง");
        let is_rx = self.want_role == Role::Rx;
        if is_rx {
            text_wrap(
                p,
                pos2(276.0, 520.0),
                "ตัวรับ (RX) เริ่มฟังสัญญาณเองทันทีที่จ่ายไฟอยู่แล้ว ไม่ต้องตั้งค่าเพิ่ม เมื่อตัวส่งเปิดอยู่จะเชื่อมกันเอง",
                fr(13.0),
                th.dim,
                520.0,
            );
        } else {
            if self.checkbox(
                ui,
                p,
                pos2(276.0, 526.0),
                "autostart",
                self.auto_start,
                "เปิดวิทยุอัตโนมัติทันทีที่จ่ายไฟ (Auto Start)",
                "ไม่ต้องรอ handset ส่ง CRSF เข้ามา — บอร์ดเริ่ม FHSS และส่งสัญญาณเองหลังบูต ค่านี้เก็บในบอร์ด",
            ) {
                self.auto_start = !self.auto_start;
            }
            // fixed behaviour of the firmware, shown for clarity
            let at = pos2(276.0, 584.0);
            let b = Rect::from_min_size(at + vec2(0.0, 2.0), vec2(22.0, 22.0));
            box_(p, b, 6.0, alpha(th.brand, 0.55), None);
            polyline(p, &[b.min + vec2(5.5, 11.0), b.min + vec2(9.5, 15.0), b.min + vec2(16.5, 7.0)], 2.2, Color32::WHITE);
            text(p, at + vec2(34.0, 0.0), Align2::LEFT_TOP, "ส่งค่าปลอดภัยจนกว่าจะมีจอยสั่งเข้ามา (เปิดเสมอ)", fmed(14.0), th.text);
            text(p, at + vec2(34.0, 22.0), Align2::LEFT_TOP, "คันเร่งต่ำสุด · ช่องอื่น 1500 µs · ARM ปิด · กลับเป็นค่านี้เมื่อ handset หลุด", fr(12.0), th.dim);
        }

        if self.button(ui, p, rr(256.0, 668.0, 272.0, 52.0), "save", "บันทึกลงบอร์ด", true) {
            self.save_to_board();
        }
        let sending = self.sending();
        let label = if sending { "หยุดส่งสัญญาณ" } else { "เปิดวิทยุตอนนี้ (ไม่รีบูต)" };
        if self.button(ui, p, rr(544.0, 668.0, 272.0, 52.0), "startnow", label, false) {
            self.start_sending(!sending);
        }

        // status
        let c = rr(832.0, 108.0, 344.0, 296.0);
        self.card(p, c, "สถานะวิทยุ");
        let stats_fresh = self.stats.as_ref().filter(|(_, t)| t.elapsed() < Duration::from_secs(2)).map(|(s, _)| *s);
        let rx_fresh = self.rx_channels.as_ref().is_some_and(|(_, t)| t.elapsed() < Duration::from_secs(1));
        let (tone, label) = match (self.connected.is_some(), self.device_role()) {
            (false, _) => (Tone::Info, "ยังไม่ได้เชื่อมต่อบอร์ด".to_string()),
            (true, None) => (Tone::Warn, "รอบอร์ดตอบ…".to_string()),
            (true, Some(Role::Tx)) if sending => (Tone::Good, "กำลังส่งสัญญาณ · Handset (TX)".to_string()),
            (true, Some(Role::Tx)) => (Tone::Info, "พร้อม · Handset (TX) · ยังไม่ส่งค่า".to_string()),
            (true, Some(Role::Rx)) if rx_fresh => (Tone::Good, "รับสัญญาณอยู่ · Remote (RX)".to_string()),
            (true, Some(Role::Rx)) => (Tone::Warn, "Remote (RX) · ยังไม่มีสัญญาณ".to_string()),
        };
        self.pill(p, rr(852.0, 156.0, 304.0, 44.0), tone, &label);
        let uptime = self
            .connected_at
            .map(|t| {
                let s = t.elapsed().as_secs();
                format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
            })
            .unwrap_or_else(|| "—".into());
        let rows = [
            ("Packet rate", self.param_text("Packet Rate").unwrap_or_else(|| "—".into())),
            (
                "กำลังส่ง",
                self.param_text("Max Power")
                    .or_else(|| stats_fresh.map(|s| crsf::power_mw(s.power_idx).to_string()))
                    .unwrap_or_else(|| "—".into()),
            ),
            ("ลิงก์กับ RX", stats_fresh.map(|s| format!("LQ {}%", s.lq)).unwrap_or_else(|| "ยังไม่เชื่อม".into())),
            ("RSSI", stats_fresh.map(|s| format!("{} dBm", s.rssi1.max(s.rssi2))).unwrap_or_else(|| "—".into())),
            ("เฟรมที่ส่ง", self.link.shared.sent.load(Ordering::Relaxed).to_string()),
            ("เชื่อมต่อมาแล้ว", uptime),
        ];
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = 222.0 + i as f32 * 29.0;
            text(p, pos2(852.0, y), Align2::LEFT_CENTER, k, fr(13.0), th.dim);
            text(p, pos2(1156.0, y), Align2::RIGHT_CENTER, v, fmed(13.0), th.text);
        }

        // boot sequence
        let c = rr(832.0, 420.0, 344.0, 300.0);
        self.card(p, c, "ลำดับเมื่อจ่ายไฟ");
        let rate = self.param_text("Packet Rate").unwrap_or_else(|| "ตามที่ตั้งไว้".into());
        let steps: [(&str, String, bool); 4] = if is_rx {
            [
                ("บูตเฟิร์มแวร์", "อ่าน config และคีย์คู่จากบอร์ด".into(), true),
                ("ตรวจบทบาท", "Remote (RX)".into(), true),
                ("ฟังสัญญาณ", "สแกนหา sync ของตัวส่ง".into(), true),
                ("ส่ง CRSF ให้ FC", "ค่าช่องที่รับได้ออกทาง UART".into(), true),
            ]
        } else {
            [
                ("บูตเฟิร์มแวร์", "อ่าน config และคีย์คู่จากบอร์ด".into(), true),
                ("ตรวจบทบาท", format!("Handset (TX) · {rate}"), true),
                (
                    if self.auto_start { "Auto Start เปิดอยู่" } else { "Auto Start ปิดอยู่" },
                    if self.auto_start { "ข้ามการรอ CRSF จาก handset จริง".into() } else { "รอ handset ต่อ CRSF ก่อนเริ่มส่ง".into() },
                    self.auto_start,
                ),
                (
                    if self.auto_start { "เริ่มส่งสัญญาณ" } else { "รอ handset" },
                    if self.auto_start { "FHSS ทำงาน · รอจอยจำลองสั่งผ่าน USB".into() } else { "ยังไม่ออกอากาศจนกว่าจะมี handset".into() },
                    self.auto_start,
                ),
            ]
        };
        box_(p, rr(865.0, 486.0, 2.0, 186.0), 1.0, th.edge, None);
        for (i, (title, sub, on)) in steps.iter().enumerate() {
            let y = 472.0 + i as f32 * 60.0;
            let last = i == 3;
            let col = if !on { th.faint } else if last { th.good } else { th.brand };
            p.circle_filled(pos2(866.0, y + 12.0), 12.0, col);
            text(p, pos2(866.0, y + 12.0), Align2::CENTER_CENTER, i + 1, fsemi(12.0), Color32::WHITE);
            text(p, pos2(892.0, y), Align2::LEFT_TOP, title, fmed(14.0), if last && *on { th.good } else { th.text });
            text(p, pos2(892.0, y + 21.0), Align2::LEFT_TOP, sub, fr(12.0), th.dim);
        }

        // popups last so they draw on top
        match self.drop {
            Some(Drop::Port) => {
                let items: Vec<String> =
                    self.ports.iter().map(|(n, d)| if d.is_empty() { n.clone() } else { format!("{n} · {d}") }).collect();
                let sel = self.ports.iter().position(|(n, _)| *n == self.port);
                if let Some(i) = self.popup(ui.ctx(), port_r, &items, sel) {
                    self.port = self.ports[i].0.clone();
                }
            }
            Some(Drop::Baud) => {
                let items: Vec<String> = BAUDS.iter().map(|b| b.to_string()).collect();
                let sel = BAUDS.iter().position(|b| *b == self.baud);
                if let Some(i) = self.popup(ui.ctx(), baud_r, &items, sel) {
                    self.baud = BAUDS[i];
                }
            }
            None => {}
        }
    }

    // ------------------------------------------------------------ page 2

    fn gimbal(&mut self, ui: &egui::Ui, p: &egui::Painter, r: Rect, left: bool) {
        let th = self.th;
        let (xi, yi) = if left { (YAW, THR) } else { (ROLL, PITCH) };
        let resp = ui.interact(r, ui.id().with(("gimbal", left)), Sense::click_and_drag());
        let c = r.center();
        if resp.is_pointer_button_down_on() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let d = (pos - c) / 100.0;
                self.sticks[xi] = d.x.clamp(-1.0, 1.0);
                self.sticks[yi] = (-d.y).clamp(-1.0, 1.0);
            }
        } else if self.input == Input::Mouse {
            // springs: yaw, pitch and roll return to centre; throttle stays
            let dt = ui.ctx().input(|i| i.stable_dt).min(0.1);
            let k = (1.0 - 14.0 * dt).max(0.0);
            self.sticks[xi] *= k;
            if !left {
                self.sticks[yi] *= k;
            }
            for v in [xi, yi] {
                if self.sticks[v].abs() < 0.005 && (v != THR) {
                    self.sticks[v] = 0.0;
                }
            }
        }
        box_(p, r, 24.0, th.bg, Some((1.0, th.edge)));
        p.circle_stroke(c, 100.0, Stroke::new(1.5_f32, th.line));
        p.line_segment([c - vec2(0.0, 100.0), c + vec2(0.0, 100.0)], Stroke::new(2.0_f32, th.line));
        p.line_segment([c - vec2(100.0, 0.0), c + vec2(100.0, 0.0)], Stroke::new(2.0_f32, th.line));
        let k = c + vec2(self.sticks[xi] * 100.0, -self.sticks[yi] * 100.0);
        p.line_segment([c, k], Stroke::new(3.0_f32, alpha(th.brand, 0.3)));
        p.circle_filled(k + vec2(0.0, 4.0), 24.0, alpha(th.brand, 0.25));
        p.circle_filled(k, 22.0, if resp.hovered() || resp.dragged() { th.brand_hi } else { th.brand });
        p.circle_stroke(k, 22.0, Stroke::new(3.0_f32, Color32::WHITE));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
    }

    fn page_joy(&mut self, ui: &egui::Ui, p: &egui::Painter) {
        let th = self.th;
        let sending = self.sending();
        let ch = self.channels();

        // top bar
        let bar = rr(256.0, 108.0, 920.0, 72.0);
        box_(p, bar, 16.0, th.card, Some((1.0, th.edge)));
        let port_r = rr(272.0, 124.0, 220.0, 40.0);
        let resp = hit(ui, port_r, "goto-port");
        box_(p, port_r, 10.0, th.field, Some((1.0, if resp.hovered() { th.brand } else { th.edge })));
        let (dot, label) = match (&self.connected, self.device_role()) {
            (Some(port), Some(Role::Tx)) => (th.good, format!("{port} · {} · TX", self.baud)),
            (Some(port), Some(Role::Rx)) => (th.good, format!("{port} · {} · RX", self.baud)),
            (Some(port), None) => (th.warn, format!("{port} · รอบอร์ดตอบ")),
            (None, _) => (th.faint, "ยังไม่ได้เชื่อมต่อ".into()),
        };
        p.circle_filled(pos2(290.0, 144.0), 4.0, dot);
        text(p, pos2(302.0, 144.0), Align2::LEFT_CENTER, label, fr(14.0), th.text);
        caret(p, pos2(474.0, 144.0), th.dim);
        if resp.clicked() {
            self.page = Page::Sim;
        }

        text(p, pos2(512.0, 116.0), Align2::LEFT_TOP, "ควบคุมด้วย", fr(11.0), th.dim);
        let seg = rr(512.0, 134.0, 300.0, 34.0);
        box_(p, seg, 10.0, th.soft, None);
        let pad_label = if self.pad_name.is_some() { "เกมแพด USB" } else { "เกมแพด (ไม่พบ)" };
        let opts = [(Input::Mouse, "เมาส์", 92.0), (Input::Keyboard, "คีย์บอร์ด", 92.0), (Input::Gamepad, pad_label, 108.0)];
        let mut x = 516.0;
        for (inp, label, w) in opts {
            let r = rr(x, 138.0, w, 26.0);
            let resp = hit(ui, r, label);
            let on = self.input == inp;
            if on {
                box_(p, r, 8.0, th.card, None);
            }
            let f = if on { fmed(13.0) } else { fr(13.0) };
            text(p, r.center(), Align2::CENTER_CENTER, label, f, if on { th.brand } else { th.dim });
            if resp.clicked() {
                self.input = inp;
                self.save_settings();
            }
            x += w;
        }

        text(p, pos2(832.0, 116.0), Align2::LEFT_TOP, "อัตราส่ง (คลิกเพื่อเปลี่ยน)", fr(11.0), th.dim);
        let hz = self.link.shared.hz.load(Ordering::Relaxed);
        let rate_r = rr(832.0, 134.0, 120.0, 34.0);
        let resp = hit(ui, rate_r, "rate");
        text(p, pos2(832.0, 151.0), Align2::LEFT_CENTER, format!("{hz} Hz · {:.0} ms", 1000.0 / hz as f32), fsemi(15.0), if resp.hovered() { th.brand } else { th.text });
        if resp.clicked() {
            let i = RATES.iter().position(|r| *r == hz).map(|i| (i + 1) % RATES.len()).unwrap_or(3);
            self.link.shared.hz.store(RATES[i], Ordering::Relaxed);
            self.save_settings();
        }

        text(p, pos2(972.0, 144.0), Align2::LEFT_CENTER, "ส่งค่าจอย", fmed(14.0), th.text);
        if self.toggle(ui, p, pos2(1046.0, 131.0), "send", sending, th.good) {
            self.start_sending(!sending);
        }
        let (st, col) = if sending { ("ออนไลน์", th.good) } else { ("หยุด", th.faint) };
        text(p, pos2(1104.0, 144.0), Align2::LEFT_CENTER, st, fsemi(13.0), col);

        // gimbals
        let g = rr(256.0, 196.0, 600.0, 372.0);
        self.card(p, g, "สติ๊กจำลอง");
        let chip = rr(726.0, 210.0, 110.0, 24.0);
        box_(p, chip, 12.0, th.soft, None);
        text(p, chip.center(), Align2::CENTER_CENTER, "Mode 2 · AETR", fmed(12.0), th.brand);
        let hint = match self.input {
            Input::Mouse => "ลากลูกบอลด้วยเมาส์",
            Input::Keyboard => "W/S คันเร่ง · A/D yaw · ลูกศร pitch/roll",
            Input::Gamepad => "สติ๊กซ้าย/ขวาของเกมแพด",
        };
        text(p, pos2(420.0, 224.0), Align2::LEFT_CENTER, hint, fr(12.0), th.faint);
        self.gimbal(ui, p, rr(296.0, 248.0, 240.0, 240.0), true);
        self.gimbal(ui, p, rr(576.0, 248.0, 240.0, 240.0), false);
        text(p, pos2(416.0, 510.0), Align2::CENTER_TOP, "ซ้าย · Throttle / Yaw", fmed(13.0), th.text);
        text(p, pos2(416.0, 532.0), Align2::CENTER_TOP, format!("THR {} · YAW {} µs", ch[2], ch[3]), fr(12.0), th.dim);
        text(p, pos2(696.0, 510.0), Align2::CENTER_TOP, "ขวา · Pitch / Roll", fmed(13.0), th.text);
        text(p, pos2(696.0, 532.0), Align2::CENTER_TOP, format!("PIT {} · ROL {} µs", ch[1], ch[0]), fr(12.0), th.dim);

        // switches
        let s = rr(256.0, 584.0, 600.0, 136.0);
        self.card(p, s, "สวิตช์ AUX");
        text(p, pos2(276.0, 632.0), Align2::LEFT_TOP, "CH5 · ARM", fr(12.0), th.dim);
        if self.toggle(ui, p, pos2(276.0, 656.0), "arm", self.arm, th.bad) {
            if !self.arm && ch[2] > 1050 {
                self.toast("ลดคันเร่งให้ต่ำสุดก่อน ARM", Tone::Warn);
            } else {
                self.arm = !self.arm;
            }
        }
        let (al, ac) = if self.arm { ("ARMED", th.bad) } else { ("DISARMED", th.faint) };
        text(p, pos2(332.0, 669.0), Align2::LEFT_CENTER, al, fsemi(13.0), ac);
        text(p, pos2(276.0, 690.0), Align2::LEFT_TOP, "ARM ได้เมื่อคันเร่งต่ำสุดเท่านั้น", fr(11.0), th.faint);

        text(p, pos2(436.0, 632.0), Align2::LEFT_TOP, "CH6 · โหมดบิน (3 ตำแหน่ง)", fr(12.0), th.dim);
        box_(p, rr(436.0, 654.0, 228.0, 32.0), 10.0, th.soft, None);
        for (i, label) in ["ANGLE", "HORIZON", "ACRO"].into_iter().enumerate() {
            let r = rr(440.0 + i as f32 * 74.0, 658.0, 72.0, 24.0);
            let resp = hit(ui, r, label);
            let on = self.mode == i;
            if on {
                box_(p, r, 8.0, th.card, None);
            }
            text(p, r.center(), Align2::CENTER_CENTER, label, if on { fsemi(12.0) } else { fr(12.0) }, if on { th.brand } else { th.dim });
            if resp.clicked() {
                self.mode = i;
            }
        }
        text(p, pos2(696.0, 632.0), Align2::LEFT_TOP, "CH7", fr(12.0), th.dim);
        if self.toggle(ui, p, pos2(696.0, 656.0), "ch7", self.ch7, th.brand) {
            self.ch7 = !self.ch7;
        }
        text(p, pos2(772.0, 632.0), Align2::LEFT_TOP, "CH8", fr(12.0), th.dim);
        if self.toggle(ui, p, pos2(772.0, 656.0), "ch8", self.ch8, th.brand) {
            self.ch8 = !self.ch8;
        }

        // channel bars: what the RX received when connected to one, else what we send
        let rx_view = self.device_role() == Some(Role::Rx);
        let shown = match (&self.rx_channels, rx_view) {
            (Some((c, _)), true) => *c,
            _ => ch,
        };
        let cc = rr(872.0, 196.0, 304.0, 524.0);
        self.card(p, cc, if rx_view { "ค่าที่ตัวรับได้รับ 16 ช่อง" } else { "ค่าที่ส่งออก 16 ช่อง" });
        let names = ["ROL", "PIT", "THR", "YAW", "ARM", "MODE", "", "", "", "", "", "", "", "", "", ""];
        for i in 0..16 {
            let y = 261.0 + i as f32 * 26.0;
            text(p, pos2(892.0, y), Align2::LEFT_CENTER, format!("CH{} {}", i + 1, names[i]), fr(12.0), th.dim);
            let track = rr(962.0, y - 4.0, 136.0, 8.0);
            box_(p, track, 4.0, th.track, None);
            let frac = ((shown[i] as f32 - 988.0) / 1024.0).clamp(0.0, 1.0);
            let col = if i == 4 && shown[i] > 1500 { th.bad } else if i < 4 { th.brand } else { alpha(th.brand, 0.6) };
            box_(p, rr(962.0, y - 4.0, (136.0 * frac).max(4.0), 8.0), 4.0, col, None);
            text(p, pos2(1156.0, y), Align2::RIGHT_CENTER, shown[i], fmed(12.0), th.text);
        }
        let fb = rr(888.0, 672.0, 272.0, 36.0);
        box_(p, fb, 8.0, th.bg, None);
        let last = self.link.shared.last.lock().unwrap().clone();
        let hex = if last.is_empty() {
            "— ยังไม่ได้ส่ง —".to_string()
        } else {
            let mut s: String = last.iter().take(10).map(|b| format!("{b:02X} ")).collect();
            s.push('…');
            s
        };
        text(p, pos2(898.0, 676.0), Align2::LEFT_TOP, "เฟรมล่าสุด · CRSF RC_CHANNELS (0x16)", fr(11.0), th.dim);
        text(p, pos2(898.0, 692.0), Align2::LEFT_TOP, hex, fmono(11.0), th.dim);
    }

    fn draw_toast(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let age = t.at.elapsed().as_secs_f32();
        if age > 4.0 {
            self.toast = None;
            return;
        }
        let a = (4.0 - age).min(0.25) / 0.25;
        let th = self.th;
        let (bg, fg) = match t.tone {
            Tone::Good => (th.good, Color32::WHITE),
            Tone::Warn => (th.warn, Color32::WHITE),
            Tone::Info => (th.brand, Color32::WHITE),
        };
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("toast")));
        let galley = p.layout_no_wrap(thai(&t.msg).into_owned(), fmed(13.0), fg);
        let w = galley.size().x + 40.0;
        let r = Rect::from_center_size(pos2(716.0, 96.0), vec2(w, 34.0));
        shadow(&p, r, 17.0, Color32::from_black_alpha((50.0 * a) as u8), 6.0, 16.0);
        box_(&p, r, 17.0, alpha(bg, a), None);
        p.galley(r.center() - galley.size() / 2.0, galley, alpha(fg, a));
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_link();
        self.update_input(ctx);
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
            let p = ui.painter().clone();
            let (title, sub) = match self.page {
                Page::Sim => ("จำลอง Handset / Remote", "ตั้งให้บอร์ดทำตัวเป็นตัวส่งหรือตัวรับ และเปิดวิทยุเองตั้งแต่จ่ายไฟ"),
                Page::Joy => ("จอยจำลอง (USB Serial)", "บังคับจากคอม — ส่งเฟรม CRSF RC_CHANNELS ผ่าน USB เข้าโมดูล TX แทน handset"),
            };
            self.chrome(ui, &p, title, sub);
            match self.page {
                Page::Sim => self.page_sim(ui, &p),
                Page::Joy => self.page_joy(ui, &p),
            }
        });
        self.draw_toast(ctx);
        // keep stats, sticks and counters moving
        let live = self.connected.is_some() || self.input != Input::Mouse || self.sticks.iter().any(|v| v.abs() > 0.004 && *v != -1.0);
        ctx.request_repaint_after(Duration::from_millis(if live { 33 } else { 250 }));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.link.shared.sending.store(false, Ordering::Relaxed);
        self.save_settings();
    }
}

// ---------------------------------------------------------------- setup

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts");
    let sys = |f: &str| std::fs::read(dir.join(f)).ok();
    let mut put = |k: &str, d: Vec<u8>| {
        fonts.font_data.insert(k.into(), Arc::new(egui::FontData::from_owned(d)));
    };
    put("kanit", KANIT_REGULAR.to_vec());
    put("kanit-medium", KANIT_MEDIUM.to_vec());
    put("kanit-semibold", KANIT_SEMIBOLD.to_vec());
    let has_sym = sys("seguisym.ttf").map(|d| put("sym", d)).is_some();
    let has_mono = sys("consola.ttf").map(|d| put("mono", d)).is_some();
    let defaults = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let chain = |first: &str| -> Vec<String> {
        let mut v = vec![first.to_string()];
        if has_sym {
            v.push("sym".into());
        }
        v.extend(defaults.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, chain("kanit"));
    fonts.families.insert(FontFamily::Name("medium".into()), chain("kanit-medium"));
    fonts.families.insert(FontFamily::Name("semibold".into()), chain("kanit-semibold"));
    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    if has_mono {
        mono.insert(0, "mono".into());
    }
    mono.push("kanit".into());
    ctx.set_fonts(fonts);
}

fn icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(ICON_PNG).ok()?.to_rgba8();
    Some(egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() })
}

/// `--probe COM5 [baud]`: ping the board and list its CRSF parameters. Read-only:
/// it sends no RC frames and changes nothing.
fn probe(port: &str, baud: u32) {
    use std::io::{Read, Write};
    let mut p = match serialport::new(port, baud).timeout(Duration::from_millis(20)).open() {
        Ok(p) => p,
        Err(e) => {
            println!("OPEN FAILED {port}: {e}");
            return;
        }
    };
    let _ = p.write_data_terminal_ready(false);
    let _ = p.write_request_to_send(false);
    let mut parser = crsf::Parser::default();
    let mut buf = [0u8; 512];
    let mut device: Option<crsf::DeviceInfo> = None;
    let start = Instant::now();
    let mut last_ping = start - Duration::from_secs(5);
    while device.is_none() && start.elapsed() < Duration::from_secs(5) {
        if last_ping.elapsed() > Duration::from_millis(500) {
            last_ping = Instant::now();
            let _ = p.write_all(&crsf::ping(crsf::ADDR_TX));
            let _ = p.write_all(&crsf::ping(crsf::SYNC));
        }
        if let Ok(n) = p.read(&mut buf) {
            for f in parser.push(&buf[..n]) {
                let t = crsf::frame_type(&f);
                if t == crsf::T_DEVICE_INFO {
                    let hex: String = crsf::payload(&f).iter().map(|b| format!("{b:02X} ")).collect();
                    println!("device info payload: {hex}");
                    device = crsf::device_info(crsf::payload(&f));
                } else {
                    println!("frame type 0x{t:02X} len {}", f.len());
                }
            }
        }
    }
    let Some(dev) = device else {
        println!("NO DEVICE INFO on {port} @ {baud}");
        return;
    };
    println!("DEVICE 0x{:02X} {:?} params={}", dev.origin, dev.name, dev.params);
    for idx in 1..=dev.params.min(args_limit()) {
        let mut data = Vec::new();
        let mut chunk = 0u8;
        let mut tries = 0;
        let mut done = false;
        while !done && tries < 5 {
            let _ = p.write_all(&crsf::param_read(dev.origin, idx, chunk));
            let t0 = Instant::now();
            let mut got = false;
            while !got && t0.elapsed() < Duration::from_millis(400) {
                if let Ok(n) = p.read(&mut buf) {
                    if std::env::var("PROBE_RAW").is_ok() && n > 0 {
                        let hex: String = buf[..n].iter().map(|b| format!("{b:02X} ")).collect();
                        println!("    rx {hex}");
                    }
                    for f in parser.push(&buf[..n]) {
                        let pl = crsf::payload(&f);
                        if crsf::frame_type(&f) == crsf::T_PARAM_ENTRY && pl.len() >= 5 && pl[2] == idx {
                            data.extend_from_slice(&pl[4..]);
                            got = true;
                            if pl[3] == 0 {
                                done = true;
                            } else {
                                chunk += 1;
                            }
                        }
                    }
                }
            }
            if !got {
                tries += 1;
            }
        }
        match crsf::parse_param(idx, &data) {
            Some(q) if !q.options.is_empty() => {
                println!("  #{idx:<2} {:<22} = {}  [{}]", q.name, q.options.get(q.value as usize).map(String::as_str).unwrap_or("?"), q.options.join(";"))
            }
            Some(q) if !q.info.is_empty() => println!("  #{idx:<2} {:<22} : {}", q.name, q.info),
            Some(q) => println!("  #{idx:<2} {}", q.name),
            None => println!("  #{idx:<2} (no answer)"),
        }
    }
}

fn args_limit() -> u8 {
    std::env::var("PROBE_LIMIT").ok().and_then(|v| v.parse().ok()).unwrap_or(255)
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--probe") {
        let port = args.get(i + 1).cloned().unwrap_or_else(|| "COM1".into());
        let baud = args.get(i + 2).and_then(|b| b.parse().ok()).unwrap_or(460800);
        probe(&port, baud);
        return Ok(());
    }
    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([W, H])
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_title(format!("CerLinks ELRS Simulator v{VERSION}"));
    if let Some(i) = icon() {
        vp = vp.with_icon(Arc::new(i));
    }
    let options = eframe::NativeOptions { viewport: vp, ..Default::default() };
    eframe::run_native("CerLinks ELRS Simulator", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
