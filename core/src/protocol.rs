use std::time::{SystemTime, UNIX_EPOCH};
use std::io::{Error, ErrorKind, Read, Write};
use serde::{Deserialize, Serialize};

const MAX_PACKET_SIZE: usize = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct UserInfo {
    pub uuid: String,
    pub nickname: String,
    pub tag: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Message {
    pub id: i64,
    #[serde(with = "serde_bytes")]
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
    #[serde(with = "serde_bytes")]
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
    GetHistory {
        peer_uuid: String,
        after_id: Option<i64>,
    },
    History {
        peer_uuid: String, 
        messages: Vec<Message>
    },
    MessageAck {
        peer_uuid: String,
        temp_id: i64,
        server_id: i64,
    },
}

impl Message {
    pub fn new(message: Vec<u8>, nickname: String, from_uuid: String, to_uuid: String, message_type: MessageType) -> Self {
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        
        Self {
            id: 0,
            message, 
            nickname,
            from_uuid,
            to_uuid,
            timestamp,
            message_type,
        }
    }
}

impl Attachment {
    pub fn pack_as_bytes(&self) -> Result<Vec<u8>, postcard::Error> {
        postcard::to_stdvec(self)
    }

    pub fn unpack_from_bytes(bytes: &[u8]) -> Result<Self, postcard::Error> {
        postcard::from_bytes(bytes)
    }
}

impl Packet {
    pub fn pack_as_bytes(&self) -> std::io::Result<Vec<u8>> {
        let payload = postcard::to_stdvec(self).map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
        let len = u32::try_from(payload.len()).map_err(|_| Error::new(ErrorKind::InvalidData, "Packet too large"))?;
        let mut frame = Vec::with_capacity(4 + payload.len());
        frame.extend_from_slice(&len.to_be_bytes());
        frame.extend_from_slice(&payload);
        Ok(frame)
    }

    pub fn unpack_from_bytes(bytes: &[u8]) -> Result<Self, postcard::Error> {
        postcard::from_bytes(bytes)
    }

    pub fn write_frame(writer: &mut impl Write, payload: &[u8]) -> std::io::Result<()> {
        let len = u32::try_from(payload.len()).map_err(|_| Error::new(ErrorKind::InvalidData, "Packet too large"))?;
        writer.write_all(&len.to_be_bytes())?;
        writer.write_all(payload)?;
        writer.flush()
    }

    pub fn read_frame(reader: &mut impl Read) -> std::io::Result<Vec<u8>> {
        let mut len_buf = [0u8; 4];
        reader.read_exact(&mut len_buf)?;
        let len = u32::from_be_bytes(len_buf) as usize;
        if len > MAX_PACKET_SIZE {
            return Err(Error::new(ErrorKind::InvalidData, format!("Packet too large: {} bytes", len)));
        }
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf)?;
        Ok(buf)
    }

    pub fn write_to(&self, writer: &mut impl Write) -> std::io::Result<()> {
        let frame = self.pack_as_bytes()?;
        writer.write_all(&frame)?;
        writer.flush()
    }

    pub fn read_from(reader: &mut impl Read) -> std::io::Result<Self> {
        let buf = Self::read_frame(reader)?;
        Self::unpack_from_bytes(&buf).map_err(|e| Error::new(ErrorKind::InvalidData, e))
    }
}