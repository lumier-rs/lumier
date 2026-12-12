use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

fn main() {
    let listener = TcpListener::bind("127.0.0.1:8080").expect("Unable to bind an address");

    println!("Server is listening on 127.0.0.1:8080");

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                println!("Connection is successful!");
                std::thread::spawn(move || handle_client(stream));
            }
            Err(e) => {
                eprintln!("Unable to connect: {}", e)
            }
        }
    }
}

fn handle_client(mut stream: TcpStream) {
    let mut buffer = [0; 1024];
    stream.read(&mut buffer)
        .expect("Unable to get from client");

    let request = String::from_utf8_lossy(&buffer[..]);
    println!("Got response: {}", request);

    let response = "Hello!";
    stream.write(response.as_bytes())
        .expect("Unable to send an response to client");
}

