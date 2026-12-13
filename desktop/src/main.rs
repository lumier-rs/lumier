use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};
mod client;
use client::ChatClient;

fn main() -> std::io::Result<()>{
    let nickname = ask_nickname();
    let address = ask_address();
    let mut client = ChatClient::connect(nickname, address)?;
    client.start_listening()?;
    client.run_input_loop()?;
    Ok(())
}

fn ask_nickname () -> String {
    let mut nickname = String::new();
    print!("Your nickname: ");
    stdout().flush().unwrap();
    stdin().read_line(&mut nickname);
    let trimmed = nickname.trim();
    if nickname.trim().is_empty() {
        String::from("Anonymous")
    } else {
        nickname.trim().to_string()
    }
}

fn ask_address () -> String {
    let mut address = String::new();
    print!("Server address (127.0.0.1:8080): ");
    stdout().flush().unwrap();
    stdin().read_line(&mut address);
    let trimmed = address.trim();
    if address.trim().is_empty() {
        String::from("127.0.0.1:8080")
    } else {
        address.trim().to_string()
    }
}