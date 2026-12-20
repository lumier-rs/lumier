mod db;

use core::protocol::{Message, MessageType, Packet, UserInfo};
use db::Database;
use std::collections::HashMap;
use std::io::{BufReader, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};
use uuid::Uuid;

static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);

struct ActiveClient {
    conn_id: u64,
    stream: TcpStream,
}
type ClientsMap = Arc<Mutex<HashMap<Uuid, ActiveClient>>>;

fn main() {
    let _ = dotenvy::dotenv();
    let db_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://lumier:lumier@localhost:5432/lumier".to_string());
    let server_addr = std::env::var("SERVER_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
    let db = Arc::new(Mutex::new(Database::connect(&db_url).expect("DB failed")));
    let listener = TcpListener::bind(&server_addr).expect("Unable to bind an address");
    let clients: ClientsMap = Arc::new(Mutex::new(HashMap::new()));
    println!("Server is listening on {}", server_addr);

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
    let mut current_uuid: Option<Uuid> = None;
    loop {
        match Packet::read_frame(&mut reader) {
            Ok(frame) => {
                match Packet::unpack_from_bytes(&frame) {
                    Ok(packet) => {
                        match packet {
                            Packet::Register {tag, nickname, password } => {
                                let register = db.lock().unwrap().register_user(&tag, &nickname, &password);
                                match register {
                                    Ok((uuid, friend_code)) => {
                                        let uuid_str = uuid.to_string();
                                        current_uuid = Some(uuid);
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
                                                uuid,
                                                ActiveClient {
                                                    conn_id,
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
                                        current_uuid = Some(uuid);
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
                                                uuid,
                                                ActiveClient {
                                                    conn_id,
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
                            Packet::Handshake {ref from_uuid, ref to_uuid, .. } => {
                                if let (Some(my_uuid), Ok(from), Ok(to)) = (
                                    current_uuid,
                                    uuid::Uuid::parse_str(from_uuid),
                                    uuid::Uuid::parse_str(to_uuid),
                                ) {
                                    if from == my_uuid {
                                        if let Ok(mut map) = clients.lock() {
                                            if let Some(target) = map.get_mut(&to) {
                                                let _ = Packet::write_frame(&mut target.stream, &frame);
                                            }
                                        }
                                    }
                                }
                            },
                            Packet::Chat(mut msg) => {
                                if let (Some(my_uuid), Ok(from), Ok(to)) = (
                                    current_uuid,
                                    uuid::Uuid::parse_str(&msg.from_uuid),
                                    uuid::Uuid::parse_str(&msg.to_uuid),
                                ) {
                                    if from == my_uuid {
                                        let temp_id = msg.id;
                                        if let Ok(saved_id) = db.lock().unwrap().save_message(
                                            from,
                                            to,
                                            &msg.message,
                                            msg.timestamp as i64,
                                            &format!("{:?}", msg.message_type),
                                        ) {
                                            msg.id = saved_id;
                                            let ack_bytes = Packet::MessageAck {
                                                peer_uuid: msg.to_uuid.clone(),
                                                temp_id,
                                                server_id: saved_id,
                                            }.pack_as_bytes().unwrap();
                                            let _ = reader.get_mut().write_all(&ack_bytes);
                                            let _ = reader.get_mut().flush();
                                            if let Ok(mut map) = clients.lock() {
                                                if let Some(target) = map.get_mut(&to) {
                                                    let _ = Packet::Chat(msg).write_to(&mut target.stream);
                                                }
                                            }
                                        }
                                    }
                                }
                            },
                            Packet::SendFriendRequest(code) => {
                                if let Some(my_uuid) = current_uuid {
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
                            },
                            Packet::AcceptFriendRequest(req_uuid_str) => {
                                if let (Some(my_uuid), Ok(req_uuid)) = (
                                    current_uuid,
                                    uuid::Uuid::parse_str(&req_uuid_str),
                                ) {
                                    if let Err(e) = db.lock().unwrap().accept_friend_request(my_uuid, req_uuid) {
                                        eprintln!("AcceptFriendRequest DB error: {}", e);
                                    }
                                    send_friends_state(my_uuid, &clients, &db);
                                    send_friends_state(req_uuid, &clients, &db);
                                }
                            },
                            Packet::RemoveContact(other_uuid_str) => {
                                if let (Some(my_uuid), Ok(other_uuid)) = (
                                    current_uuid,
                                    uuid::Uuid::parse_str(&other_uuid_str),
                                ) {
                                    if let Err(e) = db.lock().unwrap().remove_contact(my_uuid, other_uuid) {
                                        eprintln!("RemoveContact DB error: {}", e);
                                    }
                                    send_friends_state(my_uuid, &clients, &db);
                                    send_friends_state(other_uuid, &clients, &db);
                                }
                            },
                            Packet::GetHistory { peer_uuid: peer_uuid_str, after_id } => {
                                if let (Some(my_uuid), Ok(peer_uuid)) = (
                                    current_uuid,
                                    uuid::Uuid::parse_str(&peer_uuid_str),
                                ) {
                                    let rows = db.lock().unwrap().get_messages(my_uuid, peer_uuid, after_id).unwrap_or_default();
                                    let messages: Vec<Message> = rows.into_iter().map(|(id, from, to, ciphertext, ts, m_type)| {
                                        let message_type = match m_type.as_str() {
                                            "Image" => MessageType::Image,
                                            "Audio" => MessageType::Audio,
                                            "Video" => MessageType::Video,
                                            "Sticker" => MessageType::Sticker,
                                            "File" => MessageType::File,
                                            "VoiceMessage" => MessageType::VoiceMessage,
                                            _ => MessageType::Text,
                                        };
                                        Message{
                                            id,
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
                            _ => {},
                        }
                    },
                    Err(e) => {
                        eprintln!("Unpack error: {}", e);
                    },
                }
            }
            Err(e) => {
                if e.kind() != ErrorKind::UnexpectedEof {
                    eprintln!("Read frame error: {}", e);
                }
                break;
            }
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
    if let Ok(mut map) = clients.lock() {
        let mut remove_dead = false;
        if let Some(target) = map.get_mut(&user_uuid) {
            if let Err(e) = target.stream.write_all(&contact_bytes)
                .and_then(|_| target.stream.write_all(&pending_bytes))
                .and_then(|_| target.stream.flush())
            {
                eprintln!("Failed to send friends_state to {}: {}", &user_uuid, e);
                remove_dead = true;
            }
        } else {
            eprintln!("User {} is offline, friends_state saved in DB", &user_uuid);
        }
        if remove_dead {
            map.remove(&user_uuid);
        }
    }
}