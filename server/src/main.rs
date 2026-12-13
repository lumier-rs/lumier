use std::io::{Read, Write};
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

fn handle_client(mut stream: TcpStream, clients: Arc<Mutex<Vec<TcpStream>>>) {
    let mut buffer = [0; 1024];
    let sender_addr = stream.peer_addr().unwrap();
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                let request = String::from_utf8_lossy(&buffer[..n]);
                println!("Got response: {}", request);

                let mut clients_list = clients.lock().unwrap();
                for client in clients_list.iter_mut() {
                    if let Ok(addr) = client.peer_addr() {
                        if sender_addr != addr {
                            let _ = client.write_all(&buffer[..n]);
                        }
                    }
                }
            },
            Err(_) => break,
        }
    }
}

