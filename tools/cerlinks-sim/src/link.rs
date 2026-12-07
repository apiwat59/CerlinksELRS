//! Serial worker: owns the port, splits incoming CRSF frames and sends the
//! RC channel frame at a fixed rate while `sending` is on.

use crate::crsf;
use eframe::egui;
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub enum Cmd {
    Open(String, u32),
    Close,
    Send(Vec<u8>),
}

pub enum Ev {
    Opened(String),
    Closed(Option<String>),
    Frame(Vec<u8>),
}

pub struct Shared {
    /// Channel values in microseconds.
    pub channels: Mutex<[u16; 16]>,
    pub sending: AtomicBool,
    pub hz: AtomicU32,
    pub sent: AtomicU64,
    pub last: Mutex<Vec<u8>>,
}

pub struct Link {
    pub tx: Sender<Cmd>,
    pub rx: Receiver<Ev>,
    pub shared: Arc<Shared>,
}

impl Link {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (cmd_tx, cmd_rx) = channel();
        let (ev_tx, ev_rx) = channel();
        let shared = Arc::new(Shared {
            channels: Mutex::new([crsf::US_MID; 16]),
            sending: AtomicBool::new(false),
            hz: AtomicU32::new(250),
            sent: AtomicU64::new(0),
            last: Mutex::new(Vec::new()),
        });
        let sh = shared.clone();
        std::thread::Builder::new()
            .name("serial".into())
            .spawn(move || worker(ctx, cmd_rx, ev_tx, sh))
            .expect("serial thread");
        Link { tx: cmd_tx, rx: ev_rx, shared }
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }
}

type Port = Box<dyn serialport::SerialPort>;

fn open(name: &str, baud: u32) -> Result<Port, String> {
    let mut p = serialport::new(name, baud).timeout(Duration::from_millis(2)).open().map_err(|e| e.to_string())?;
    // ESP32 boards wire DTR/RTS to EN/IO0: keep both released so opening the
    // port does not reset the board or put it in the bootloader.
    let _ = p.write_data_terminal_ready(false);
    let _ = p.write_request_to_send(false);
    Ok(p)
}

fn worker(ctx: egui::Context, cmd_rx: Receiver<Cmd>, ev_tx: Sender<Ev>, sh: Arc<Shared>) {
    let mut port: Option<Port> = None;
    let mut parser = crsf::Parser::default();
    let mut next = Instant::now();
    let mut buf = [0u8; 512];
    let emit = |ev: Ev| {
        let _ = ev_tx.send(ev);
        ctx.request_repaint();
    };

    loop {
        // commands: block while idle, poll while a port is open
        let cmd = if port.is_some() {
            match cmd_rx.try_recv() {
                Ok(c) => Some(c),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        } else {
            match cmd_rx.recv_timeout(Duration::from_millis(200)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        match cmd {
            Some(Cmd::Open(name, baud)) => {
                port = None;
                sh.sending.store(false, Ordering::Relaxed);
                match open(&name, baud) {
                    Ok(p) => {
                        port = Some(p);
                        parser = crsf::Parser::default();
                        emit(Ev::Opened(name));
                    }
                    Err(e) => emit(Ev::Closed(Some(e))),
                }
                continue;
            }
            Some(Cmd::Close) => {
                if port.take().is_some() {
                    emit(Ev::Closed(None));
                }
                sh.sending.store(false, Ordering::Relaxed);
                continue;
            }
            Some(Cmd::Send(bytes)) => {
                if let Some(p) = port.as_mut() {
                    if let Err(e) = p.write_all(&bytes) {
                        port = None;
                        sh.sending.store(false, Ordering::Relaxed);
                        emit(Ev::Closed(Some(e.to_string())));
                    }
                }
                continue;
            }
            None => {}
        }

        let Some(p) = port.as_mut() else { continue };
        let mut failed = None;
        match p.read(&mut buf) {
            Ok(n) if n > 0 => {
                for f in parser.push(&buf[..n]) {
                    emit(Ev::Frame(f));
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::TimedOut || e.kind() == ErrorKind::WouldBlock => {}
            Err(e) => failed = Some(e.to_string()),
        }

        if failed.is_none() && sh.sending.load(Ordering::Relaxed) {
            let now = Instant::now();
            if now >= next {
                let hz = sh.hz.load(Ordering::Relaxed).clamp(25, 1000);
                let period = Duration::from_micros(1_000_000 / hz as u64);
                let ch = *sh.channels.lock().unwrap();
                let f = crsf::rc_frame(&ch);
                match p.write_all(&f) {
                    Ok(()) => {
                        sh.sent.fetch_add(1, Ordering::Relaxed);
                        *sh.last.lock().unwrap() = f;
                    }
                    Err(e) => failed = Some(e.to_string()),
                }
                next += period;
                if next < now {
                    next = now + period;
                }
            }
        }

        if let Some(e) = failed {
            port = None;
            sh.sending.store(false, Ordering::Relaxed);
            emit(Ev::Closed(Some(e)));
        }
    }
}
