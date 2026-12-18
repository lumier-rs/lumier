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
                tag VARCHAR(64) UNIQUE NOT NULL,
                nickname VARCHAR(64) NOT NULL,
                friend_code VARCHAR(16) UNIQUE NOT NULL,
                password_hash TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS contacts (
                user_uuid UUID NOT NULL,
                contact_uuid UUID NOT NULL,
                status VARCHAR(16) NOT NULL,
                PRIMARY KEY (user_uuid, contact_uuid)
            );
            CREATE TABLE IF NOT EXISTS messages (
                id BIGSERIAL PRIMARY KEY,
                from_uuid UUID NOT NULL,
                to_uuid UUID NOT NULL,
                ciphertext BYTEA NOT NULL,
                created_at BIGINT NOT NULL,
                msg_type VARCHAR(16) NOT NULL DEFAULT 'Text'
            );

        ")?;
        Ok(Self {client})
    }

    pub fn register_user(&mut self, tag: &str, nickname: &str, password: &str) -> Result<(Uuid, String), String> {
        let hash = hex::encode(Sha256::digest(password.as_bytes()));
        let user_uuid = Uuid::new_v4();
        let clean_tag = tag.trim().trim_start_matches("@").to_lowercase();
        let raw = Uuid::new_v4().simple().to_string().to_uppercase();
        let friend_code = format!("{}-{}", &raw[0..4], &raw[4..8]);
        let create_user = self.client.execute("INSERT INTO users (uuid, tag, nickname, friend_code, password_hash) VALUES ($1, $2, $3, $4, $5)", &[&user_uuid, &clean_tag, &nickname, &friend_code, &hash]);
        match create_user {
            Ok(_) => Ok((user_uuid, friend_code)),
            Err(_) => Err("Nickname already exists".to_string()),
        }
    }

    pub fn login_user(&mut self, tag: &str, password: &str) -> Result<(Uuid, String, String), String> {
        let clean_tag = tag.trim().trim_start_matches("@").to_lowercase();
        let search_user = self.client.query_opt("SELECT uuid, password_hash, nickname, friend_code FROM users WHERE tag = $1", &[&clean_tag]);
        match search_user {
            Ok(Some(row)) => {
                let db_uuid: Uuid = row.get(0);
                let db_hash: String = row.get(1);
                let db_nickname: String = row.get(2);
                let db_friend_code: String = row.get(3);
                if db_hash == hex::encode(Sha256::digest(password)) {
                    Ok((db_uuid, db_nickname, db_friend_code))
                } else {
                    Err("Invalid credentials".to_string())
                }
            },
            Ok(None) => Err("Invalid credentials".to_string()),
            Err(_) => Err("Database error".to_string()),
        }
    }

    pub fn save_message(&mut self, from_uuid: Uuid, to_uuid: Uuid, ciphertext: &[u8], created_at: i64, msg_type: &str) -> Result<(), postgres::Error> {
        self.client.execute("INSERT INTO messages (from_uuid, to_uuid, ciphertext, created_at, msg_type) VALUES ($1, $2, $3, $4, $5)", &[&from_uuid, &to_uuid, &ciphertext, &created_at, &msg_type])?;
        Ok(())
    }

    pub fn get_messages(&mut self, from_uuid: Uuid, to_uuid: Uuid) -> Result<Vec<(Uuid, Uuid, Vec<u8>, i64, String)>, postgres::Error> {
        let rows = self.client.query("SELECT from_uuid, to_uuid, ciphertext, created_at, msg_type FROM messages WHERE (from_uuid = $1 AND to_uuid = $2) OR (from_uuid = $2 AND to_uuid = $1) ORDER BY created_at ASC", &[&from_uuid, &to_uuid])?;
        Ok(rows.into_iter().map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4))).collect())
    }

    pub fn send_friend_request(&mut self, my_uuid: Uuid, code: &str) -> Result<Uuid, String> {
        let raw: String = code
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_uppercase();
        let clean_code = if raw.len() == 8 {
            format!("{}-{}", &raw[0..4], &raw[4..8])
        } else {
            code.trim().to_uppercase()
        };
        let friend_uuid = self.client.query_opt("SELECT uuid FROM users WHERE friend_code = $1", &[&clean_code]);
        match friend_uuid {
            Ok(Some(row)) => {
                let friend_uuid: Uuid = row.get(0);
                if friend_uuid == my_uuid {
                    Err("Cannot add yourself".to_string())
                } else {
                    let accepted_reverse = self.client.execute(
                        "UPDATE contacts SET status = 'accepted' WHERE user_uuid = $1 AND contact_uuid = $2 AND status = 'pending'",
                        &[&friend_uuid, &my_uuid],
                    ).unwrap_or(0);
                    if accepted_reverse > 0 {
                        if self.client.execute(
                            "INSERT INTO contacts (user_uuid, contact_uuid, status) VALUES ($1, $2, 'accepted') ON CONFLICT (user_uuid, contact_uuid) DO UPDATE SET status = 'accepted'",
                            &[&my_uuid, &friend_uuid],
                        ).is_err() {
                            return Err("Database error".to_string());
                        }
                    } else if self.client.execute(
                        "INSERT INTO contacts (user_uuid, contact_uuid, status) VALUES ($1, $2, 'pending') ON CONFLICT DO NOTHING",
                        &[&my_uuid, &friend_uuid],
                    ).is_err() {
                        return Err("Database error".to_string());
                    }
                    Ok(friend_uuid)
                }
            },
            Ok(None) => Err("Friend code not found".to_string()),
            Err(_) => Err("Database error".to_string()),
        }
    }

    pub fn accept_friend_request(&mut self, my_uuid: Uuid, requester_uuid: Uuid) -> Result<(), postgres::Error> {
        let _ = self.client.execute("UPDATE contacts SET status = 'accepted' WHERE user_uuid = $1 AND contact_uuid = $2", &[&requester_uuid, &my_uuid])?;
        let _ = self.client.execute("INSERT INTO contacts (user_uuid, contact_uuid, status) VALUES ($1, $2, 'accepted') ON CONFLICT (user_uuid, contact_uuid) DO UPDATE SET status = 'accepted'", &[&my_uuid, &requester_uuid])?;
        Ok(())
    }

    pub fn get_contacts(&mut self, my_uuid: Uuid) -> Result<Vec<(Uuid, String, String)>, postgres::Error> {
        let rows = self.client.query("SELECT u.uuid, u.tag, u.nickname FROM users u JOIN contacts c ON u.uuid = c.contact_uuid WHERE c.user_uuid = $1 AND c.status = 'accepted'", &[&my_uuid])?;
        Ok(rows.into_iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect())
    }

    pub fn get_pending_requests(&mut self, my_uuid: Uuid) -> Result<Vec<(Uuid, String, String)>, postgres::Error> {
        let rows = self.client.query("SELECT u.uuid, u.tag, u.nickname FROM users u JOIN contacts c ON u.uuid = c.user_uuid WHERE c.contact_uuid = $1 AND c.status = 'pending'", &[&my_uuid])?;
        Ok(rows.into_iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect())
    }

    pub fn remove_contact(&mut self, my_uuid: Uuid, contact_uuid: Uuid) -> Result<(), postgres::Error> {
        let _ = self.client.execute("DELETE FROM contacts WHERE (user_uuid = $1 AND contact_uuid = $2) OR (user_uuid = $2 AND contact_uuid = $1)", &[&my_uuid, &contact_uuid])?;
        Ok(())
    }

}
