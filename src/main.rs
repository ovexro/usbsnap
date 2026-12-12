mod app;
mod import;
mod key;
mod phone;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id("usbsnap")
            .with_inner_size([620.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "usbsnap",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
