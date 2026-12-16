mod db;

use std::io::{Read, Write};
use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use core::protocol::{Message, MessageType, Packet, UserInfo};
use db::Database;


struct ActiveClient {
    nickname: String,
    stream: TcpStream,
}
type ClientsMap = Arc<Mutex<HashMap<String, ActiveClient>>>;

fn main() {
    let _ = dotenvy::dotenv();
    let db_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "postgres://lumier:lumier@localhost:5432/lumier".to_string());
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
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let mut current_uuid: Option<String> = None;
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => {
                if let Ok(packet) = Packet::unpack_from_bytes(line.trim().as_bytes()) {
                    match packet {
                        Packet::Register { nickname, password } => {
                            let register = db.lock().unwrap().register_user(&nickname, &password);
                            match register {
                                Ok(uuid) => {
                                    let uuid_str = uuid.to_string();
                                    current_uuid = Some(uuid_str.clone());
                                    let packet = Packet::AuthSuccess { uuid: uuid_str.clone(), nickname: nickname.clone() };
                                    let bytes = packet.pack_as_bytes().unwrap();
                                    let _ = reader.get_mut().write_all(&bytes);
                                    let _ = reader.get_mut().flush();
                                    clients.lock().unwrap().insert(uuid_str, ActiveClient { 
                                        nickname,
                                        stream: reader.get_ref().try_clone().unwrap(),
                                    });
                                    broadcast_user_list(&clients);
                                },
                                Err(err_msg) => {
                                    let packet = Packet::AuthError(err_msg);
                                    let bytes = packet.pack_as_bytes().unwrap();
                                    let _ = reader.get_mut().write_all(&bytes);
                                    let _ = reader.get_mut().flush();
                                }
                            }
                        },
                        Packet::Login { nickname, password } => {
                            let login = db.lock().unwrap().login_user(&nickname, &password);
                            match login {
                                Ok(uuid) => {
                                    let uuid_str = uuid.to_string();
                                    current_uuid = Some(uuid_str.clone());
                                    let packet = Packet::AuthSuccess { uuid: uuid_str.clone(), nickname: nickname.clone() };
                                    let bytes = packet.pack_as_bytes().unwrap();
                                    let _ = reader.get_mut().write_all(&bytes);
                                    let _ = reader.get_mut().flush();
                                    clients.lock().unwrap().insert(uuid_str, ActiveClient { 
                                        nickname,
                                        stream: reader.get_ref().try_clone().unwrap(),
                                    });
                                    broadcast_user_list(&clients);
                                },
                                Err(err_msg) => {
                                    let packet = Packet::AuthError(err_msg);
                                    let bytes = packet.pack_as_bytes().unwrap();
                                    let _ = reader.get_mut().write_all(&bytes);
                                    let _ = reader.get_mut().flush();
                                }
                            }
                        },
                        Packet::Handshake {ref to_uuid, ..} => {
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
                                let _ = db.lock().unwrap().save_message(from, to, &msg.message, msg.timestamp as i64);
                                if let Ok(mut map) = clients.lock() {
                                    if let Some(target) = map.get_mut(&msg.to_uuid) {
                                        let _ = target.stream.write_all(line.as_bytes());
                                        let _ = target.stream.flush();
                                    }
                                }
                            }
                        },
                        _ => {},
                    }
                }
            },
            Err(_) => break,
        }
    }
    if let Some(uid) = current_uuid {
        clients.lock().unwrap().remove(&uid);
        broadcast_user_list(&clients);
    }
}

fn broadcast_user_list(clients: &ClientsMap) {
    let mut map = clients.lock().unwrap();
    let list: Vec<UserInfo> = map.iter().map(|(uuid, c)| UserInfo {uuid: uuid.clone(), nickname: c.nickname.clone()}).collect();
    let bytes = Packet::UserList(list).pack_as_bytes().unwrap();
    for client in map.values_mut() {
        let _ = client.stream.write_all(&bytes);
        let _ = client.stream.flush();
    }
}

