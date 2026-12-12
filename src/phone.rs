//! Talking to the phone: detect, connect, import new camera files.

use std::fs::{self, File};
use std::path::PathBuf;

use adb_client::usb::{ADBUSBDevice, find_all_connected_adb_devices};
use adb_client::{ADBDeviceExt, ADBListItemType};
use anyhow::{Context, Result, bail};

use crate::import::{self, Entry, State};

pub const CAMERA_DIR: &str = "/sdcard/DCIM/Camera";

pub struct Phone {
    pub name: String,
    dev: ADBUSBDevice,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Only files that appeared since the last pass.
    New,
    /// Also the photos that were already on the phone (skips what is already copied).
    All,
}

pub enum Outcome {
    /// First contact with this phone: existing files were marked as seen.
    Baselined(usize),
    /// The pass ended (all files copied, or stopped by the user).
    Imported,
}

/// Callbacks the UI hands to a sync pass.
pub struct Hooks<'a> {
    /// `(done, total)` before each file and at the end.
    pub progress: &'a dyn Fn(usize, usize),
    /// A file finished copying.
    pub file_done: &'a dyn Fn(PathBuf),
    /// Checked between files; true stops the pass.
    pub stop: &'a dyn Fn() -> bool,
}

/// `USBSNAP_DATA` / `USBSNAP_DEST` override the state and photo folders (used by tests).
pub fn data_dir() -> Result<PathBuf> {
    if let Some(d) = std::env::var_os("USBSNAP_DATA") {
        return Ok(d.into());
    }
    Ok(dirs::data_dir().context("no data dir")?.join("usbsnap"))
}

pub fn dest_dir() -> Result<PathBuf> {
    if let Some(d) = std::env::var_os("USBSNAP_DEST") {
        return Ok(d.into());
    }
    // `dirs` only knows the Pictures folder when ~/.config/user-dirs.dirs exists;
    // minimal systems do not have it, so fall back to ~/Pictures.
    let pictures = dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Pictures")))
        .context("no home directory")?;
    Ok(pictures.join("usbsnap"))
}

/// `None` when no phone with USB debugging is plugged in.
pub fn connect() -> Result<Option<Phone>> {
    let devices = find_all_connected_adb_devices()?;
    let Some(info) = devices.first() else {
        return Ok(None);
    };
    let key = crate::key::ensure_key(&data_dir()?)?;
    // Right after another session ended abruptly the first USB handshake can
    // fail (`Overflow`); a short pause and another try succeeds. Retry quietly
    // so the user never sees that.
    let mut attempt = 1;
    let dev = loop {
        match ADBUSBDevice::new_with_custom_private_key(info.vendor_id, info.product_id, &key) {
            Ok(dev) => break dev,
            Err(_) if attempt < 3 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(800));
            }
            Err(e) => return Err(e.into()),
        }
    };
    let phone = Phone {
        name: info.device_description.clone(),
        dev,
    };
    phone.disable_auth_timeout();
    Ok(Some(phone))
}

/// Why a remote shutter press did not happen.
#[derive(Debug)]
pub enum ShutterError {
    /// The phone refuses `adb shell input`. On Xiaomi/Poco this is the
    /// "USB debugging (Security settings)" switch in Developer options.
    InputBlocked,
    Other(anyhow::Error),
}

impl std::fmt::Display for ShutterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InputBlocked => write!(
                f,
                "The phone blocks remote key presses. Turn on “USB debugging (Security settings)” in Developer options (Xiaomi/Poco), then try again."
            ),
            Self::Other(e) => write!(f, "{e:#}"),
        }
    }
}

const KEYCODE_WAKEUP: &str = "224";
const KEYCODE_CAMERA: &str = "27";

impl Phone {
    fn shell(&self, cmd: &str) -> Result<String> {
        let mut out = Vec::new();
        self.dev.shell_command(cmd, Some(&mut out), None)?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Android forgets an approved PC after 7 days (`adb_allowed_connection_time`,
    /// the "Disable adb authorization timeout" developer option). Turn the timeout
    /// off so the user is not asked again. Best effort: older or locked-down
    /// phones may refuse, and then the normal 7-day behaviour simply stays.
    fn disable_auth_timeout(&self) {
        const KEY: &str = "adb_allowed_connection_time";
        let Ok(current) = self.shell(&format!("settings get global {KEY}")) else {
            return;
        };
        if current.trim() != "0" {
            let _ = self.shell(&format!("settings put global {KEY} 0"));
        }
    }

    /// Wake the screen, open the stock camera and press its shutter key.
    pub fn shutter(&self) -> std::result::Result<(), ShutterError> {
        let run = |cmd: &str| self.shell(cmd).map_err(ShutterError::Other);
        if run(&format!("input keyevent {KEYCODE_WAKEUP}"))?.contains("INJECT_EVENTS") {
            return Err(ShutterError::InputBlocked);
        }
        run("am start -a android.media.action.STILL_IMAGE_CAMERA")?;
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let out = run(&format!("input keyevent {KEYCODE_CAMERA}"))?;
        if out.contains("INJECT_EVENTS") {
            return Err(ShutterError::InputBlocked);
        }
        Ok(())
    }

    fn serial(&self) -> Result<String> {
        let mut out = Vec::new();
        self.dev
            .shell_command("getprop ro.serialno", Some(&mut out), None)?;
        let s: String = String::from_utf8_lossy(&out)
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        if s.is_empty() {
            bail!("phone reported no serial number");
        }
        Ok(s)
    }

    fn listing(&self) -> Result<Vec<Entry>> {
        Ok(self
            .dev
            .list(CAMERA_DIR)?
            .into_iter()
            .filter_map(|i| match i {
                ADBListItemType::File(f) => Some(Entry {
                    name: f.name,
                    size: f.size,
                    time: f.time,
                }),
                _ => None,
            })
            .collect())
    }

    /// One pass: import everything new.
    pub fn sync(&self, mode: Mode, hooks: &Hooks) -> Result<Outcome> {
        let listing = self.listing()?;
        let state_path = data_dir()?.join(format!("{}.json", self.serial()?));
        let mut state = match State::load(&state_path)? {
            Some(s) => s,
            None if mode == Mode::All => State::default(),
            None => {
                let mut s = State::default();
                for e in &listing {
                    s.mark(e);
                }
                s.save(&state_path)?;
                return Ok(Outcome::Baselined(listing.len()));
            }
        };

        let dest = dest_dir()?;
        let todo = match mode {
            Mode::New => import::pending(&listing, &state),
            Mode::All => import::missing_in(&listing, &dest),
        };
        if mode == Mode::All {
            // Everything on the phone is now handled by this pass (or already
            // copied); a failed pass is retried with another "import existing",
            // which goes by what is in the folder, not by the state.
            for e in &listing {
                state.mark(e);
            }
            state.save(&state_path)?;
        }
        let total = todo.len();
        let mut done = 0;
        if total > 0 {
            fs::create_dir_all(&dest)?;
        }
        for e in todo {
            if (hooks.stop)() {
                break;
            }
            (hooks.progress)(done, total);
            let target = import::destination(&dest, &e);
            let mut part = target.clone().into_os_string();
            part.push(".part");
            let part = PathBuf::from(part);
            let mut f = File::create(&part)?;
            self.dev
                .pull(&format!("{CAMERA_DIR}/{}", e.name), &mut f)
                .with_context(|| format!("pulling {}", e.name))?;
            f.sync_all()?;
            fs::rename(&part, &target)?;
            state.mark(&e);
            state.save(&state_path)?;
            done += 1;
            (hooks.file_done)(target);
        }
        (hooks.progress)(done, total);
        Ok(Outcome::Imported)
    }
}
