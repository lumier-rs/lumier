use eframe::egui;
use std::sync::{Arc, Mutex};

use crate::client::ChatClient;

#[derive(Default)]
pub struct Lumier {
    screen: AppScreen,
    client: Option<ChatClient>,
    login_address: String,
    login_nickname: String,
    login_password: String,
    register_address: String,
    register_nickname: String,
    register_password: String,
    messages: Arc<Mutex<Vec<String>>>,
    input_text: String,
}

#[derive(Default)]
enum AppScreen {
    #[default]
    Auth_Login,
    Auth_Register,
    Chat,
}
impl Lumier {
    fn show_auth_login_screen(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Login");
            ui.horizontal(|ui| {
                let addr_label = ui.label("Address: ");
                ui.text_edit_singleline(&mut self.login_address)
                    .labelled_by(addr_label.id);
            });
            ui.horizontal(|ui| {
                let nick_label = ui.label("Nickname: ");
                ui.text_edit_singleline(&mut self.login_nickname)
                    .labelled_by(nick_label.id);
            });
            ui.horizontal(|ui| {
                let pass_label = ui.label("Password: ");
                ui.text_edit_singleline(&mut self.login_password)
                    .labelled_by(pass_label.id);
            });
            let login_button = ui.button("Log in");
            let register_button = ui.button("Register");

            if login_button.clicked() {
                if let Ok(client) =
                    ChatClient::connect(self.login_nickname.clone(), self.login_address.clone())
                {
                    let _ = client.start_listening(Arc::clone(&self.messages), ui.ctx().clone());
                    self.client = Some(client);
                    self.screen = AppScreen::Chat;
                }
                self.screen = AppScreen::Chat;
            } else if register_button.clicked() {
                self.screen = AppScreen::Auth_Register;
            } else {
                // Nothin here
            }
        });
    }

    fn show_auth_register_screen(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Register");
            ui.horizontal(|ui| {
                let addr_label = ui.label("Address: ");
                ui.text_edit_singleline(&mut self.login_address)
                    .labelled_by(addr_label.id);
            });
            ui.horizontal(|ui| {
                let nick_label = ui.label("Nickname: ");
                ui.text_edit_singleline(&mut self.register_nickname)
                    .labelled_by(nick_label.id);
            });
            ui.horizontal(|ui| {
                let pass_label = ui.label("Password: ");
                ui.text_edit_singleline(&mut self.register_password)
                    .labelled_by(pass_label.id);
            });
            let register_button = ui.button("Register");
            let login_button = ui.button("Log in");

            if login_button.clicked() {
                self.screen = AppScreen::Auth_Login;
            } else if register_button.clicked() {
                self.screen = AppScreen::Chat;
            } else {
                // Nothin here
            }
        });
    }

    fn show_chat_screen(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("chat_input_panel").show(ui, |ui| {
            ui.horizontal(|ui| {
                //ui.text_edit_singleline(&mut self.input_text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let send_button = ui.button("Send");
                    ui.add_sized(ui.available_size(), egui::TextEdit::singleline(&mut self.input_text));
                    if send_button.clicked() && !self.input_text.trim().is_empty() {
                        if let Some(client) = &mut self.client {
                            let text = self.input_text.trim().to_string();
                            if client.send_message(text.clone()).is_ok() {
                                if let Ok(mut list) = self.messages.lock() {
                                    list.push(format!("[You]: {}", text)); 
                                }
                                self.input_text.clear();
                            }
                        }
                    }
                });
                
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Chat");
            ui.separator();

            egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                if let Ok(list) = self.messages.lock() {
                    for msg in list.iter() {
                        ui.label(msg);
                    }
                }
            });
        });
    }
}

impl eframe::App for Lumier {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        match self.screen {
            AppScreen::Auth_Login => self.show_auth_login_screen(ui),
            AppScreen::Auth_Register => self.show_auth_register_screen(ui),
            AppScreen::Chat => self.show_chat_screen(ui),
        }
    }
}
