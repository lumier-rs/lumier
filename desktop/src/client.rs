use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};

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
                        let request = String::from_utf8_lossy(&buffer[..n]);
                        println!("{}", request);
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
            let formatted_msg = format!("[{}]: {}", self.nickname, message.trim());
            self.stream.write_all( formatted_msg.as_bytes())?;
            self.stream.flush()?;
            message.clear();
        }
    }
}