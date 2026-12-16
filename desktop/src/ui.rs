use eframe::{App, egui};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::client::ChatClient;
use core::protocol::UserInfo;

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
    online_users: Arc<Mutex<Vec<UserInfo>>>,
    chats: Arc<Mutex<HashMap<String, Vec<String>>>>,
    auth_error: Arc<Mutex<Option<String>>>,
    selected_peer: Option<UserInfo>,
    input_text: String,
}

#[derive(Default, PartialEq)]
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
            if let Some(err) = self.auth_error.lock().unwrap().as_ref() {
                ui.colored_label(egui::Color32::RED, err);
            }

            if login_button.clicked() {
                *self.auth_error.lock().unwrap() = None;
                self.client = None;
                if let Ok(mut client) =
                    ChatClient::connect(self.login_nickname.clone(), self.login_address.clone())
                {
                    let _ = client.start_listening(
                        Arc::clone(&self.online_users),
                        Arc::clone(&self.chats),
                        Arc::clone(&self.auth_error),
                        ui.ctx().clone(),
                    );
                    let _ = client.send_auth(false, self.login_password.clone());
                    self.client = Some(client);
                } else {
                    *self.auth_error.lock().unwrap() = Some("Cannot connect to server".to_string());
                }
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
                ui.text_edit_singleline(&mut self.register_address)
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
            if let Some(err) = self.auth_error.lock().unwrap().as_ref() {
                ui.colored_label(egui::Color32::RED, err);
            }

            if login_button.clicked() {
                self.screen = AppScreen::Auth_Login;
            } else if register_button.clicked() {
                *self.auth_error.lock().unwrap() = None;
                if let Ok(mut client) = ChatClient::connect(
                    self.register_nickname.clone(),
                    self.register_address.clone(),
                ) {
                    let _ = client.start_listening(
                        Arc::clone(&self.online_users),
                        Arc::clone(&self.chats),
                        Arc::clone(&self.auth_error),
                        ui.ctx().clone(),
                    );
                    let _ = client.send_auth(true, self.register_password.clone());
                    self.client = Some(client);
                } else {
                    *self.auth_error.lock().unwrap() = Some("Cannot connect to server".to_string());
                }
            } else {
                // Nothin here
            }
        });
    }

    fn show_chat_screen(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("users_panel")
            .resizable(true)
            .show(ui, |ui| {
                ui.heading("Users");
                ui.separator();
                let users = self.online_users.lock().unwrap().clone();
                for user in users {
                    let is_selected = self
                        .selected_peer
                        .as_ref()
                        .map(|p| p.uuid == user.uuid)
                        .unwrap_or(false);
                    let user_label = ui.selectable_label(is_selected, &user.nickname);
                    if user_label.clicked() {
                        self.selected_peer = Some(user.clone());
                        if let Some(client) = &mut self.client {
                            let _ = client.start_chat_with(user.uuid);
                        }
                    }
                }
            });
        egui::Panel::bottom("chat_input_panel").show(ui, |ui| {
            ui.horizontal(|ui| {
                //ui.text_edit_singleline(&mut self.input_text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let send_button = ui.button("Send");
                    ui.add_sized(
                        ui.available_size(),
                        egui::TextEdit::singleline(&mut self.input_text),
                    );
                    if send_button.clicked() && !self.input_text.trim().is_empty() {
                        if let (Some(client), Some(peer)) = (&mut self.client, &self.selected_peer)
                        {
                            let text = self.input_text.trim().to_string();
                            if client.send_message(peer.uuid.clone(), text.clone()).is_ok() {
                                self.chats
                                    .lock()
                                    .unwrap()
                                    .entry(peer.uuid.clone())
                                    .or_default()
                                    .push(format!("[You]: {}", text));
                                self.input_text.clear();
                            }
                        }
                    }
                });
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(peer) = &self.selected_peer {
                ui.heading(format!("Chat with {}", peer.nickname));
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if let Some(list) = self.chats.lock().unwrap().get(&peer.uuid) {
                            for msg in list.iter() {
                                ui.label(msg);
                            }
                        }
                    });
            }
        });
    }
}

impl eframe::App for Lumier {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.screen != AppScreen::Chat {
            if let Some(client) = &self.client {
                if client.my_uuid.lock().unwrap().is_some() {
                    self.screen = AppScreen::Chat;
                }
            }
        }
        match self.screen {
            AppScreen::Auth_Login => self.show_auth_login_screen(ui),
            AppScreen::Auth_Register => self.show_auth_register_screen(ui),
            AppScreen::Chat => self.show_chat_screen(ui),
        }
    }
}
