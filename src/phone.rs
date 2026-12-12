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

pub enum Outcome {
    /// First contact with this phone: existing files were marked as seen.
    Baselined(usize),
    Imported(Vec<PathBuf>),
}

fn data_dir() -> Result<PathBuf> {
    Ok(dirs::data_dir().context("no data dir")?.join("usbsnap"))
}

pub fn dest_dir() -> Result<PathBuf> {
    Ok(dirs::picture_dir()
        .context("no Pictures dir")?
        .join("usbsnap"))
}

/// `None` when no phone with USB debugging is plugged in.
pub fn connect() -> Result<Option<Phone>> {
    let devices = find_all_connected_adb_devices()?;
    let Some(info) = devices.first() else {
        return Ok(None);
    };
    let dev = ADBUSBDevice::new(info.vendor_id, info.product_id)?;
    Ok(Some(Phone {
        name: info.device_description.clone(),
        dev,
    }))
}

impl Phone {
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

    /// One pass: import everything new. `progress(done, total)` is called as files finish.
    pub fn sync(&self, import_existing: bool, progress: &dyn Fn(usize, usize)) -> Result<Outcome> {
        let listing = self.listing()?;
        let state_path = data_dir()?.join(format!("{}.json", self.serial()?));
        let mut state = match State::load(&state_path)? {
            Some(s) => s,
            None if import_existing => State::default(),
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
        let todo = import::pending(&listing, &state);
        let total = todo.len();
        let mut done = Vec::new();
        if total > 0 {
            fs::create_dir_all(&dest)?;
        }
        for e in todo {
            progress(done.len(), total);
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
            done.push(target);
        }
        progress(done.len(), total);
        Ok(Outcome::Imported(done))
    }
}
