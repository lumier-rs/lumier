use sha2::{Digest, Sha256};
use uuid::Uuid;

pub struct Database {
    client: postgres::Client,
}

fn normalize_tag(tag: &str) -> String {
    tag.trim().trim_start_matches('@').to_lowercase()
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
            CREATE INDEX IF NOT EXISTS idx_messages_from_to
                ON messages (from_uuid, to_uuid, created_at, id);
            CREATE INDEX IF NOT EXISTS idx_messages_to_from
                ON messages (to_uuid, from_uuid, created_at, id);
        ")?;
        Ok(Self {client})
    }

    pub fn register_user(&mut self, tag: &str, nickname: &str, password: &str) -> Result<(Uuid, String), String> {
        let hash = hex::encode(Sha256::digest(password.as_bytes()));
        let user_uuid = Uuid::new_v4();
        let clean_tag = normalize_tag(tag);
        if clean_tag.is_empty() || clean_tag.chars().count() > 64 {
            return Err("Tag is empty or bigger than 64 chars".to_string())
        }
        let clean_nick = nickname.trim();
        if clean_nick.is_empty() || clean_nick.chars().count() > 64 {
            return Err("Nickname is empty or bigger than 64 chars".to_string());
        }
        if password.is_empty() {
            return Err("Password cannot be empty".to_string());
        }
        let raw = Uuid::new_v4().simple().to_string().to_uppercase();
        let friend_code = format!("{}-{}", &raw[0..4], &raw[4..8]);
        let create_user = self.client.execute("INSERT INTO users (uuid, tag, nickname, friend_code, password_hash) VALUES ($1, $2, $3, $4, $5)", &[&user_uuid, &clean_tag, &clean_nick, &friend_code, &hash]);
        match create_user {
            Ok(_) => Ok((user_uuid, friend_code)),
            Err(e) => {
                if e.as_db_error().is_some_and(|db_err| *db_err.code() == postgres::error::SqlState::UNIQUE_VIOLATION) {
                    Err("Tag already exists".to_string())
                } else {
                    Err("Database error".to_string())
                }
            }
        }
    }

    pub fn login_user(&mut self, tag: &str, password: &str) -> Result<(Uuid, String, String), String> {
        let clean_tag = normalize_tag(tag);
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

    pub fn save_message(&mut self, from_uuid: Uuid, to_uuid: Uuid, ciphertext: &[u8], created_at: i64, msg_type: &str) -> Result<i64, postgres::Error> {
        let row = self.client.query_one("INSERT INTO messages (from_uuid, to_uuid, ciphertext, created_at, msg_type) VALUES ($1, $2, $3, $4, $5) RETURNING id", &[&from_uuid, &to_uuid, &ciphertext, &created_at, &msg_type])?;
        Ok(row.get(0))
    }

    pub fn get_messages(&mut self, from_uuid: Uuid, to_uuid: Uuid, after_id: Option<i64>) -> Result<Vec<(i64, Uuid, Uuid, Vec<u8>, i64, String)>, postgres::Error> {
        let rows = if let Some(after) = after_id {
            self.client.query("SELECT id, from_uuid, to_uuid, ciphertext, created_at, msg_type FROM messages WHERE ((from_uuid = $1 AND to_uuid = $2) OR (from_uuid = $2 AND to_uuid = $1)) AND id > $3 ORDER BY id ASC", &[&from_uuid, &to_uuid, &after])?
        } else {
            self.client.query("SELECT id, from_uuid, to_uuid, ciphertext, created_at, msg_type FROM messages WHERE (from_uuid = $1 AND to_uuid = $2) OR (from_uuid = $2 AND to_uuid = $1) ORDER BY id ASC", &[&from_uuid, &to_uuid])?
        };
        Ok(rows.into_iter().map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5))).collect())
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
                    let mut tx = self.client.transaction().map_err(|_| "Database error".to_string())?;
                    let accepted_reverse = tx.execute(
                        "UPDATE contacts SET status = 'accepted' WHERE user_uuid = $1 AND contact_uuid = $2 AND status = 'pending'",
                        &[&friend_uuid, &my_uuid],
                    ).map_err(|_| "Database error".to_string())?;
                    if accepted_reverse > 0 {
                        tx.execute(
                            "INSERT INTO contacts (user_uuid, contact_uuid, status) VALUES ($1, $2, 'accepted') ON CONFLICT (user_uuid, contact_uuid) DO UPDATE SET status = 'accepted'",
                            &[&my_uuid, &friend_uuid],
                        ).map_err(|_| "Database error".to_string())?;
                    } else { 
                        tx.execute(
                        "INSERT INTO contacts (user_uuid, contact_uuid, status) VALUES ($1, $2, 'pending') ON CONFLICT DO NOTHING",
                        &[&my_uuid, &friend_uuid],
                    ).map_err(|_| "Database error".to_string())?;
                    }
                    tx.commit().map_err(|_| "Database error".to_string())?;
                    Ok(friend_uuid)
                }
            },
            Ok(None) => Err("Friend code not found".to_string()),
            Err(_) => Err("Database error".to_string()),
        }
    }

    pub fn accept_friend_request(&mut self, my_uuid: Uuid, requester_uuid: Uuid) -> Result<(), postgres::Error> {
        let mut tx = self.client.transaction()?;
        let updated = tx.execute("UPDATE contacts SET status = 'accepted' WHERE user_uuid = $1 AND contact_uuid = $2 AND status = 'pending'", &[&requester_uuid, &my_uuid])?;
        if updated > 0 {
            tx.execute("INSERT INTO contacts (user_uuid, contact_uuid, status) VALUES ($1, $2, 'accepted') ON CONFLICT (user_uuid, contact_uuid) DO UPDATE SET status = 'accepted'", &[&my_uuid, &requester_uuid])?;
        }
        tx.commit()?;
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