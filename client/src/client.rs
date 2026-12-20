use core::crypto::CryptoKeys;
use core::postcard;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::io::{BufReader, Error, ErrorKind};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::collections::{HashMap, HashSet};

use core::protocol::{Attachment, Message, MessageType, Packet, UserInfo};

pub struct ChatClient {
    pub my_uuid: Arc<Mutex<Option<String>>>,
    pub nickname: Arc<Mutex<String>>,
    write_stream: Arc<Mutex<TcpStream>>,
    read_stream: TcpStream,
    keys: Arc<CryptoKeys>,
    shared_keys: Arc<Mutex<HashMap<String, [u8; 32]>>>,
    pub my_friend_code: Arc<Mutex<Option<String>>>,
    peers_path: String,
    cache_dir: String,
    cache_map: Arc<Mutex<HashMap<String, CachedChat>>>,
    synced_peers: Mutex<HashSet<String>>,
    pending_sent: Arc<Mutex<HashMap<i64, (String, ChatItem)>>>,
    next_temp_id: i64,
}

impl Drop for ChatClient {
    fn drop(&mut self) {
        let _ = self.read_stream.shutdown(std::net::Shutdown::Both);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ChatItem {
    Text(String),
    Sticker {sender: String, code: String},
    Media {sender: String, kind: String, file_name: String, path: String},
}

#[derive(Clone, Serialize, Deserialize)]
struct CachedEntry {
    id: i64,
    item: ChatItem,
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct CachedChat {
    last_id: i64,
    entries: Vec<CachedEntry>,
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

fn load_all_caches(cache_dir: &str) -> HashMap<String, CachedChat> {
    let mut map = HashMap::new();
    if let Ok(entries) = std::fs::read_dir(cache_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("bin") {
                if let Some(peer_uuid) = path.file_stem().and_then(|s| s.to_str()) {
                    if let Ok(bytes) = std::fs::read(&path) {
                        if let Ok(cached) = postcard::from_bytes::<CachedChat>(&bytes) {
                            map.insert(peer_uuid.to_string(), cached);
                        }
                    }
                }
            }
        }
    }
    map
}

fn save_peer_cache(cache_dir: &str, peer_uuid: &str, cache: &CachedChat) {
    let _ = std::fs::create_dir_all(cache_dir);
    if let Ok(bytes) = postcard::to_stdvec(cache) {
        let _ = std::fs::write(format!("{}/{}.bin", cache_dir, peer_uuid), bytes);
    }
}

fn unpack_attachment(raw: &[u8]) -> Option<Attachment> {
    Attachment::unpack_from_bytes(raw).ok().or_else(|| serde_json::from_slice::<Attachment>(raw).ok())
}

fn decode_chat_item(msg: &Message, key: &[u8; 32], sender: &str) -> ChatItem {
    match msg.message_type {
        MessageType::Text => match core::crypto::decrypt(&msg.message, key) {
            Ok(text) => ChatItem::Text(format!("{}: {}", sender, text)),
            Err(_) => ChatItem::Text("[System]: Failed to decrypt message".to_string()),
        },
        MessageType::Sticker => match core::crypto::decrypt_bytes(&msg.message, key) {
            Ok(raw) => match unpack_attachment(&raw) {
                Some(att) => {
                    let save_path = save_download_file(&att.file_name, &att.data);
                    ChatItem::Sticker { sender: sender.to_string(), code: save_path }
                }
                None => ChatItem::Text("[System]: Corrupted sticker".to_string()),
            },
            Err(_) => ChatItem::Text("[System]: Failed to decrypt sticker".to_string()),
        },
        MessageType::Image | MessageType::Video | MessageType::File => {
            match core::crypto::decrypt_bytes(&msg.message, key) {
                Ok(raw) => match unpack_attachment(&raw) {
                    Some(att) => {
                        let save_path = save_download_file(&att.file_name, &att.data);
                        ChatItem::Media {
                            sender: sender.to_string(),
                            kind: format!("{:?}", msg.message_type),
                            file_name: att.file_name,
                            path: save_path,
                        }
                    }
                    None => ChatItem::Text("[System]: Corrupted attachment".to_string()),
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
        let clean_nick = nickname.trim().trim_start_matches('@').to_lowercase();
        let key_path = format!("lumier_keys/{}.key", clean_nick);
        let peers_path = format!("lumier_keys/{}_peers.json", clean_nick);
        let cache_dir = format!("lumier_cache/{}", clean_nick);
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
            cache_dir,
            cache_map: Arc::new(Mutex::new(HashMap::new())),
            synced_peers: Mutex::new(HashSet::new()),
            pending_sent: Arc::new(Mutex::new(HashMap::new())),
            next_temp_id: -1,
        })
    }

    fn send_packet(&self, packet: &Packet) -> std::io::Result<()> {
        write_packet(&self.write_stream, packet)
    }

    fn alloc_temp_id(&mut self) -> i64 {
        let id = self.next_temp_id;
        self.next_temp_id -= 1;
        id
    }

    pub fn start_listening(&self, contacts: Arc<Mutex<Vec<UserInfo>>>, pending_requests: Arc<Mutex<Vec<UserInfo>>>, friend_error: Arc<Mutex<Option<String>>>, chats: Arc<Mutex<HashMap<String, Vec<ChatItem>>>>, auth_error: Arc<Mutex<Option<String>>>, ctx: egui::Context) -> std::io::Result<()> {
        let read_stream = self.read_stream.try_clone()?;
        let mut reader = BufReader::new(read_stream);
        let write_stream = Arc::clone(&self.write_stream);
        let keys = Arc::clone(&self.keys);
        let shared_keys = Arc::clone(&self.shared_keys);
        let my_uuid = Arc::clone(&self.my_uuid);
        let nickname_clone = self.nickname.clone();
        let my_friend_code = Arc::clone(&self.my_friend_code);
        let peers_path = self.peers_path.clone();
        let cache_dir = self.cache_dir.clone();
        let cache_map = Arc::clone(&self.cache_map);
        let pending_sent = Arc::clone(&self.pending_sent);

        std::thread::spawn(move || loop {
            match Packet::read_from(&mut reader) {
                Ok(packet) => {
                    match packet {
                        Packet::Handshake {
                            nickname: _,
                            public_key,
                            from_uuid,
                            to_uuid: _,
                            is_reply,
                        } => {
                            let secret = keys.derive_shared_key(public_key);
                            let key_changed = {
                                let mut guard = shared_keys.lock().unwrap();
                                let changed = guard.get(&from_uuid) != Some(&secret);
                                if changed {
                                    guard.insert(from_uuid.clone(), secret);
                                    if let Ok(json) = serde_json::to_string(&*guard) {
                                        let _ = std::fs::write(&peers_path, json);
                                    }
                                }
                                changed
                            };

                            if key_changed {
                                let after_id = cache_map.lock().unwrap().get(&from_uuid).map(|c| c.last_id).filter(|&id| id > 0);
                                let _ = write_packet(
                                    &write_stream,
                                    &Packet::GetHistory { peer_uuid: from_uuid.clone(), after_id },
                                );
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
                                    let _ = write_packet(&write_stream, &reply);
                                }
                            }
                        }
                        Packet::Chat(msg) => {
                            let key_opt = shared_keys.lock().unwrap().get(&msg.from_uuid).copied();
                            let item = match key_opt {
                                Some(key) => {
                                    decode_chat_item(&msg, &key, &format!("[{}]", msg.nickname))
                                }
                                None => ChatItem::Text("[System]: No encryption key yet".to_string()),
                            };
                            if key_opt.is_some() && msg.id > 0 {
                                let mut cmap = cache_map.lock().unwrap();
                                let cache = cmap.entry(msg.from_uuid.clone()).or_default();
                                if msg.id > cache.last_id {
                                    cache.last_id = msg.id;
                                    cache.entries.push(CachedEntry { id: msg.id, item: item.clone() });
                                    save_peer_cache(&cache_dir, &msg.from_uuid, cache);
                                }
                            }
                            chats.lock().unwrap().entry(msg.from_uuid).or_default().push(item);
                        }
                        Packet::MessageAck {
                            peer_uuid,
                            temp_id,
                            server_id,
                        } => {
                            if let Some((_peer, item)) = pending_sent.lock().unwrap().remove(&temp_id) {
                                let mut cmap = cache_map.lock().unwrap();
                                let cache = cmap.entry(peer_uuid.clone()).or_default();
                                if server_id > cache.last_id {
                                    cache.last_id = server_id;
                                    cache.entries.push(CachedEntry { id: server_id, item });
                                    save_peer_cache(&cache_dir, &peer_uuid, cache);
                                }
                            }
                        }
                        Packet::AuthSuccess {
                            uuid,
                            nickname,
                            friend_code,
                            ..
                        } => {
                            let loaded = load_all_caches(&cache_dir);
                            {
                                let mut chat_guard = chats.lock().unwrap();
                                for (peer_id, cache) in &loaded {
                                    let items = cache.entries.iter().map(|e| e.item.clone()).collect();
                                    chat_guard.insert(peer_id.clone(), items);
                                }
                            }
                            *cache_map.lock().unwrap() = loaded;
                            *my_uuid.lock().unwrap() = Some(uuid);
                            *nickname_clone.lock().unwrap() = nickname;
                            *my_friend_code.lock().unwrap() = Some(friend_code);
                        }
                        Packet::AuthError(err) => {
                            *auth_error.lock().unwrap() = Some(err);
                        }
                        Packet::ContactList(list) => {
                            *contacts.lock().unwrap() = list;
                        }
                        Packet::PendingRequests(list) => {
                            *pending_requests.lock().unwrap() = list;
                        }
                        Packet::FriendError(err) => {
                            *friend_error.lock().unwrap() = Some(err);
                        }
                        Packet::History {
                            peer_uuid,
                            messages,
                        } => {
                            let key_opt = shared_keys.lock().unwrap().get(&peer_uuid).copied();
                            let my_id = my_uuid.lock().unwrap().clone().unwrap_or_default();
                            let peer_name = contacts.lock().unwrap().iter().find(|u| u.uuid == peer_uuid).map(|u| u.nickname.clone()).unwrap_or_else(|| "Peer".to_string());

                            if let Some(key) = key_opt {
                                let mut items: Vec<ChatItem> = {
                                    let mut cmap = cache_map.lock().unwrap();
                                    let cache = cmap.entry(peer_uuid.clone()).or_default();
                                    let mut added = false;
                                    for msg in messages {
                                        if msg.id > cache.last_id {
                                            let sender = if msg.from_uuid == my_id {
                                                "[You]"
                                            } else {
                                                &peer_name
                                            };
                                            let item = decode_chat_item(&msg, &key, sender);
                                            cache.last_id = msg.id;
                                            cache.entries.push(CachedEntry { id: msg.id, item });
                                            added = true;
                                        }
                                    }
                                    if added {
                                        save_peer_cache(&cache_dir, &peer_uuid, cache);
                                    }
                                    cache.entries.iter().map(|e| e.item.clone()).collect()
                                };
                                for (_tid, (p_uuid, item)) in pending_sent.lock().unwrap().iter() {
                                    if p_uuid == &peer_uuid {
                                        items.push(item.clone());
                                    }
                                }
                                chats.lock().unwrap().insert(peer_uuid, items);
                            } else {
                                let mut decrypted_list = Vec::new();
                                for _msg in messages {
                                    decrypted_list.push(ChatItem::Text("[System]: Waiting for peer key to decrypt history...".to_string()));
                                }
                                if !decrypted_list.is_empty() {
                                    chats.lock().unwrap().insert(peer_uuid, decrypted_list);
                                }
                            }
                        }
                        _ => {}
                    }
                    ctx.request_repaint();
                }
                Err(e) if e.kind() == ErrorKind::UnexpectedEof => {
                    if my_uuid.lock().unwrap().is_some() {
                        *friend_error.lock().unwrap() =
                            Some("Disconnected from server".to_string());
                        ctx.request_repaint();
                    }
                    break;
                }
                Err(e) => {
                    if my_uuid.lock().unwrap().is_some() {
                        *friend_error.lock().unwrap() = Some(format!("Connection lost: {}", e));
                        ctx.request_repaint();
                    }
                    break;
                }
            }
        });
        Ok(())
    }

    pub fn send_message(&mut self, to_uuid: String, text: String) -> std::io::Result<()> {
        let my_id = self.my_uuid.lock().unwrap().clone().ok_or_else(|| Error::new(ErrorKind::NotConnected, "Not authenticated"))?;
        let key_opt = self.shared_keys.lock().unwrap().get(&to_uuid).copied();
        if let Some(key) = key_opt {
            let trimmed = text.trim();
            let encrypted = core::crypto::encrypt(trimmed, &key).map_err(|_| Error::new(ErrorKind::Other, "Encrypt error"))?;
            let temp_id = self.alloc_temp_id();
            let mut msg = Message::new(encrypted, self.nickname.lock().unwrap().clone(), my_id, to_uuid.clone(), MessageType::Text);
            msg.id = temp_id;
            self.pending_sent.lock().unwrap().insert(temp_id, (to_uuid, ChatItem::Text(format!("[You]: {}", trimmed))));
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
            let has_key = self.shared_keys.lock().unwrap().contains_key(&peer_uuid);
            if !has_key {
                self.send_packet(&Packet::Handshake {
                    nickname: self.nickname.lock().unwrap().clone(),
                    public_key: self.keys.public_bytes(),
                    from_uuid: my_id,
                    to_uuid: peer_uuid.clone(),
                    is_reply: false,
                })?;
            }

            let need_sync = self.synced_peers.lock().unwrap().insert(peer_uuid.clone());
            if need_sync {
                let after_id = self.cache_map.lock().unwrap().get(&peer_uuid).map(|c| c.last_id).filter(|&id| id > 0);
                self.send_packet(&Packet::GetHistory { peer_uuid, after_id })?;
            }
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
        self.send_packet(&Packet::RemoveContact(other_uuid))
    }

    fn send_attachment(&mut self, to_uuid: String, path: &std::path::Path, msg_type: MessageType, default_name: &str) -> std::io::Result<core::protocol::Attachment> {
        let my_id = self.my_uuid.lock().unwrap().clone().ok_or_else(|| Error::new(ErrorKind::NotConnected, "Not authenticated"))?;
        let key = self.shared_keys.lock().unwrap().get(&to_uuid).copied().ok_or_else(|| Error::new(ErrorKind::NotConnected, "No peer key yet"))?;
        let data = std::fs::read(path)?;
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or(default_name).to_string();
        let attachment = core::protocol::Attachment {
            file_name,
            data,
        };
        let raw = attachment.pack_as_bytes().map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
        let encrypted = core::crypto::encrypt_bytes(&raw, &key).map_err(|_| Error::new(ErrorKind::Other, "Encrypt error"))?;
        let temp_id = self.alloc_temp_id();
        let mut msg = Message::new(encrypted, self.nickname.lock().unwrap().clone(), my_id, to_uuid.clone(), msg_type.clone());
        msg.id = temp_id;

        let save_path = save_download_file(&attachment.file_name, &attachment.data);
        let cached_item = match msg_type {
            MessageType::Sticker => ChatItem::Sticker { sender: "[You]".to_string(), code: save_path },
            _ => ChatItem::Media { sender: "[You]".to_string(), kind: format!("{:?}", msg_type), file_name: attachment.file_name.clone(), path: save_path },
        };
        self.pending_sent.lock().unwrap().insert(temp_id, (to_uuid, cached_item));

        self.send_packet(&Packet::Chat(msg))?;
        Ok(attachment)
    }

    pub fn send_sticker(&mut self, to_uuid: String, path: &std::path::Path) -> std::io::Result<core::protocol::Attachment> {
        self.send_attachment(to_uuid, path, MessageType::Sticker, "sticker.png")
    }

    pub fn send_file(&mut self, to_uuid: String, path: &std::path::Path) -> std::io::Result<core::protocol::Attachment> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let msg_type = match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" => MessageType::Image,
            "mp4" | "mkv" | "avi" | "mov" | "webm" => MessageType::Video,
            _ => MessageType::File,
        };
        self.send_attachment(to_uuid, path, msg_type, "file.bin")
    }
}

fn write_packet(stream: &Mutex<TcpStream>, packet: &Packet) -> std::io::Result<()> {
    let mut guard = stream.lock().unwrap();
    packet.write_to(&mut *guard)
}