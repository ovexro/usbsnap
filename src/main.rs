mod import;

use std::fs::{self, File};
use std::path::PathBuf;

use adb_client::usb::{ADBUSBDevice, find_all_connected_adb_devices};
use adb_client::{ADBDeviceExt, ADBListItemType};
use anyhow::{Context, Result, bail};
use import::{Entry, State};

const CAMERA_DIR: &str = "/sdcard/DCIM/Camera";

fn data_dir() -> Result<PathBuf> {
    Ok(dirs::data_dir().context("no data dir")?.join("usbsnap"))
}

fn dest_dir() -> Result<PathBuf> {
    Ok(dirs::picture_dir()
        .context("no Pictures dir")?
        .join("usbsnap"))
}

fn serial(phone: &ADBUSBDevice) -> Result<String> {
    let mut out = Vec::new();
    phone.shell_command("getprop ro.serialno", Some(&mut out), None)?;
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

fn main() -> Result<()> {
    let import_existing = std::env::args().any(|a| a == "--all");
    let devices = find_all_connected_adb_devices()?;
    let Some(info) = devices.first() else {
        bail!("No phone with USB debugging found.");
    };
    println!("Phone: {}", info.device_description);
    let phone = ADBUSBDevice::new(info.vendor_id, info.product_id)?;

    let listing: Vec<Entry> = phone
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
        .collect();

    let state_path = data_dir()?.join(format!("{}.json", serial(&phone)?));
    let mut state = match State::load(&state_path)? {
        Some(s) => s,
        None if import_existing => State::default(),
        None => {
            // First run for this phone: the existing library is not "new".
            let mut s = State::default();
            for e in &listing {
                s.mark(e);
            }
            s.save(&state_path)?;
            println!(
                "First run: {} existing files marked as seen (use --all to import them).",
                listing.len()
            );
            return Ok(());
        }
    };

    let dest = dest_dir()?;
    fs::create_dir_all(&dest)?;
    let todo = import::pending(&listing, &state);
    println!("{} new file(s)", todo.len());
    for e in todo {
        let target = import::destination(&dest, &e);
        let mut part = target.clone().into_os_string();
        part.push(".part");
        let part = PathBuf::from(part);
        let mut f = File::create(&part)?;
        phone
            .pull(&format!("{CAMERA_DIR}/{}", e.name), &mut f)
            .with_context(|| format!("pulling {}", e.name))?;
        f.sync_all()?;
        fs::rename(&part, &target)?;
        state.mark(&e);
        state.save(&state_path)?;
        println!("imported {}", target.display());
    }
    Ok(())
}
