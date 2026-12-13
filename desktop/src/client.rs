use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use eframe::egui;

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

    pub fn start_listening(&self, messages: Arc<Mutex<Vec<String>>>, ctx: egui::Context) -> std::io::Result<()> {
        let mut buffer = [0; 1024];
        let mut read_stream = self.stream.try_clone()?;
        std::thread::spawn(move || {
            loop {
                match read_stream.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Ok(msg) = Message::unpack_from_bytes(&buffer[..n]) {
                            let formatted = format!("[{}]: {}", msg.nickname, msg.message);
                            if let Ok(mut list) = messages.lock() {
                                list.push(formatted);
                            }
                            ctx.request_repaint();
                        }
                    },
                    Err(_) => break,
                }
            }
        });
        Ok(())
    }
    pub fn send_message(&mut self, text: String) -> std::io::Result<()> {
        let msg = Message::new(
            text.trim().to_string(),
            self.nickname.clone(),
            MessageType::Text,
        );
        let bytes = msg.pack_as_bytes().unwrap();
        self.stream.write_all(&bytes)?;
        self.stream.flush()
    }
}