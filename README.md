# lumier
A lightweight cross-platform anonymous messenger written in Rust

## Setup
### Server (`lumier-server`)
1. Install **PostgresSQL** and make sure, that service is running
2. Initialize the database and user:
    ```bash
    sudo -u postgres psql -f init_db.sql
    ```
3. Copy `.env.example` to `.env` and adjust `DATABASE_URL` or `SERVER_ADDR` if needed.
4. Run the server:
    ```bash
    cargo run -p server
    ```

### Client (`lumier-desktop`)
```bash
cargo run -p desktop
```
