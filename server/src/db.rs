use postgres::*;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub struct Database {
    client: postgres::Client,
}

impl Database {
    pub fn connect(url: &str) -> Result<Self, postgres::Error> {
        let mut client = postgres::Client::connect(url, postgres::NoTls)?;
        client.batch_execute("
            CREATE TABLE IF NOT EXISTS users (
                uuid UUID PRIMARY KEY,
                nickname VARCHAR(64) UNIQUE NOT NULL,
                password_hash TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS messages (
                id BIGSERIAL PRIMARY KEY,
                from_uuid UUID NOT NULL,
                to_uuid UUID NOT NULL,
                ciphertext BYTEA NOT NULL,
                created_at BIGINT NOT NULL
            );
        ")?;
        Ok(Self {client})
    }

    pub fn register_user(&mut self, nickname: &str, password: &str) -> Result<Uuid, String> {
        let hash = hex::encode(Sha256::digest(password.as_bytes()));
        let user_uuid = Uuid::new_v4();
        let create_user = self.client.execute("INSERT INTO users (uuid, nickname, password_hash) VALUES ($1, $2, $3)", &[&user_uuid, &nickname, &hash]);
        match create_user {
            Ok(_) => Ok(user_uuid),
            Err(_) => Err("Nickname already exists".to_string()),
        }
    }
    
    pub fn login_user(&mut self, nickname: &str, password: &str) -> Result<Uuid, String> {
        let search_user = self.client.query_opt("SELECT uuid, password_hash FROM users WHERE nickname = $1", &[&nickname]);
        match search_user {
            Ok(Some(row)) => {
                let db_uuid: Uuid = row.get(0);
                let db_hash: String = row.get(1);
                if db_hash == hex::encode(Sha256::digest(password)) {
                    Ok(db_uuid)
                } else {
                    Err("Invalid credentials".to_string())
                }
            },
            Ok(None) => Err("Invalid credentials".to_string()),
            Err(_) => Err("Database error".to_string()),
        }
    }

    pub fn save_message(&mut self, from_uuid: Uuid, to_uuid: Uuid, ciphertext: &[u8], created_at: i64) -> Result<(), postgres::Error> {
        self.client.execute("INSERT INTO messages (from_uuid, to_uuid, ciphertext, created_at) VALUES ($1, $2, $3, $4)", &[&from_uuid, &to_uuid, &ciphertext, &created_at])?;
        Ok(())
    }

}