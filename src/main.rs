use adb_client::usb::{ADBUSBDevice, find_all_connected_adb_devices};
use adb_client::{ADBDeviceExt, ADBListItemType};
use anyhow::{Result, bail};

const CAMERA_DIR: &str = "/sdcard/DCIM/Camera";

fn main() -> Result<()> {
    let devices = find_all_connected_adb_devices()?;
    let Some(info) = devices.first() else {
        bail!("No phone with USB debugging found.");
    };
    println!(
        "{:04x}:{:04x} {}",
        info.vendor_id, info.product_id, info.device_description
    );
    let phone = ADBUSBDevice::new(info.vendor_id, info.product_id)?;
    let mut files = Vec::new();
    for item in phone.list(CAMERA_DIR)? {
        if let ADBListItemType::File(f) = item {
            files.push(f);
        }
    }
    println!("{} files in {CAMERA_DIR}", files.len());
    for f in files.iter().take(5) {
        println!("{f:?}");
    }
    Ok(())
}
