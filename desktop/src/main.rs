use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};
mod client;
mod ui;
use client::ChatClient;
use eframe::egui;
use ui::Lumier;

fn main() -> std::io::Result<()>{
    init_ui();
    // let mut client = ChatClient::connect(nickname, address)?;
    // client.start_listening()?;
    // client.run_input_loop()?;
    Ok(())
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