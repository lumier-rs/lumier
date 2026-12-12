use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};

fn main() -> std::io::Result<()>{
    let mut stream = TcpStream::connect("127.0.0.1:8080")?;
    println!("Client is connecting to 127.0.0.1:8080");

    let mut read_stream = stream.try_clone()?;

    let mut nickname = String::new();
    print!("Your nickname: ");
    stdout().flush().unwrap();
    stdin().read_line(&mut nickname);
    if nickname.is_empty() {
        let mut nickname = String::from("Anonymous");
    }
    let mut nickname = nickname.trim();

    let mut message = String::new();

    std::thread::spawn(move || {
        let mut buffer = [0; 1024];
        loop {
            match read_stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    let request = String::from_utf8_lossy(&buffer[..n]);
                    println!("{}", request);
                },
                Err(_) => break,
            }
        }
    });

    loop {
        print!("Your message: ");
        stdout().flush().unwrap();
        stdin().read_line(&mut message);
        let formatted_msg = format!("[{}]: {}", nickname, message.trim());
        stream.write_all( formatted_msg.as_bytes()).unwrap();
        stream.flush().unwrap();
        message.clear();
    }
}
