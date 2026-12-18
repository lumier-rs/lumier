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

fn is_mobile_ui(ui: &egui::Ui) -> bool {
    cfg!(any(target_os = "android", target_os = "ios")) || ui.available_width() < 600.0
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn apply_mobile_safe_area(ui: &mut egui::Ui) -> bool {
    let vp = ui.viewport_rect();
    let content = ui.content_rect();
    let has_system_insets = content != vp;

    let max_h_id = egui::Id::new("mobile_max_viewport_h").with(vp.width().round() as i32);
    let mut max_h = ui.ctx().data(|d| d.get_temp::<f32>(max_h_id)).unwrap_or(vp.height());
    if vp.height() > max_h {
        max_h = vp.height();
    }
    ui.ctx().data_mut(|d| d.insert_temp(max_h_id, max_h));

    let already_bottom = (vp.bottom() - content.bottom()).max(0.0);
    let os_resized_for_kb = (max_h - vp.height()) > 100.0 || already_bottom > 100.0;

    let kb_state_id = egui::Id::new("mobile_soft_kb_open");
    let was_kb_open = ui.ctx().data(|d| d.get_temp::<bool>(kb_state_id)).unwrap_or(false);
    let wants_kb = ui.egui_wants_keyboard_input();
    let pointer_busy = ui.input(|i| {
        i.pointer.any_down() || i.pointer.any_pressed() || i.pointer.any_released()
    });
    let kb_open = if was_kb_open {
        wants_kb || pointer_busy
    } else {
        wants_kb && !pointer_busy
    };
    ui.ctx().data_mut(|d| d.insert_temp(kb_state_id, kb_open));

    let available_h = ui.available_height();
    let top_inset = if !has_system_insets {
        44.0_f32.min((available_h * 0.25).max(0.0))
    } else {
        0.0
    };

    let nav_inset = if !has_system_insets {
        48.0_f32.min((available_h * 0.25).max(0.0))
    } else {
        0.0
    };

    let bottom_inset = if kb_open && !os_resized_for_kb {
        let est_kb = if vp.height() >= vp.width() {
            (vp.height() * 0.46).clamp(320.0, 425.0)
        } else {
            (vp.height() * 0.52).clamp(180.0, 260.0)
        };
        (est_kb - already_bottom)
            .max(nav_inset)
            .min((available_h - top_inset - 120.0).max(nav_inset))
    } else {
        nav_inset
    };

    let inset_frame = egui::Frame::new().fill(ui.style().visuals.panel_fill);

    if top_inset > 0.0 {
        egui::Panel::top("mobile_status_bar_inset")
            .resizable(false)
            .exact_size(top_inset)
            .show_separator_line(false)
            .frame(inset_frame)
            .show(ui, |ui| {
                ui.set_height(top_inset);
            });
    }

    if bottom_inset > 0.0 {
        egui::Panel::bottom("mobile_nav_bar_inset")
            .resizable(false)
            .exact_size(bottom_inset)
            .show_separator_line(false)
            .frame(inset_frame)
            .show(ui, |ui| {
                ui.set_height(bottom_inset);
            });
    }

    kb_open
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
                            let code_resp = ui.text_edit_singleline(&mut self.friend_code_input);
                            let add_btn = ui.button("Add");
                            let submit = add_btn.clicked()
                                || (code_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                            if submit {
                                let code = self.friend_code_input.trim().to_string();
                                if code.is_empty() {
                                    if add_btn.clicked() {
                                        *self.friend_error.lock().unwrap() = Some("Enter friend code".to_string());
                                    }
                                } else if let Some(client) = &mut self.client {
                                    *self.friend_error.lock().unwrap() = None;
                                    match client.send_friend_request(code) {
                                        Ok(()) => self.friend_code_input.clear(),
                                        Err(e) => {
                                            *self.friend_error.lock().unwrap() = Some(format!("Connection error: {}", e));
                                        }
                                    }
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
                                ui.push_id(&req.uuid, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(format!("{} (@{})", req.nickname, req.tag));
                                        if ui.button("Accept").clicked() {
                                            if let Some(client) = &mut self.client {
                                                *self.friend_error.lock().unwrap() = None;
                                                if let Err(e) = client.accept_friend_request(req.uuid.clone()) {
                                                    *self.friend_error.lock().unwrap() = Some(format!("Connection error: {}", e));
                                                }
                                            }
                                        }
                                        if ui.button("Decline").clicked() {
                                            if let Some(client) = &mut self.client {
                                                *self.friend_error.lock().unwrap() = None;
                                                if let Err(e) = client.remove_contact(req.uuid.clone()) {
                                                    *self.friend_error.lock().unwrap() = Some(format!("Connection error: {}", e));
                                                }
                                            }
                                        }
                                    });
                                });
                            }
                            ui.separator();
                        }

                        ui.heading("My Friends");
                        let contacts = self.contacts.lock().unwrap().clone();
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for friend in contacts {
                                ui.push_id(&friend.uuid, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(format!("{} (@{})", friend.nickname, friend.tag));
                                        if ui.button("Remove").clicked() {
                                            if let Some(client) = &mut self.client {
                                                *self.friend_error.lock().unwrap() = None;
                                                if let Err(e) = client.remove_contact(friend.uuid.clone()) {
                                                    *self.friend_error.lock().unwrap() = Some(format!("Connection error: {}", e));
                                                }
                                            }
                                        }
                                    });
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
                                                self.chats.lock().unwrap().entry(peer.uuid.clone()).or_default().push(ChatItem::Sticker {sender: "[You]".to_string(), code: save_path});
                                                self.show_stickers = false;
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
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let file_button = ui.button("+");
                            if file_button.clicked() {
                                if let (Some(client), Some(peer)) = (&mut self.client, &self.selected_peer) {
                                    #[cfg(not(target_os = "android"))]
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
                                            #[cfg(not(target_os = "android"))]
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

    fn show_auth_login_screen_mobile(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 12.0);
            ui.spacing_mut().button_padding = egui::vec2(16.0, 10.0);

            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Login");
                ui.add_space(6.0);

                let addr_label = ui.label("Address:");
                ui.add_sized(
                    [ui.available_width(), 40.0],
                    egui::TextEdit::singleline(&mut self.login_address),
                )
                .labelled_by(addr_label.id);

                let tag_label = ui.label("Tag:");
                ui.add_sized(
                    [ui.available_width(), 40.0],
                    egui::TextEdit::singleline(&mut self.login_tag),
                )
                .labelled_by(tag_label.id);

                let pass_label = ui.label("Password:");
                ui.add_sized(
                    [ui.available_width(), 40.0],
                    egui::TextEdit::singleline(&mut self.login_password),
                )
                .labelled_by(pass_label.id);

                ui.add_space(6.0);
                let login_button =
                    ui.add_sized([ui.available_width(), 44.0], egui::Button::new("Log in"));
                let register_button =
                    ui.add_sized([ui.available_width(), 44.0], egui::Button::new("Register"));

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
                        let _ =
                            client.send_login(self.login_tag.clone(), self.login_password.clone());
                        self.client = Some(client);
                    } else {
                        *self.auth_error.lock().unwrap() =
                            Some("Cannot connect to server".to_string());
                    }
                } else if register_button.clicked() {
                    self.screen = AppScreen::Auth_Register;
                }
            });
        });
    }

    fn show_auth_register_screen_mobile(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 12.0);
            ui.spacing_mut().button_padding = egui::vec2(16.0, 10.0);

            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Register");
                ui.add_space(6.0);

                let addr_label = ui.label("Address:");
                ui.add_sized(
                    [ui.available_width(), 40.0],
                    egui::TextEdit::singleline(&mut self.register_address),
                )
                .labelled_by(addr_label.id);

                let tag_label = ui.label("Tag:");
                ui.add_sized(
                    [ui.available_width(), 40.0],
                    egui::TextEdit::singleline(&mut self.register_tag),
                )
                .labelled_by(tag_label.id);

                let nick_label = ui.label("Nickname:");
                ui.add_sized(
                    [ui.available_width(), 40.0],
                    egui::TextEdit::singleline(&mut self.register_nickname),
                )
                .labelled_by(nick_label.id);

                let pass_label = ui.label("Password:");
                ui.add_sized(
                    [ui.available_width(), 40.0],
                    egui::TextEdit::singleline(&mut self.register_password),
                )
                .labelled_by(pass_label.id);

                ui.add_space(6.0);
                let register_button =
                    ui.add_sized([ui.available_width(), 44.0], egui::Button::new("Register"));
                let login_button =
                    ui.add_sized([ui.available_width(), 44.0], egui::Button::new("Log in"));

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
                        let _ = client.send_register(
                            self.register_tag.clone(),
                            self.register_nickname.clone(),
                            self.register_password.clone(),
                        );
                        self.client = Some(client);
                    } else {
                        *self.auth_error.lock().unwrap() =
                            Some("Cannot connect to server".to_string());
                    }
                }
            });
        });
    }

    fn show_chat_screen_mobile(&mut self, ui: &mut egui::Ui) {
        if let Some(peer) = &self.selected_peer {
            let still_friend = self
                .contacts
                .lock()
                .unwrap()
                .iter()
                .any(|u| u.uuid == peer.uuid);
            if !still_friend {
                self.selected_peer = None;
                self.show_stickers = false;
            }
        }

        if self.selected_peer.is_none() {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                ui.spacing_mut().button_padding = egui::vec2(14.0, 10.0);
                ui.spacing_mut().interact_size.y = 42.0;

                let req_count = self.pending_requests.lock().unwrap().len();
                let friends_label = if req_count > 0 {
                    format!("Friends ({})", req_count)
                } else {
                    "Friends".to_string()
                };

                ui.columns(2, |cols| {
                    cols[0].with_layout(egui::Layout::top_down_justified(egui::Align::Center), |ui| {
                        ui.selectable_value(&mut self.sidebar_tab, SidebarTab::Chats, "Chats");
                    });
                    cols[1].with_layout(egui::Layout::top_down_justified(egui::Align::Center), |ui| {
                        ui.selectable_value(
                            &mut self.sidebar_tab,
                            SidebarTab::Friends,
                            friends_label,
                        );
                    });
                });
                ui.separator();

                match self.sidebar_tab {
                    SidebarTab::Chats => {
                        let contacts = self.contacts.lock().unwrap().clone();
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.with_layout(
                                    egui::Layout::top_down_justified(egui::Align::LEFT),
                                    |ui| {
                                        for user in contacts {
                                            let label =
                                                format!("{} (@{})", user.nickname, user.tag);
                                            if ui.selectable_label(false, label).clicked() {
                                                self.selected_peer = Some(user.clone());
                                                if let Some(client) = &mut self.client {
                                                    let _ = client.start_chat_with(user.uuid);
                                                }
                                            }
                                        }
                                    },
                                );
                            });
                    }
                    SidebarTab::Friends => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if let Some(client) = &self.client {
                                    if let Some(code) =
                                        client.my_friend_code.lock().unwrap().as_ref()
                                    {
                                        ui.label(format!("My code: {}", code));
                                    }
                                }

                                ui.horizontal(|ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let add_btn = ui.button("Add");
                                            let code_resp = ui.add_sized(
                                                [ui.available_width().max(60.0), 40.0],
                                                egui::TextEdit::singleline(
                                                    &mut self.friend_code_input,
                                                ),
                                            );
                                            let submit = add_btn.clicked()
                                                || (code_resp.lost_focus()
                                                    && ui.input(|i| {
                                                        i.key_pressed(egui::Key::Enter)
                                                    }));
                                            if submit {
                                                let code =
                                                    self.friend_code_input.trim().to_string();
                                                if code.is_empty() {
                                                    if add_btn.clicked() {
                                                        *self.friend_error.lock().unwrap() = Some(
                                                            "Enter friend code (tap Space/Done on keyboard before Add if text is underlined)".to_string(),
                                                        );
                                                    }
                                                } else if let Some(client) = &mut self.client {
                                                    *self.friend_error.lock().unwrap() = None;
                                                    match client.send_friend_request(code) {
                                                        Ok(()) => {
                                                            self.friend_code_input.clear();
                                                        }
                                                        Err(e) => {
                                                            *self.friend_error.lock().unwrap() =
                                                                Some(format!(
                                                                    "Connection error: {}",
                                                                    e
                                                                ));
                                                        }
                                                    }
                                                }
                                            }
                                        },
                                    );
                                });

                                if let Some(err) = self.friend_error.lock().unwrap().as_ref() {
                                    ui.colored_label(egui::Color32::RED, err);
                                }
                                ui.separator();

                                let pending = self.pending_requests.lock().unwrap().clone();
                                if !pending.is_empty() {
                                    ui.heading("Requests");
                                    for req in pending {
                                        ui.push_id(&req.uuid, |ui| {
                                            ui.label(format!("{} (@{})", req.nickname, req.tag));
                                            ui.horizontal(|ui| {
                                                if ui.button("Accept").clicked() {
                                                    if let Some(client) = &mut self.client {
                                                        *self.friend_error.lock().unwrap() = None;
                                                        if let Err(e) = client
                                                            .accept_friend_request(req.uuid.clone())
                                                        {
                                                            *self.friend_error.lock().unwrap() =
                                                                Some(format!(
                                                                    "Connection error: {}",
                                                                    e
                                                                ));
                                                        }
                                                    }
                                                }
                                                if ui.button("Decline").clicked() {
                                                    if let Some(client) = &mut self.client {
                                                        *self.friend_error.lock().unwrap() = None;
                                                        if let Err(e) =
                                                            client.remove_contact(req.uuid.clone())
                                                        {
                                                            *self.friend_error.lock().unwrap() =
                                                                Some(format!(
                                                                    "Connection error: {}",
                                                                    e
                                                                ));
                                                        }
                                                    }
                                                }
                                            });
                                            ui.add_space(4.0);
                                        });
                                    }
                                    ui.separator();
                                }

                                ui.heading("My Friends");
                                let contacts = self.contacts.lock().unwrap().clone();
                                for friend in contacts {
                                    ui.push_id(&friend.uuid, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(format!(
                                                "{} (@{})",
                                                friend.nickname, friend.tag
                                            ));
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui.button("Remove").clicked() {
                                                        if let Some(client) = &mut self.client {
                                                            *self.friend_error.lock().unwrap() =
                                                                None;
                                                            if let Err(e) = client
                                                                .remove_contact(friend.uuid.clone())
                                                            {
                                                                *self
                                                                    .friend_error
                                                                    .lock()
                                                                    .unwrap() = Some(format!(
                                                                    "Connection error: {}",
                                                                    e
                                                                ));
                                                            }
                                                        }
                                                    }
                                                },
                                            );
                                        });
                                    });
                                }
                            });
                    }
                }
            });
            return;
        }

        #[cfg(target_os = "android")]
        for picked_path in crate::android_bridge::take_picked_files() {
            if let (Some(client), Some(peer)) = (&mut self.client, &self.selected_peer) {
                if let Ok(att) = client.send_file(peer.uuid.clone(), &picked_path) {
                    let save_path = crate::client::save_download_file(&att.file_name, &att.data);
                    self.chats
                        .lock()
                        .unwrap()
                        .entry(peer.uuid.clone())
                        .or_default()
                        .push(ChatItem::Media {
                            sender: "[You]".to_string(),
                            kind: "File".to_string(),
                            file_name: att.file_name,
                            path: save_path,
                        });
                }
            }
            let _ = std::fs::remove_file(&picked_path);
            if let Some(parent) = picked_path.parent() {
                let _ = std::fs::remove_dir(parent);
            }
        }

        egui::Panel::bottom("mobile_chat_input_panel").show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            ui.spacing_mut().button_padding = egui::vec2(12.0, 10.0);
            ui.spacing_mut().interact_size.y = 40.0;

            if self.show_stickers {
                if self.sticker_packs.is_empty() {
                    self.sticker_packs = load_sticker_packs();
                }
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                        if self.sticker_packs.is_empty() {
                            #[cfg(target_os = "android")]
                            ui.label("Put PNG/WEBP images into Download/Lumier/stickers/<pack_name>/");
                            #[cfg(not(target_os = "android"))]
                            ui.label("Put PNG/WEBP images into lumier_stickers/<pack_name>/");
                        }
                        for (pack_name, files) in &self.sticker_packs {
                            ui.strong(pack_name);
                            ui.horizontal_wrapped(|ui| {
                                for path in files {
                                    let img = egui::Image::new(format!("file://{}", path.display()))
                                        .max_size(egui::vec2(60.0, 60.0));
                                    if ui.add(egui::Button::image(img)).clicked() {
                                        if let (Some(client), Some(peer)) =
                                            (&mut self.client, &self.selected_peer)
                                        {
                                            if let Ok(att) =
                                                client.send_sticker(peer.uuid.clone(), path)
                                            {
                                                let save_path = crate::client::save_download_file(
                                                    &att.file_name,
                                                    &att.data,
                                                );
                                                self.chats
                                                    .lock()
                                                    .unwrap()
                                                    .entry(peer.uuid.clone())
                                                    .or_default()
                                                    .push(ChatItem::Sticker {
                                                        sender: "[You]".to_string(),
                                                        code: save_path,
                                                    });
                                                self.show_stickers = false;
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
                let file_button = ui.button("+");
                if file_button.clicked() {
                    if let (Some(client), Some(peer)) = (&mut self.client, &self.selected_peer) {
                        #[cfg(not(target_os = "android"))]
                        if let Some(path) = rfd::FileDialog::new().pick_file() {
                            if let Ok(att) = client.send_file(peer.uuid.clone(), &path) {
                                let save_path =
                                    crate::client::save_download_file(&att.file_name, &att.data);
                                self.chats
                                    .lock()
                                    .unwrap()
                                    .entry(peer.uuid.clone())
                                    .or_default()
                                    .push(ChatItem::Media {
                                        sender: "[You]".to_string(),
                                        kind: "File".to_string(),
                                        file_name: att.file_name,
                                        path: save_path,
                                    });
                            }
                        }
                        #[cfg(target_os = "android")]
                        {
                            let _ = client;
                            let _ = peer;
                            crate::android_bridge::open_file_picker(ui.ctx().clone());
                        }
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let send_button = ui.button("Send");
                    let sticker_button = ui.button(":D");
                    if sticker_button.clicked() {
                        self.show_stickers = !self.show_stickers;
                        #[cfg(target_os = "android")]
                        if self.show_stickers {
                            crate::android_bridge::ensure_storage_permissions();
                            crate::android_bridge::ensure_folders();
                            self.sticker_packs = load_sticker_packs();
                        }
                    }
                    ui.add_sized(
                        [ui.available_width().max(40.0), 40.0],
                        egui::TextEdit::singleline(&mut self.input_text),
                    );
                    if send_button.clicked() && !self.input_text.trim().is_empty() {
                        if let (Some(client), Some(peer)) =
                            (&mut self.client, &self.selected_peer)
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

        let mut go_back = false;
        egui::CentralPanel::default().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
            ui.spacing_mut().button_padding = egui::vec2(12.0, 8.0);

            if let Some(peer) = &self.selected_peer {
                ui.horizontal(|ui| {
                    if ui
                        .add_sized([68.0, 38.0], egui::Button::new("<- Back"))
                        .clicked()
                    {
                        go_back = true;
                    }
                    ui.heading(format!("Chat with {}", peer.nickname));
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if let Some(list) = self.chats.lock().unwrap().get(&peer.uuid) {
                            for msg in list.iter() {
                                match msg {
                                    ChatItem::Text(text) => {
                                        ui.label(text);
                                    }
                                    ChatItem::Sticker { sender, code } => {
                                        ui.horizontal(|ui| {
                                            ui.label(format!("{}:", sender));
                                            ui.add(
                                                egui::Image::new(format!("file://{}", code))
                                                    .max_size(egui::vec2(128.0, 128.0)),
                                            );
                                        });
                                    }
                                    ChatItem::Media {
                                        sender,
                                        kind,
                                        file_name,
                                        path,
                                    } => {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(format!(
                                                "{} [{}]: {}",
                                                sender, kind, file_name
                                            ));
                                            #[cfg(not(target_os = "android"))]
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

        if go_back {
            self.selected_peer = None;
            self.show_stickers = false;
        }
    }
}

fn scan_sticker_dir(dir: &std::path::Path, packs: &mut Vec<(String, Vec<std::path::PathBuf>)>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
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
}

fn load_sticker_packs() -> Vec<(String, Vec<std::path::PathBuf>)> {
    let mut packs = Vec::new();
    #[cfg(target_os = "android")]
    {
        let base = crate::android_bridge::lumier_dir();
        let stickers_path = std::path::PathBuf::from(&base).join("stickers");
        scan_sticker_dir(&stickers_path, &mut packs);
        if packs.is_empty() {
            let alt_path = std::path::PathBuf::from(&base).join("lumier_stickers");
            scan_sticker_dir(&alt_path, &mut packs);
        }
        return packs;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = std::fs::create_dir_all("lumier_stickers");
        scan_sticker_dir(std::path::Path::new("lumier_stickers"), &mut packs);
        packs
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
        let mobile = is_mobile_ui(ui);
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let kb_open = if mobile {
            apply_mobile_safe_area(ui)
        } else {
            false
        };
        match self.screen {
            AppScreen::Auth_Login => {
                if mobile {
                    self.show_auth_login_screen_mobile(ui);
                } else {
                    self.show_auth_login_screen(ui);
                }
            }
            AppScreen::Auth_Register => {
                if mobile {
                    self.show_auth_register_screen_mobile(ui);
                } else {
                    self.show_auth_register_screen(ui);
                }
            }
            AppScreen::Chat => {
                if mobile {
                    self.show_chat_screen_mobile(ui);
                } else {
                    self.show_chat_screen(ui);
                }
            }
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if mobile && kb_open != ui.egui_wants_keyboard_input() {
            ui.ctx().request_repaint();
        }
    }
}
