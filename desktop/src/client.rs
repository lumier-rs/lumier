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
}

impl ChatClient {
    pub fn connect(nickname: String, address: String) -> std::io::Result<Self> {
        let stream = TcpStream::connect(&address)?;
        let read_stream = stream.try_clone()?;
        println!("Client is connecting to {}", address);
        Ok(Self {
            my_uuid: Arc::new(Mutex::new(None)),
            nickname: Arc::new(Mutex::new(nickname)),
            write_stream: Arc::new(Mutex::new(stream)),
            read_stream,
            keys: Arc::new(CryptoKeys::new()),
            shared_keys: Arc::new(Mutex::new(HashMap::new())),
            my_friend_code: Arc::new(Mutex::new(None)),
        })
    }

    fn send_packet(&self, packet: &Packet) -> std::io::Result<()> {
        let bytes = packet.pack_as_bytes().map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
        let mut stream = self.write_stream.lock().unwrap();
        stream.write_all(&bytes)?;
        stream.flush()
    }

    pub fn start_listening(&self, contacts: Arc<Mutex<Vec<UserInfo>>>, pending_requests: Arc<Mutex<Vec<UserInfo>>>, friend_error: Arc<Mutex<Option<String>>>, chats: Arc<Mutex<HashMap<String, Vec<String>>>>, auth_error: Arc<Mutex<Option<String>>>, ctx: egui::Context) -> std::io::Result<()> {
        let read_stream = self.read_stream.try_clone()?;
        let mut reader = BufReader::new(read_stream);
        let write_stream = Arc::clone(&self.write_stream);
        let mut line = String::new();
        let keys = Arc::clone(&self.keys);
        let shared_keys = Arc::clone(&self.shared_keys);
        let my_uuid = Arc::clone(&self.my_uuid);
        let nickname_clone = self.nickname.clone();
        let my_friend_code = Arc::clone(&self.my_friend_code);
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
                                    is_reply,
                                } => {
                                    let secret = keys.derive_shared_key(public_key);
                                    shared_keys.lock().unwrap().insert(from_uuid.clone(), secret);
                                    if !is_reply {
                                        if let Some(my_id) = my_uuid.lock().unwrap().clone() {
                                            let reply = Packet::Handshake {
                                                nickname: nickname_clone.lock().unwrap().clone(),
                                                public_key: keys.public_bytes(),
                                                from_uuid: my_id,
                                                to_uuid: from_uuid,
                                                is_reply: true,
                                            };
                                            if let Ok(bytes) = reply.pack_as_bytes() {
                                                let mut stream = write_stream.lock().unwrap();
                                                let _ = stream.write_all(&bytes);
                                                let _ = stream.flush();
                                            }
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
                                }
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
                to_uuid: peer_uuid,
                is_reply: false,
            })?;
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
}
