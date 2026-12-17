use eframe::egui::class;
use eframe::{App, egui};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::client::{ChatClient, ChatItem};
use core::protocol::UserInfo;

#[derive(Default)]
pub struct Lumier {
    screen: AppScreen,
    sidebar_tab: SidebarTab,
    client: Option<ChatClient>,
    login_address: String,
    login_tag: String,
    login_password: String,
    register_address: String,
    register_nickname: String,
    register_tag: String,
    register_password: String,
    contacts: Arc<Mutex<Vec<UserInfo>>>,
    pending_requests: Arc<Mutex<Vec<UserInfo>>>,
    friend_code_input: String,
    friend_error: Arc<Mutex<Option<String>>>,
    chats: Arc<Mutex<HashMap<String, Vec<ChatItem>>>>,
    show_stickers: bool,
    sticker_packs: Vec<(String, Vec<std::path::PathBuf>)>,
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

#[derive(Default, PartialEq)]
enum SidebarTab {
    #[default]
    Chats,
    Friends,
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
                let tag_label = ui.label("Tag: ");
                ui.text_edit_singleline(&mut self.login_tag)
                    .labelled_by(tag_label.id);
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
                    ChatClient::connect(self.login_tag.clone(), self.login_address.clone())
                {
                    let _ = client.start_listening(
                        Arc::clone(&self.contacts),
                        Arc::clone(&self.pending_requests),
                        Arc::clone(&self.friend_error),
                        Arc::clone(&self.chats),
                        Arc::clone(&self.auth_error),
                        ui.ctx().clone(),
                    );
                    let _ = client.send_login(self.login_tag.clone(), self.login_password.clone());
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
                let tag_label = ui.label("Tag: ");
                ui.text_edit_singleline(&mut self.register_tag)
                    .labelled_by(tag_label.id);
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
                self.client = None;
                if let Ok(mut client) = ChatClient::connect(
                    self.register_tag.clone(),
                    self.register_address.clone(),
                ) {
                    let _ = client.start_listening(
                         Arc::clone(&self.contacts),
                        Arc::clone(&self.pending_requests),
                        Arc::clone(&self.friend_error),
                        Arc::clone(&self.chats),
                        Arc::clone(&self.auth_error),
                        ui.ctx().clone(),
                    );
                    let _ = client.send_register(self.register_tag.clone(), self.register_nickname.clone(), self.register_password.clone());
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
        if let Some(peer) = &self.selected_peer {
            let still_friend = self.contacts.lock().unwrap().iter().any(|u| u.uuid == peer.uuid);
            if !still_friend {
                self.selected_peer = None;
            }
        }
        egui::Panel::left("users_panel")
            .resizable(true).default_size(240.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.sidebar_tab, SidebarTab::Chats, "Chats");
                    let req_count = self.pending_requests.lock().unwrap().len();
                    let friends_label = if req_count > 0 {
                        format!("Friends ({})", req_count)
                    } else {
                        "Friends".to_string()
                    };
                    ui.selectable_value(&mut self.sidebar_tab, SidebarTab::Friends, friends_label);
                });
                ui.separator();
                match self.sidebar_tab {
                    SidebarTab::Chats => {
                        let contacts = self.contacts.lock().unwrap().clone();
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for user in contacts {
                                let is_selected = self.selected_peer.as_ref().map(|p| p.uuid == user.uuid).unwrap_or(false);
                                let label = format!("{} (@{})", user.nickname, user.tag);
                                if ui.selectable_label(is_selected, label).clicked() {
                                    self.selected_peer = Some(user.clone());
                                    if let Some(client) = &mut self.client {
                                        let _ = client.start_chat_with(user.uuid);
                                    }
                                }
                            }
                        });
                    },
                    SidebarTab::Friends => {
                        if let Some(client) = &self.client {
                            if let Some(code) = client.my_friend_code.lock().unwrap().as_ref() {
                                ui.label(format!("My code: {}", code));
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.text_edit_singleline(&mut self.friend_code_input);
                            if ui.button("Add").clicked() && !self.friend_code_input.trim().is_empty() {
                                if let Some(client) = &mut self.client {
                                    let _ = client.send_friend_request(self.friend_code_input.clone());
                                    self.friend_code_input.clear();
                                }
                            }
                        });
                        if let Some(err) = self.friend_error.lock().unwrap().as_ref() {
                            ui.colored_label(egui::Color32::RED, err);
                        }
                        ui.separator();

                        let pending = self.pending_requests.lock().unwrap().clone();
                        if !pending.is_empty() {
                            ui.heading("Requests");
                            for req in pending {
                                ui.horizontal(|ui| {
                                    ui.label(format!("{} (@{})", req.nickname, req.tag));
                                    if ui.button("Accept").clicked() {
                                        if let Some(client) = &mut self.client {
                                            let _ = client.accept_friend_request(req.uuid.clone());
                                        }
                                    }
                                    if ui.button("Decline").clicked() {
                                        if let Some(client) = &mut self.client {
                                            let _ = client.remove_contact(req.uuid);
                                        }
                                    }
                                });
                            }
                            ui.separator();
                        }

                        ui.heading("My Friends");
                        let contacts = self.contacts.lock().unwrap().clone();
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for friend in contacts {
                                ui.horizontal(|ui| {
                                    ui.label(format!("{} (@{})", friend.nickname, friend.tag));
                                    if ui.button("Remove").clicked() {
                                        if let Some(client) = &mut self.client {
                                            let _ = client.remove_contact(friend.uuid);
                                        }
                                    }
                                });
                            }
                        });
                    },
                }
            });
        egui::Panel::bottom("chat_input_panel").show(ui, |ui| {
            if self.show_stickers {
                if self.sticker_packs.is_empty() {
                    self.sticker_packs = load_sticker_packs();
                }
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        if self.sticker_packs.is_empty() {
                            ui.label("Put PNG/WEBP images into lumier_stickers/<pack_name>/");
                        }
                        for (pack_name, files) in &self.sticker_packs {
                            ui.strong(pack_name);
                            ui.horizontal_wrapped(|ui| {
                                for path in files {
                                    let img = egui::Image::new(format!("file://{}", path.display())).max_size(egui::vec2(52.0, 52.0));
                                    if ui.add(egui::Button::image(img)).clicked() {
                                        if let (Some(client), Some(peer)) = (&mut self.client, &self.selected_peer) {
                                            if let Ok(att) = client.send_sticker(peer.uuid.clone(), path) {
                                                let _ = std::fs::create_dir_all("lumier_downloads");
                                                let save_path = format!("lumier_downloads/{}", att.file_name);
                                                let _ = std::fs::write(&save_path, &att.data);
                                                self.chats.lock().unwrap().entry(peer.uuid.clone()).or_default().push(ChatItem::Sticker {sender: "[You]".to_string(), code: save_path});                                                    self.show_stickers = false;
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    })
                });
            }
            ui.horizontal(|ui| {
                //ui.text_edit_singleline(&mut self.input_text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let file_button = ui.button("+");
                            if file_button.clicked() {
                                if let (Some(client), Some(peer)) = (&mut self.client, &self.selected_peer) {
                                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                                        if let Ok(att) = client.send_file(peer.uuid.clone(), &path) {
                                            let _ = std::fs::create_dir_all("lumier_downloads");
                                            let save_path = format!("lumier_downloads/{}", att.file_name);
                                            let _ = std::fs::write(&save_path, &att.data);
                                            self.chats.lock().unwrap().entry(peer.uuid.clone()).or_default().push(ChatItem::Media {sender: "[You]".to_string(), kind: "File".to_string(), file_name: att.file_name, path: save_path});
                                        }
                                    }
                                }
                            }
                        });
                    });
                    let sticker_button = ui.button(":D");
                    if sticker_button.clicked() {
                        self.show_stickers = !self.show_stickers;
                    }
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
                                    .push(ChatItem::Text(format!("[You]: {}", text)));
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
                                match msg {
                                    ChatItem::Text(text) => { ui.label(text); }
                                    ChatItem::Sticker { sender, code } => {
                                        ui.horizontal(|ui| {
                                            ui.label(format!("{}:", sender));
                                            ui.add(egui::Image::new(format!("file://{}", code)).max_size(egui::vec2(128.0, 128.0)));
                                        });
                                    }
                                    ChatItem::Media { sender, kind, file_name, path } => {
                                        ui.horizontal(|ui| {
                                            ui.label(format!("{} [{}]: {}", sender, kind, file_name));
                                            if ui.button("Open").clicked() {
                                                let _ = open::that(path);
                                            }
                                        });
                                    }
                                }
                            }
                        }
                    });
            }
        });
    }
}

fn load_sticker_packs() -> Vec<(String, Vec<std::path::PathBuf>)> {
    let mut packs = Vec::new();
    let _ = std::fs::create_dir_all("lumier_stickers");
    if let Ok(entries) = std::fs::read_dir("lumier_stickers") {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let pack_name = entry.file_name().to_string_lossy().to_string();
                let mut files = Vec::new();
                if let Ok(sub_entries) = std::fs::read_dir(&path) {
                    for file in sub_entries.flatten() {
                        let f_path = file.path();
                        if let Some(ext) = f_path.extension().and_then(|e| e.to_str()) {
                            if matches!(ext.to_lowercase().as_str(), "png" | "webp" | "jpg" | "jpeg") {
                                files.push(f_path);
                            }
                        }
                    }
                }
                if !files.is_empty() {
                    packs.push((pack_name, files));
                }
            }
        }
    }
    packs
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
