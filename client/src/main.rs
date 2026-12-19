#[global_allocator] static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
use eframe::egui;
use client::ui::Lumier;

fn main() -> eframe::Result {
    init_ui()
}

fn init_ui () -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([800.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Login Window",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::<Lumier>::default())
        }),
    )
}