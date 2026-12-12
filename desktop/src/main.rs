use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};

fn main() -> std::io::Result<()>{
    let mut stream = TcpStream::connect("127.0.0.1:8080")?;
    let mut message = String::new();

    println!("Client is connecting to 127.0.0.1:8080");
    loop {
        print!("Your message: ");
        stdout().flush().unwrap();
        stdin().read_line(&mut message);
        stream.write_all(message.as_bytes()).unwrap();
        stream.flush().unwrap();
        message.clear();
    }
}
