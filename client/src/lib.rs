#[cfg(target_os = "android")]
pub mod android_bridge;
pub mod client;
pub mod ui;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    if let Some(data_dir) = app.internal_data_path() {
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::env::set_current_dir(&data_dir);
    }

    android_bridge::init(app.clone());
    android_bridge::ensure_storage_permissions();
    android_bridge::ensure_folders();

    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Lumier",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::<ui::Lumier>::default())
        }),
    );
}
