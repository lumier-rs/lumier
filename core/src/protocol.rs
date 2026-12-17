use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct UserInfo {
    pub uuid: String,
    pub nickname: String,
    pub tag: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Message {
    pub message: Vec<u8>,
    pub nickname: String,
    pub from_uuid: String,
    pub to_uuid: String,
    pub timestamp: u64,
    pub message_type: MessageType,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Attachment {
    pub file_name: String,
    pub data: Vec<u8>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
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
    Login {
        tag: String,
        password: String
    },
    Register {
        tag: String,
        nickname: String,
        password: String
    },
    AuthSuccess {
        uuid: String,
        tag: String,
        nickname: String,
        friend_code: String
    },
    AuthError (String),
    UserList (Vec<UserInfo>),
    Handshake {
        nickname: String,
        public_key: [u8; 32],
        from_uuid: String,
        to_uuid: String,
        is_reply: bool,
    },
    Chat(Message),
    SendFriendRequest(String),
    AcceptFriendRequest(String),
    RemoveContact(String),
    FriendError(String),
    ContactList(Vec<UserInfo>),
    PendingRequests(Vec<UserInfo>),
    GetHistory(String),
    History {
        peer_uuid: String, 
        messages: Vec<Message>
    },
}

impl Message {
    pub fn new(message: Vec<u8>, nickname: String, from_uuid: String, to_uuid: String, message_type: MessageType) -> Self {
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        
        Self {
            message, 
            nickname,
            from_uuid,
            to_uuid,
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