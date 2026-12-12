use adb_client::usb::find_all_connected_adb_devices;
use anyhow::Result;

fn main() -> Result<()> {
    let devices = find_all_connected_adb_devices()?;
    if devices.is_empty() {
        println!("No phone with USB debugging found.");
    }
    for d in devices {
        println!(
            "{:04x}:{:04x} {}",
            d.vendor_id, d.product_id, d.device_description
        );
    }
    Ok(())
}
