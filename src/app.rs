//! egui front end: a background worker keeps the phone in sync, the UI shows status.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui;

use crate::phone::{self, Hooks, Mode, Outcome};

/// Requests from the UI to the worker.
pub enum Cmd {
    ImportAll,
    Shutter,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// No phone with USB debugging visible: show the setup wizard.
    NoPhone,
    Importing {
        done: usize,
        total: usize,
        /// Only a bulk "import existing" can be stopped; new photos always finish.
        can_stop: bool,
    },
    Idle,
    Error(String),
}

pub struct Shared {
    pub status: Status,
    pub phone: Option<String>,
    pub imported: Vec<PathBuf>,
    pub baselined: Option<usize>,
    /// Last problem worth telling the user (e.g. remote shutter blocked).
    pub notice: Option<String>,
}

type SharedRef = Arc<Mutex<Shared>>;

fn lock(s: &SharedRef) -> std::sync::MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

fn worker(shared: SharedRef, rx: Receiver<Cmd>, stop: Arc<AtomicBool>, ctx: egui::Context) {
    let set = |f: &dyn Fn(&mut Shared)| {
        f(&mut lock(&shared));
        ctx.request_repaint();
    };
    let mut phone = None;
    let mut wake_all = false;
    let mut shutter = false;
    loop {
        if phone.is_none() {
            match phone::connect() {
                Ok(Some(p)) => {
                    let name = p.name.clone();
                    set(&|s| {
                        s.phone = Some(name.clone());
                        s.status = Status::Idle;
                    });
                    phone = Some(p);
                }
                Ok(None) => set(&|s| {
                    s.phone = None;
                    s.status = Status::NoPhone;
                }),
                Err(e) => {
                    let msg = format!("{e:#}");
                    set(&|s| {
                        s.phone = None;
                        s.status = Status::Error(msg.clone());
                    });
                }
            }
        }
        if let Some(p) = &phone {
            if std::mem::take(&mut shutter)
                && let Err(e) = p.shutter()
            {
                let msg = e.to_string();
                set(&|s| s.notice = Some(msg.clone()));
            }
            let mode = if wake_all { Mode::All } else { Mode::New };
            stop.store(false, Ordering::SeqCst);
            let can_stop = mode == Mode::All;
            let result = p.sync(
                mode,
                &Hooks {
                    progress: &|done, total| {
                        set(&|s| {
                            s.status = Status::Importing {
                                done,
                                total,
                                can_stop,
                            }
                        });
                    },
                    file_done: &|path| set(&|s| s.imported.push(path.clone())),
                    stop: &|| can_stop && stop.load(Ordering::SeqCst),
                },
            );
            match result {
                Ok(Outcome::Baselined(n)) => set(&|s| {
                    s.baselined = Some(n);
                    s.status = Status::Idle;
                }),
                Ok(Outcome::Imported) => set(&|s| s.status = Status::Idle),
                Err(e) => {
                    // Unplugged or revoked: drop the handle and look again.
                    let msg = format!("{e:#}");
                    set(&|s| s.status = Status::Error(msg.clone()));
                    phone = None;
                }
            }
        }
        // Sleep until the next pass, but wake at once when the user asks for "import all".
        wake_all = false;
        let first = rx.recv_timeout(Duration::from_secs(3)).ok();
        for cmd in first
            .into_iter()
            .chain(std::iter::from_fn(|| rx.try_recv().ok()))
        {
            match cmd {
                Cmd::ImportAll => wake_all = true,
                Cmd::Shutter => shutter = true,
            }
        }
    }
}

pub struct App {
    shared: SharedRef,
    cmds: Sender<Cmd>,
    stop: Arc<AtomicBool>,
    confirming: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            status: Status::NoPhone,
            phone: None,
            imported: Vec::new(),
            baselined: None,
            notice: None,
        }));
        let (cmds, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st, ctx) = (shared.clone(), stop.clone(), cc.egui_ctx.clone());
        thread::spawn(move || worker(s, rx, st, ctx));
        Self {
            shared,
            cmds,
            stop,
            confirming: false,
        }
    }
}

/// `/home/me/Pictures/usbsnap` -> `~/Pictures/usbsnap`
fn display_path(p: &std::path::Path) -> String {
    match dirs::home_dir().and_then(|h| p.strip_prefix(h).ok().map(|r| r.to_owned())) {
        Some(rest) => format!("~/{}", rest.display()),
        None => p.display().to_string(),
    }
}

const WIZARD: [&str; 5] = [
    "Connect the phone with a data cable and pick “File transfer” in the USB notification.",
    "Settings → About phone: tap the OS version 7 times to unlock Developer options.",
    "Settings → Additional settings → Developer options: turn on USB debugging.",
    "Reconnect the cable. On the phone, tick “Always allow from this computer” first, then tap “Allow” (you only need to do this once).",
    "Xiaomi / Redmi / Poco only, for the “Take a photo” button: also turn on “USB debugging (Security settings)” in Developer options (needs a Mi account).",
];

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let (status, phone, imported, baselined, notice) = {
            let s = lock(&self.shared);
            (
                s.status.clone(),
                s.phone.clone(),
                s.imported.clone(),
                s.baselined,
                s.notice.clone(),
            )
        };
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("usbsnap");
            ui.add_space(8.0);
            match (&status, &phone) {
                (Status::NoPhone, _) => {
                    ui.label("No phone with USB debugging found. Set it up once:");
                    ui.add_space(4.0);
                    for (i, step) in WIZARD.iter().enumerate() {
                        ui.label(format!("{}. {step}", i + 1));
                    }
                }
                (
                    Status::Importing {
                        done,
                        total,
                        can_stop,
                    },
                    p,
                ) => {
                    ui.label(format!("{}: importing {done}/{total}…", p.as_deref().unwrap_or("phone")));
                    ui.add(egui::ProgressBar::new(*done as f32 / (*total).max(1) as f32));
                    if *can_stop && ui.button("Stop").clicked() {
                        self.stop.store(true, Ordering::SeqCst);
                    }
                }
                (Status::Idle, p) => {
                    ui.label(format!("{}: connected, watching for new photos.", p.as_deref().unwrap_or("phone")));
                }
                (Status::Error(msg), _) => {
                    ui.colored_label(egui::Color32::LIGHT_RED, format!("Problem: {msg}"));
                    ui.label("Retrying automatically.");
                }
            }
            if let Some(n) = baselined {
                ui.add_space(4.0);
                ui.weak(format!("First connection: {n} existing photos were skipped; only new ones are imported."));
            }
            if status == Status::Idle {
                ui.add_space(8.0);
                if ui.button("Take a photo with the phone").clicked() {
                    lock(&self.shared).notice = None;
                    let _ = self.cmds.send(Cmd::Shutter);
                }
                if let Some(n) = &notice {
                    ui.colored_label(egui::Color32::LIGHT_RED, n);
                }
                ui.add_space(4.0);
                if self.confirming {
                    ui.label("Copy every photo and video in the phone's camera folder? This can be several GB; files already copied are skipped.");
                    ui.horizontal(|ui| {
                        if ui.button("Import all").clicked() {
                            let _ = self.cmds.send(Cmd::ImportAll);
                            self.confirming = false;
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirming = false;
                        }
                    });
                } else if ui.button("Import existing photos…").clicked() {
                    self.confirming = true;
                }
            }
            if let Ok(dest) = phone::dest_dir() {
                ui.add_space(8.0);
                ui.label(format!("Saving to {}", display_path(&dest)));
            }
            ui.separator();
            ui.label(format!("Imported this session: {}", imported.len()));
            egui::ScrollArea::vertical().show(ui, |ui| {
                for p in imported.iter().rev() {
                    ui.monospace(p.file_name().and_then(|n| n.to_str()).unwrap_or("?"));
                }
            });
        });
    }
}
