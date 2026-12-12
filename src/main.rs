mod app;
mod import;
mod phone;

fn main() -> eframe::Result {
    eframe::run_native(
        "usbsnap",
        eframe::NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
