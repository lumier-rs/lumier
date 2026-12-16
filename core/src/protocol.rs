use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};


#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Message {
    pub message: Vec<u8>,
    pub nickname: String,
    //pub from: i64, // id
    //pub to: i64, // id
    pub timestamp: u64,
    pub message_type: MessageType,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum MessageType {
    Text,
    Image,
    Video,
    Sticker,
    File,
    Audio,
    VoiceMessage,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum Packet {
    Handshake {
        nickname: String,
        public_key: [u8; 32]
    },
    Chat(Message),
}

impl Message {
    pub fn new(message: Vec<u8>, nickname: String, /* from: i64, to: i64,*/ message_type: MessageType) -> Self {
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        
        Self {
            message, 
            nickname,
            //from,
            //to,
            timestamp,
            message_type,
        }
    }
}

impl Packet {
    pub fn pack_as_bytes (&self) -> Result<Vec<u8>, serde_json::Error> {
        let mut bytes = serde_json::to_vec(self)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    pub fn unpack_from_bytes (bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }
}