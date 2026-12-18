mod db;

use core::protocol::{Message, MessageType, Packet, UserInfo};
use db::Database;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);

struct ActiveClient {
    conn_id: u64,
    tag: String,
    stream: TcpStream,
}
type ClientsMap = Arc<Mutex<HashMap<String, ActiveClient>>>;

fn main() {
    let _ = dotenvy::dotenv();
    let db_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://lumier:lumier@localhost:5432/lumier".to_string());
    let server_addr = std::env::var("SERVER_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
    let db = Arc::new(Mutex::new(Database::connect(&db_url).expect("DB failed")));
    let listener = TcpListener::bind(&server_addr).expect("Unable to bind an address");
    let clients: ClientsMap = Arc::new(Mutex::new(HashMap::new()));
    println!("Server is listening on 127.0.0.1:8080");

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                println!("Connection is successful!");
                let clients_clone = Arc::clone(&clients);
                let db_clone = Arc::clone(&db);
                std::thread::spawn(move || handle_client(stream, clients_clone, db_clone));
            }
            Err(e) => {
                eprintln!("Unable to connect: {}", e)
            }
        }
    }
}

fn handle_client(stream: TcpStream, clients: ClientsMap, db: Arc<Mutex<Database>>) {
    let conn_id = NEXT_CONN_ID.fetch_add(1, Ordering::Relaxed);
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let mut current_uuid: Option<String> = None;
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => {
                match Packet::unpack_from_bytes(line.trim().as_bytes()) {
                    Ok(packet) => {
                        match packet {
                            Packet::Register {tag, nickname, password } => {
                                let register = db.lock().unwrap().register_user(&tag, &nickname, &password);
                                match register {
                                    Ok((uuid, friend_code)) => {
                                        let uuid_str = uuid.to_string();
                                        current_uuid = Some(uuid_str.clone());
                                        let packet = Packet::AuthSuccess {
                                            uuid: uuid_str.clone(),
                                            tag: tag.clone(),
                                            nickname: nickname.clone(),
                                            friend_code,
                                        };
                                        let bytes = packet.pack_as_bytes().unwrap();
                                        let _ = reader.get_mut().write_all(&bytes);
                                        let _ = reader.get_mut().flush();
                                        if let Ok(stream_clone) = reader.get_ref().try_clone() {
                                            clients.lock().unwrap().insert(
                                                uuid_str,
                                                ActiveClient {
                                                    conn_id,
                                                    tag,
                                                    stream: stream_clone,
                                                },
                                            );
                                        }
                                        send_friends_state(uuid, &clients, &db);
                                    }
                                    Err(err_msg) => {
                                        let packet = Packet::AuthError(err_msg);
                                        let bytes = packet.pack_as_bytes().unwrap();
                                        let _ = reader.get_mut().write_all(&bytes);
                                        let _ = reader.get_mut().flush();
                                    }
                                }
                            },
                            Packet::Login { tag, password } => {
                                let login = db.lock().unwrap().login_user(&tag, &password);
                                match login {
                                    Ok((uuid, nickname, friend_code)) => {
                                        let uuid_str = uuid.to_string();
                                        current_uuid = Some(uuid_str.clone());
                                        let packet = Packet::AuthSuccess {
                                            uuid: uuid_str.clone(),
                                            tag: tag.clone(),
                                            nickname: nickname.clone(),
                                            friend_code,
                                        };
                                        let bytes = packet.pack_as_bytes().unwrap();
                                        let _ = reader.get_mut().write_all(&bytes);
                                        let _ = reader.get_mut().flush();
                                        if let Ok(stream_clone) = reader.get_ref().try_clone() {
                                            clients.lock().unwrap().insert(
                                                uuid_str,
                                                ActiveClient {
                                                    conn_id,
                                                    tag: tag.clone(),
                                                    stream: stream_clone,
                                                },
                                            );
                                        }
                                        send_friends_state(uuid, &clients, &db);
                                    }
                                    Err(err_msg) => {
                                        let packet = Packet::AuthError(err_msg);
                                        let bytes = packet.pack_as_bytes().unwrap();
                                        let _ = reader.get_mut().write_all(&bytes);
                                        let _ = reader.get_mut().flush();
                                    }
                                }
                            },
                            Packet::Handshake { ref to_uuid, .. } => {
                                if let Ok(mut map) = clients.lock() {
                                    if let Some(target) = map.get_mut(to_uuid) {
                                        let _ = target.stream.write_all(line.as_bytes());
                                        let _ = target.stream.flush();
                                    }
                                }
                            },
                            Packet::Chat(ref msg) => {
                                if let (Ok(from), Ok(to)) = (
                                    uuid::Uuid::parse_str(&msg.from_uuid),
                                    uuid::Uuid::parse_str(&msg.to_uuid),
                                ) {
                                    let _ = db.lock().unwrap().save_message(
                                        from,
                                        to,
                                        &msg.message,
                                        msg.timestamp as i64,
                                        &format!("{:?}", msg.message_type),
                                    );
                                    if let Ok(mut map) = clients.lock() {
                                        if let Some(target) = map.get_mut(&msg.to_uuid) {
                                            let _ = target.stream.write_all(line.as_bytes());
                                            let _ = target.stream.flush();
                                        }
                                    }
                                }
                            },
                            Packet::SendFriendRequest(code) => {
                                if let Some(ref uid_str) = current_uuid {
                                    if let Ok(my_uuid) = uuid::Uuid::parse_str(uid_str) {
                                        let res = db.lock().unwrap().send_friend_request(my_uuid, &code);
                                        match res {
                                            Ok(friend_uuid) => {
                                                println!("Friend request: {} -> {}", my_uuid, friend_uuid);
                                                send_friends_state(friend_uuid, &clients, &db);
                                                send_friends_state(my_uuid, &clients, &db);

                                            },
                                            Err(err_msg) => {
                                                eprintln!("Friend request error ({} | code='{}'): {}", my_uuid, code, err_msg);
                                                let bytes = Packet::FriendError(err_msg).pack_as_bytes().unwrap();
                                                let _ = reader.get_mut().write_all(&bytes);
                                                let _ = reader.get_mut().flush();
                                            }
                                        }
                                    }
                                }
                            },
                            Packet::AcceptFriendRequest(req_uuid_str) => {
                                if let Some(ref uid_str) = current_uuid {
                                    if let (Ok(my_uuid), Ok(req_uuid)) = (
                                        uuid::Uuid::parse_str(uid_str),
                                        uuid::Uuid::parse_str(&req_uuid_str),
                                    ) {
                                        if let Err(e) = db.lock().unwrap().accept_friend_request(my_uuid, req_uuid) {
                                            eprintln!("AcceptFriendRequest DB error: {}", e);
                                        }
                                        send_friends_state(my_uuid, &clients, &db);
                                        send_friends_state(req_uuid, &clients, &db);
                                    }
                                }
                            },
                            Packet::RemoveContact(other_uuid_str) => {
                                if let Some(ref uid_str) = current_uuid {
                                    if let (Ok(my_uuid), Ok(other_uuid)) = (
                                        uuid::Uuid::parse_str(uid_str),
                                        uuid::Uuid::parse_str(&other_uuid_str),
                                    ) {
                                        if let Err(e) = db.lock().unwrap().remove_contact(my_uuid, other_uuid) {
                                            eprintln!("RemoveContact DB error: {}", e);
                                        }
                                        send_friends_state(my_uuid, &clients, &db);
                                        send_friends_state(other_uuid, &clients, &db);
                                    }
                                }
                            },
                            Packet::GetHistory(peer_uuid_str) => {
                                if let Some(ref uid_str) = current_uuid {
                                    if let (Ok(my_uuid), Ok(peer_uuid)) = (
                                        uuid::Uuid::parse_str(uid_str),
                                        uuid::Uuid::parse_str(&peer_uuid_str),
                                    ) {
                                        let rows = db.lock().unwrap().get_messages(my_uuid, peer_uuid).unwrap_or_default();
                                        let messages: Vec<Message> = rows.into_iter().map(|(from, to, ciphertext,ts, m_type)| {
                                            let message_type = match m_type.as_str() {
                                                "Image" => MessageType::Image,
                                                "Audio" => MessageType::Audio,
                                                "Video" => MessageType::Video,
                                                "Sticker" => MessageType::Sticker,
                                                "File" => MessageType::File,
                                                _ => MessageType::Text,
                                            };
                                            Message{
                                                message: ciphertext,
                                                nickname: String::new(),
                                                from_uuid: from.to_string(),
                                                to_uuid: to.to_string(),
                                                timestamp: ts as u64,
                                                message_type,
                                            }
                                        }).collect();
                                        let bytes = Packet::History { peer_uuid: peer_uuid_str, messages }.pack_as_bytes().unwrap();
                                        let _ = reader.get_mut().write_all(&bytes);
                                        let _ = reader.get_mut().flush();
                                    }
                                }
                            }
                            _ => {},
                        }
                    },
                    Err(e) => {
                        eprintln!("Unpack error: {} | raw: {}", e, line.trim());
                    },
                }
            }
            Err(_) => break,
        }
    }
    if let Some(uid) = current_uuid {
        let mut map = clients.lock().unwrap();
        if map.get(&uid).map(|c| c.conn_id) == Some(conn_id) {
            map.remove(&uid);
        }
    }
}

fn send_friends_state(user_uuid: uuid::Uuid, clients: &ClientsMap, db: &Arc<Mutex<Database>>) {
    let contacts = db.lock().unwrap().get_contacts(user_uuid).unwrap_or_default();
    let pending = db.lock().unwrap().get_pending_requests(user_uuid).unwrap_or_default();
    let contact_infos: Vec<UserInfo> = contacts.into_iter().map(|(id, tag, nickname)| UserInfo {
            uuid: id.to_string(),
            tag,
            nickname,
        }).collect();
    let pending_infos: Vec<UserInfo> = pending.into_iter().map(|(id, tag, nickname)| UserInfo {
            uuid: id.to_string(),
            tag,
            nickname,
        }).collect();
    let contact_bytes = Packet::ContactList(contact_infos).pack_as_bytes().unwrap();
    let pending_bytes = Packet::PendingRequests(pending_infos).pack_as_bytes().unwrap();
    let uid_str = user_uuid.to_string();
    if let Ok(mut map) = clients.lock() {
        let mut remove_dead = false;
        if let Some(target) = map.get_mut(&uid_str) {
            if let Err(e) = target.stream.write_all(&contact_bytes)
                .and_then(|_| target.stream.write_all(&pending_bytes))
                .and_then(|_| target.stream.flush())
            {
                eprintln!("Failed to send friends_state to {}: {}", uid_str, e);
                remove_dead = true;
            }
        } else {
            eprintln!("User {} is offline, friends_state saved in DB", uid_str);
        }
        if remove_dead {
            map.remove(&uid_str);
        }
    }
}
