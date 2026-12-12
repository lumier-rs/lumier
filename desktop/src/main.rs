use std::io::prelude::*;
use std::io::*;
use std::net::{TcpListener, TcpStream};

fn main() -> std::io::Result<()>{
    let mut stream = TcpStream::connect("127.0.0.1:8080")?;

    println!("Client is connecting to 127.0.0.1:8080");

    stream.write(&[1])?;
    stream.read(&mut [0; 128])?;
    Ok(())
}
