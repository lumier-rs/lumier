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
    pub nickname: String,
    stream: TcpStream,
    keys: Arc<CryptoKeys>,
    shared_keys: Arc<Mutex<HashMap<String, [u8; 32]>>>,
}

impl ChatClient {
    pub fn connect(nickname: String, address: String) -> std::io::Result<Self> {
        let stream = TcpStream::connect(&address)?;
        let keys = CryptoKeys::new();
        let shared_keys = Arc::new(Mutex::new(HashMap::new()));
        let my_uuid = Arc::new(Mutex::new(None));
        println!("Client is connecting to {}", address);
        Ok(Self {
            my_uuid,
            nickname,
            stream,
            keys: Arc::new(keys),
            shared_keys,
        })
    }

    pub fn start_listening(&self, online_users: Arc<Mutex<Vec<UserInfo>>>, chats: Arc<Mutex<HashMap<String, Vec<String>>>>, auth_error: Arc<Mutex<Option<String>>>, ctx: egui::Context) -> std::io::Result<()> {
        let read_stream = self.stream.try_clone()?;
        let mut reader = BufReader::new(read_stream);
        let mut line = String::new();
        let keys = Arc::clone(&self.keys);
        let shared_keys = Arc::clone(&self.shared_keys);
        let my_uuid = Arc::clone(&self.my_uuid);
        let nickname_clone = self.nickname.clone();
        std::thread::spawn(move || {
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Ok(packet) = Packet::unpack_from_bytes(line.trim().as_bytes()) {
                            match packet {
                                Packet::Handshake {
                                    nickname: peer_nickname,
                                    public_key,
                                    from_uuid,
                                    to_uuid,
                                } => {
                                    let secret = keys.derive_shared_key(public_key);
                                    let is_new = shared_keys.lock().unwrap().insert(from_uuid.clone(), secret).is_none();
                                    if is_new {
                                        if let Some(my_id) = my_uuid.lock().unwrap().clone() {
                                            let packet = Packet::Handshake {
                                                nickname: nickname_clone.clone(),
                                                public_key: keys.public_bytes(),
                                                from_uuid: my_id,
                                                to_uuid: from_uuid,
                                            };
                                        let bytes = packet.pack_as_bytes().unwrap();
                                        let _ = reader.get_mut().write_all(&bytes);
                                        let _ = reader.get_mut().flush();
                                        }
                                    }
                                },
                                Packet::Chat(msg) => {
                                    let key_opt = shared_keys.lock().unwrap().get(&msg.from_uuid).copied();
                                    let formatted = match key_opt {
                                        Some(key) => match core::crypto::decrypt(&msg.message, &key){
                                            Ok(text) => format!("[{}] : {}", msg.nickname, text),
                                            Err(_) => "[System]: Failed to decrypt message".to_string(),
                                        },
                                        None => "[System]: No encryption key yet".to_string(),
                                    };
                                    chats.lock().unwrap().entry(msg.from_uuid).or_default().push(formatted);
                                },
                                Packet::AuthSuccess { uuid, ..} => {
                                    online_users.lock().unwrap().retain(|u| u.uuid != uuid);
                                    *my_uuid.lock().unwrap() = Some(uuid);
                                },
                                Packet::AuthError(err) => {
                                    *auth_error.lock().unwrap() = Some(err);
                                },
                                Packet::UserList(list) => {
                                    let my_id = my_uuid.lock().unwrap().clone();
                                    *online_users.lock().unwrap() = list.into_iter().filter(|u| Some(&u.uuid) != my_id.as_ref()).collect();
                                },
                                _ => {},
                            }
                            ctx.request_repaint();
                        }
                    }
                    Err(_) => break,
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
            let msg = Message::new(encrypted, self.nickname.clone(), my_id, to_uuid, MessageType::Text);
            let packet = Packet::Chat(msg);
            let bytes = packet.pack_as_bytes().unwrap();
            self.stream.write_all(&bytes)?;
            self.stream.flush()
        } else {
            Err(Error::new(ErrorKind::NotConnected, "No peer key yet"))
        }
    }

    pub fn send_auth(&mut self, is_register: bool, password: String) -> std::io::Result<()> {
        let packet = if is_register {
            Packet::Register {
                nickname: self.nickname.clone(),
                password,
            }
        } else {
            Packet::Login {
                nickname: self.nickname.clone(),
                password,
            }
        };
        let bytes = packet.pack_as_bytes().unwrap();
        let _ = self.stream.write_all(&bytes);
        let _ = self.stream.flush();
        Ok(())
    }

    pub fn start_chat_with(&mut self, peer_uuid: String) -> std::io::Result<()> {
        if !self.shared_keys.lock().unwrap().contains_key(&peer_uuid) {
            if let Some(my_id) = self.my_uuid.lock().unwrap().clone() {
                let packet = Packet::Handshake {
                    nickname: self.nickname.clone(),
                    public_key: self.keys.public_bytes(),
                    from_uuid: my_id,
                    to_uuid: peer_uuid,
                };
                let bytes = packet.pack_as_bytes().unwrap();
                self.stream.write_all(&bytes)?;
                self.stream.flush()?;
            }
        }
        Ok(())
    }
}
