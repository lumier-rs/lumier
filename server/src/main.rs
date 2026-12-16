use std::io::{Read, Write};
use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use core::protocol::{Message, MessageType};

fn main() {
    let listener = TcpListener::bind("127.0.0.1:8080").expect("Unable to bind an address");
    let clients = Arc::new(Mutex::new(Vec::new()));
    println!("Server is listening on 127.0.0.1:8080");

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                println!("Connection is successful!");
                let clients_clone = Arc::clone(&clients);
                clients.lock().unwrap().push(stream.try_clone().unwrap());
                std::thread::spawn(move || handle_client(stream, clients_clone));
            }
            Err(e) => {
                eprintln!("Unable to connect: {}", e)
            }
        }
    }
}

fn handle_client(stream: TcpStream, clients: Arc<Mutex<Vec<TcpStream>>>) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let sender_addr = reader.get_ref().peer_addr().unwrap();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => {
                let request = String::from_utf8_lossy(line.as_bytes());
                println!("Got packet: {}", line.trim());

                let mut clients_list = clients.lock().unwrap();
                for client in clients_list.iter_mut() {
                    if let Ok(addr) = client.peer_addr() {
                        if sender_addr != addr {
                            let _ = client.write_all(line.as_bytes());
                        }
                    }
                }
            },
            Err(_) => break,
        }
    }
    let mut clients_list = clients.lock().unwrap();
    clients_list.retain(|c| c.peer_addr().map(|a| a != sender_addr).unwrap_or(false));
}

