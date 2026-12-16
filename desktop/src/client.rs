use core::crypto::CryptoKeys;
use eframe::egui;
use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use core::protocol::{Message, MessageType, Packet};

pub struct ChatClient {
    nickname: String,
    stream: TcpStream,
    keys: Arc<CryptoKeys>,
    shared_key: Arc<Mutex<Option<[u8; 32]>>>,
}

impl ChatClient {
    pub fn connect(nickname: String, address: String) -> std::io::Result<Self> {
        let mut stream = TcpStream::connect(&address)?;
        let keys = CryptoKeys::new();
        let shared_key = Arc::new(Mutex::new(None));
        let packet = Packet::Handshake {
            nickname: nickname.clone(),
            public_key: keys.public_bytes(),
        };
        let bytes = packet.pack_as_bytes().unwrap();
        stream.write_all(&bytes)?;
        stream.flush()?;
        println!("Client is connecting to {}", address);
        Ok(Self {
            nickname,
            stream,
            keys: Arc::new(keys),
            shared_key,
        })
    }

    pub fn start_listening(&self, messages: Arc<Mutex<Vec<String>>>, ctx: egui::Context) -> std::io::Result<()> {
        let read_stream = self.stream.try_clone()?;
        let mut reader = BufReader::new(read_stream);
        let mut line = String::new();
        let keys = Arc::clone(&self.keys);
        let shared_key = Arc::clone(&self.shared_key);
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
                                } => {
                                    let secret = keys.derive_shared_key(public_key);
                                    let mut was_empty = false;
                                    if let Ok(mut guard) = shared_key.lock() {
                                        was_empty = guard.is_none();
                                        *guard = Some(secret);
                                    }
                                    if was_empty {
                                        let packet = Packet::Handshake {
                                            nickname: nickname_clone.clone(),
                                            public_key: keys.public_bytes(),
                                        };
                                        let bytes = packet.pack_as_bytes().unwrap();
                                        let _ = reader.get_mut().write_all(&bytes);
                                        let _ = reader.get_mut().flush();
                                    }
                                }
                                Packet::Chat(msg) => {
                                    let key_opt = if let Ok(guard) = shared_key.lock() {
                                        *guard
                                    } else {
                                        None
                                    };
                                    let formatted = match key_opt {
                                        Some(key) => {
                                            match core::crypto::decrypt(&msg.message, &key) {
                                                Ok(text) => {
                                                    format!("[{}] : {}", msg.nickname, text)
                                                }
                                                Err(_) => "[System]: Failed to decrypt message".to_string(),
                                            }
                                        }
                                        None => "[System]: No encryption key yet".to_string(),
                                    };
                                    if let Ok(mut list) = messages.lock() {
                                        list.push(formatted);
                                    }
                                }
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

    pub fn send_message(&mut self, text: String) -> std::io::Result<()> {
        let key_opt = if let Ok(guard) = self.shared_key.lock() {
            *guard
        } else {
            None
        };
        if let Some(key) = key_opt {
            let encrypted = core::crypto::encrypt(text.trim(), &key).map_err(|_| Error::new(ErrorKind::Other, "Encrypt error"))?;
            let msg = Message::new(encrypted, self.nickname.clone(), MessageType::Text);
            let packet = Packet::Chat(msg);
            let bytes = packet.pack_as_bytes().unwrap();
            self.stream.write_all(&bytes)?;
            self.stream.flush()
        } else {
            Err(Error::new(ErrorKind::NotConnected, "No peer key yet"))
        }
    }
}
