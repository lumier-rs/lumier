use core::crypto::CryptoKeys;
use eframe::egui;
use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::collections::HashMap;

use core::protocol::{Message, MessageType, Packet, UserInfo};

pub struct ChatClient {
    pub my_uuid: Arc<Mutex<Option<String>>>,
    pub nickname: Arc<Mutex<String>>,
    write_stream: Arc<Mutex<TcpStream>>,
    read_stream: TcpStream,
    keys: Arc<CryptoKeys>,
    shared_keys: Arc<Mutex<HashMap<String, [u8; 32]>>>,
    pub my_friend_code: Arc<Mutex<Option<String>>>,
    peers_path: String,
}

#[derive(Clone, Debug)]
pub enum ChatItem {
    Text(String),
    Sticker {sender: String, code: String},
    Media {sender: String, kind: String, file_name: String, path: String},
}

pub fn save_download_file(file_name: &str, data: &[u8]) -> String {
    #[cfg(target_os = "android")]
    {
        if let Some(public_path) = crate::android_bridge::save_to_downloads(file_name, data) {
            return public_path;
        }
    }
    let _ = std::fs::create_dir_all("lumier_downloads");
    let safe_name = std::path::Path::new(file_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file.bin");
    let save_path = format!("lumier_downloads/{}", safe_name);
    let _ = std::fs::write(&save_path, data);
    save_path
}

fn decode_chat_item(msg: &Message, key: &[u8; 32], sender: &str) -> ChatItem {
    match msg.message_type {
        MessageType::Text => match core::crypto::decrypt(&msg.message, key) {
            Ok(text) => ChatItem::Text(format!("{}: {}", sender, text)),
            Err(_) => ChatItem::Text("[System]: Failed to decrypt message".to_string()),
        },
        MessageType::Sticker => match core::crypto::decrypt_bytes(&msg.message, key) {
            Ok(raw) => match serde_json::from_slice::<core::protocol::Attachment>(&raw) {
                Ok(att) => {
                    let save_path = save_download_file(&att.file_name, &att.data);
                    ChatItem::Sticker { sender: sender.to_string(), code: save_path }
                }
                Err(_) => ChatItem::Text("[System]: Corrupted sticker".to_string()),
            },
            Err(_) => ChatItem::Text("[System]: Failed to decrypt sticker".to_string()),
        },
        MessageType::Image | MessageType::Video | MessageType::File => {
            match core::crypto::decrypt_bytes(&msg.message, key) {
                Ok(raw) => match serde_json::from_slice::<core::protocol::Attachment>(&raw) {
                    Ok(att) => {
                        let save_path = save_download_file(&att.file_name, &att.data);
                        ChatItem::Media {
                            sender: sender.to_string(),
                            kind: format!("{:?}", msg.message_type),
                            file_name: att.file_name,
                            path: save_path,
                        }
                    }
                    Err(_) => ChatItem::Text("[System]: Corrupted attachment".to_string()),
                },
                Err(_) => ChatItem::Text("[System]: Failed to decrypt file".to_string()),
            }
        }
        _ => ChatItem::Text(format!("{}: [Unsupported media]", sender)),
    }
}

impl ChatClient {
    pub fn connect(nickname: String, address: String) -> std::io::Result<Self> {

        let stream = TcpStream::connect(&address)?;
        let read_stream = stream.try_clone()?;
        let _ = std::fs::create_dir_all("lumier_keys");
        let key_path = format!("lumier_keys/{}.key", nickname.trim().trim_start_matches('@').to_lowercase());
        let peers_path = format!("lumier_keys/{}_peers.json", nickname.trim().trim_start_matches('@').to_lowercase());
        let keys = Arc::new(CryptoKeys::load_or_create(std::path::Path::new(&key_path)));
        let initial_peers = std::fs::read_to_string(&peers_path).ok().and_then(|s| serde_json::from_str::<HashMap<String, [u8; 32]>>(&s).ok()).unwrap_or_default();
        println!("Client is connecting to {}", address);
        Ok(Self {
            my_uuid: Arc::new(Mutex::new(None)),
            nickname: Arc::new(Mutex::new(nickname)),
            write_stream: Arc::new(Mutex::new(stream)),
            read_stream,
            keys,
            shared_keys: Arc::new(Mutex::new(initial_peers)),
            my_friend_code: Arc::new(Mutex::new(None)),
            peers_path,
        })
    }

    fn send_packet(&self, packet: &Packet) -> std::io::Result<()> {
        let bytes = packet.pack_as_bytes().map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
        let mut stream = self.write_stream.lock().unwrap();
        stream.write_all(&bytes)?;
        stream.flush()
    }

    pub fn start_listening(&self, contacts: Arc<Mutex<Vec<UserInfo>>>, pending_requests: Arc<Mutex<Vec<UserInfo>>>, friend_error: Arc<Mutex<Option<String>>>, chats: Arc<Mutex<HashMap<String, Vec<ChatItem>>>>, auth_error: Arc<Mutex<Option<String>>>, ctx: egui::Context) -> std::io::Result<()> {
        let read_stream = self.read_stream.try_clone()?;
        let mut reader = BufReader::new(read_stream);
        let write_stream = Arc::clone(&self.write_stream);
        let mut line = String::new();
        let keys = Arc::clone(&self.keys);
        let shared_keys = Arc::clone(&self.shared_keys);
        let my_uuid = Arc::clone(&self.my_uuid);
        let nickname_clone = self.nickname.clone();
        let my_friend_code = Arc::clone(&self.my_friend_code);
        let peers_path = self.peers_path.clone();
        std::thread::spawn(move || {
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        if my_uuid.lock().unwrap().is_some() {
                            *friend_error.lock().unwrap() = Some("Disconnected from server".to_string());
                            ctx.request_repaint();
                        }
                        break;
                    }
                    Ok(n) => {
                        if let Ok(packet) = Packet::unpack_from_bytes(line.trim().as_bytes()) {
                            match packet {
                                Packet::Handshake {
                                    nickname: peer_nickname,
                                    public_key,
                                    from_uuid,
                                    to_uuid,
                                    is_reply,
                                } => {
                                    let secret = keys.derive_shared_key(public_key);
                                    shared_keys.lock().unwrap().insert(from_uuid.clone(), secret);
                                    if let Ok(guard) = shared_keys.lock() {
                                        if let Ok(json) = serde_json::to_string(&*guard) {
                                            let _ = std::fs::write(&peers_path, json);
                                        }
                                    }
                                    if let Ok(hist_bytes) = Packet::GetHistory(from_uuid.clone()).pack_as_bytes() {
                                        let mut stream = write_stream.lock().unwrap();
                                        let _ = stream.write_all(&hist_bytes);
                                        let _ = stream.flush();
                                    }
                                    if !is_reply {
                                        if let Some(my_id) = my_uuid.lock().unwrap().clone() {
                                            let reply = Packet::Handshake {
                                                nickname: nickname_clone.lock().unwrap().clone(),
                                                public_key: keys.public_bytes(),
                                                from_uuid: my_id,
                                                to_uuid: from_uuid.clone(),
                                                is_reply: true,
                                            };
                                            if let Ok(bytes) = reply.pack_as_bytes() {
                                                if let Ok(hist_bytes) = Packet::GetHistory(from_uuid.clone()).pack_as_bytes() {
                                                    let mut stream = write_stream.lock().unwrap();
                                                    let _ = stream.write_all(&bytes);
                                                    let _ = stream.flush();
                                                }
                                            }
                                        }
                                    }
                                },
                                Packet::Chat(msg) => {
                                    let key_opt = shared_keys.lock().unwrap().get(&msg.from_uuid).copied();
                                    let item = match key_opt {
                                        Some(key) => decode_chat_item(&msg, &key, &format!("[{}]", msg.nickname)),
                                        None => ChatItem::Text("[System]: No encryption key yet".to_string()),
                                    };
                                    chats.lock().unwrap().entry(msg.from_uuid).or_default().push(item);
                                },
                                Packet::AuthSuccess { uuid, nickname, friend_code, ..} => {
                                    *my_uuid.lock().unwrap() = Some(uuid);
                                    *nickname_clone.lock().unwrap() = nickname;
                                    *my_friend_code.lock().unwrap() = Some(friend_code);
                                },
                                Packet::AuthError(err) => {
                                    *auth_error.lock().unwrap() = Some(err);
                                },
                                Packet::ContactList(list) => {
                                    *contacts.lock().unwrap() = list;
                                },
                                Packet::PendingRequests(list) => {
                                    *pending_requests.lock().unwrap() = list;
                                },
                                Packet::FriendError(err) => {
                                    *friend_error.lock().unwrap() = Some(err);
                                },
                                Packet::History { peer_uuid, messages } => {
                                    let key_opt = shared_keys.lock().unwrap().get(&peer_uuid).copied();
                                    let my_id = my_uuid.lock().unwrap().clone().unwrap_or_default();
                                    let peer_name = contacts.lock().unwrap().iter().find(|u| u.uuid == peer_uuid).map(|u| u.nickname.clone()).unwrap_or_else(|| "Peer".to_string());
                                    let mut decrypted_list = Vec::new();
                                    for msg in messages {
                                        let sender = if msg.from_uuid == my_id {
                                            "[You]"
                                        } else {
                                            &peer_name
                                        };
                                        let item = match key_opt {
                                            Some(key) => decode_chat_item(&msg, &key, sender),
                                            None => ChatItem::Text("[System]: Waiting for peer key to decrypt history...".to_string()),
                                        };
                                        decrypted_list.push(item);
                                    }
                                    chats.lock().unwrap().insert(peer_uuid, decrypted_list);
                                },
                                _ => {},
                            }
                            ctx.request_repaint();
                        }
                    }
                    Err(e) => {
                        if my_uuid.lock().unwrap().is_some() {
                            *friend_error.lock().unwrap() = Some(format!("Connection lost: {}", e));
                            ctx.request_repaint();
                        }
                        break;
                    }
                }
            }
        });
        Ok(())
    }

    pub fn send_message(&mut self, to_uuid: String, text: String) -> std::io::Result<()> {
        let my_id = self.my_uuid.lock().unwrap().clone().ok_or_else(|| Error::new(ErrorKind::NotConnected, "Not authenticated"))?;
        let key_opt = self.shared_keys.lock().unwrap().get(&to_uuid).copied();
        if let Some(key) = key_opt {
            let encrypted = core::crypto::encrypt(text.trim(), &key).map_err(|_| Error::new(ErrorKind::Other, "Encrypt error"))?;
            let msg = Message::new(encrypted, self.nickname.lock().unwrap().clone(), my_id, to_uuid, MessageType::Text);
            self.send_packet(&Packet::Chat(msg))
        } else {
            Err(Error::new(ErrorKind::NotConnected, "No peer key yet"))
        }
    }

    pub fn send_login(&mut self, tag: String, password: String) -> std::io::Result<()> {
        self.send_packet(&Packet::Login {tag, password})
    }

    pub fn send_register(&mut self, tag: String, nickname: String, password: String) -> std::io::Result<()> {
        self.send_packet(&Packet::Register { tag, nickname, password })
    }

    pub fn start_chat_with(&mut self, peer_uuid: String) -> std::io::Result<()> {
        if let Some(my_id) = self.my_uuid.lock().unwrap().clone() {
            self.send_packet(&Packet::Handshake {
                nickname: self.nickname.lock().unwrap().clone(),
                public_key: self.keys.public_bytes(),
                from_uuid: my_id,
                to_uuid: peer_uuid.clone(),
                is_reply: false,
            })?;
            self.send_packet(&Packet::GetHistory(peer_uuid))?;
        }
        Ok(())
    }

    pub fn send_friend_request(&mut self, code: String) -> std::io::Result<()> {
        self.send_packet(&Packet::SendFriendRequest(code))
    }

    pub fn accept_friend_request(&mut self, requester_uuid: String) -> std::io::Result<()> {
        self.send_packet(&Packet::AcceptFriendRequest(requester_uuid))
    }

    pub fn remove_contact(&mut self, other_uuid: String) -> std::io::Result<()> {
        self.send_packet(&Packet::RemoveContact((other_uuid)))
    }

    pub fn send_sticker(&mut self, to_uuid: String, path: &std::path::Path) -> std::io::Result<core::protocol::Attachment> {
        let my_id = self.my_uuid.lock().unwrap().clone().ok_or_else(|| Error::new(ErrorKind::NotConnected, "Not authenticated"))?;
        let key = self.shared_keys.lock().unwrap().get(&to_uuid).copied().ok_or_else(|| Error::new(ErrorKind::NotConnected, "No peer key yet"))?;
        let data = std::fs::read(path)?;
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("sticker.png").to_string();
        let attachment = core::protocol::Attachment { file_name, data };
        let raw = serde_json::to_vec(&attachment).map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
        let encrypted = core::crypto::encrypt_bytes(&raw, &key).map_err(|_| Error::new(ErrorKind::Other, "Encrypt error"))?;
        let msg = Message::new(encrypted, self.nickname.lock().unwrap().clone(), my_id, to_uuid, MessageType::Sticker);
        self.send_packet(&Packet::Chat(msg))?;
        Ok(attachment)
    }

    pub fn send_file(&mut self, to_uuid: String, path: &std::path::Path) -> std::io::Result<core::protocol::Attachment> {
        let my_id = self.my_uuid.lock().unwrap().clone().ok_or_else(|| Error::new(ErrorKind::NotConnected, "Not authenticated"))?;
        let key = self.shared_keys.lock().unwrap().get(&to_uuid).copied().ok_or_else(|| Error::new(ErrorKind::NotConnected, "No peer key yet"))?;
        let data = std::fs::read(path)?;
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file.bin").to_string();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let msg_type = match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" => MessageType::Image,
            "mp4" | "mkv" | "avi" | "mov" | "webm" => MessageType::Video,
            _ => MessageType::File,
        };
        let attachment = core::protocol::Attachment { file_name, data };
        let raw = serde_json::to_vec(&attachment).map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
        let encrypted = core::crypto::encrypt_bytes(&raw, &key).map_err(|_| Error::new(ErrorKind::Other, "Encrypt error"))?;
        let msg = Message::new(encrypted, self.nickname.lock().unwrap().clone(), my_id, to_uuid, msg_type);
        self.send_packet(&Packet::Chat(msg))?;
        Ok(attachment)
    }
}
