use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};

use core::protocol::{Message, MessageType};

pub struct ChatClient {
    nickname: String,
    stream: TcpStream,
}

impl ChatClient {
    pub fn connect(nickname: String, address: String) -> std::io::Result<Self> {
        let stream = TcpStream::connect(&address)?;
        println!("Client is connecting to {}", address);
        Ok(Self {nickname, stream})
    }

    pub fn start_listening(&self) -> std::io::Result<()> {
        let mut buffer = [0; 1024];
        let mut read_stream = self.stream.try_clone()?;
        std::thread::spawn(move || {
            loop {
                match read_stream.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Ok(msg) = Message::unpack_from_bytes(&buffer[..n]) {
                            println!("[{}]: {}", msg.nickname, msg.message);
                        }
                    },
                    Err(_) => break,
                }
            }
        });
        Ok(())
    }

    pub fn run_input_loop(&mut self) -> std::io::Result<()> {
        let mut message = String::new();
        loop {
            print!("Your message: ");
            stdout().flush()?;
            stdin().read_line(&mut message)?;
            let packed_as_json_message = Message::new(message.trim().to_string(),
                self.nickname.clone(),
                MessageType::Text);
            let bytes = packed_as_json_message.pack_as_bytes().unwrap();
            //let formatted_msg = format!("[{}]: {}", self.nickname, message.trim());
            self.stream.write_all(&bytes)?;
            self.stream.flush()?;
            message.clear();
        }
    }
}