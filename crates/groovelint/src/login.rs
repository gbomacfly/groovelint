//! The optional login: one password, sessions in cookies.

use crate::backup::write_private;
use anyhow::{ensure, Context, Result};
use argon2::Argon2;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const COOKIE: &str = "groovelint_session";
pub const DAYS: u64 = 30;
const SHORTEST: usize = 8;
const MOST_SESSIONS: usize = 50;
const MOST_WAITING: usize = 10;
/// Makes guessing slow. One attempt at a time, whoever asks.
const PENALTY: Duration = Duration::from_secs(1);

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    /// Empty: no password.
    salt: String,
    hash: String,
    /// Hash of the token and when it expires.
    sessions: Vec<(String, u64)>,
}

pub struct Login {
    file: PathBuf,
    stored: Mutex<Stored>,
    /// Set from outside, so it cannot be changed in the web UI.
    fixed: bool,
    attempt: Mutex<()>,
    /// Attempts that wait for their turn.
    waiting: AtomicUsize,
}

pub(crate) fn now() -> u64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.map_or(0, |d| d.as_secs())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    Ok(hex(&bytes))
}

fn hash(password: &str, salt: &str) -> Result<String> {
    let mut out = [0u8; 32];
    Argon2::default()
        .hash_password_into(password.as_bytes(), salt.as_bytes(), &mut out)
        .map_err(|e| anyhow::anyhow!("the password cannot be used: {e}"))?;
    Ok(hex(&out))
}

/// Takes the same time wherever the first difference is.
pub(crate) fn same(a: &str, b: &str) -> bool {
    let differences = a.bytes().zip(b.bytes()).fold(0, |n, (x, y)| n | (x ^ y));
    a.len() == b.len() && differences == 0
}

impl Login {
    /// The password from the environment comes before the one in the file.
    pub fn load(db_file: &Path) -> Result<Self> {
        let file = db_file.with_file_name("login.json");
        let mut stored: Stored = match std::fs::read(&file) {
            // a damaged file must not open the door
            Ok(data) => serde_json::from_slice(&data).with_context(|| {
                format!(
                    "{} is damaged; delete it to start without a password",
                    file.display()
                )
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Stored::default(),
            Err(e) => return Err(e).with_context(|| file.display().to_string()),
        };
        let given = match std::env::var("GROOVELINT_PASSWORD_FILE") {
            Ok(f) => {
                let text = std::fs::read_to_string(&f).with_context(|| format!("reading {f}"))?;
                Some(text.trim_end_matches(['\r', '\n']).to_owned())
            }
            Err(_) => std::env::var("GROOVELINT_PASSWORD").ok(),
        };
        let given = given.filter(|p| !p.is_empty());
        if let Some(p) = &given {
            check_length(p)?;
            if stored.salt.is_empty() || !same(&hash(p, &stored.salt)?, &stored.hash) {
                stored = new_password(p)?;
            }
        }
        let login = Self {
            file,
            fixed: given.is_some(),
            stored: Mutex::new(stored),
            attempt: Mutex::new(()),
            waiting: AtomicUsize::new(0),
        };
        if login.fixed {
            login.store(&login.lock())?;
        }
        Ok(login)
    }

    fn lock(&self) -> MutexGuard<'_, Stored> {
        self.stored.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn store(&self, s: &Stored) -> Result<()> {
        let data = serde_json::to_vec(s)?;
        write_private(&self.file, &data).with_context(|| format!("writing {}", self.file.display()))
    }

    pub fn needed(&self) -> bool {
        !self.lock().hash.is_empty()
    }

    pub fn fixed(&self) -> bool {
        self.fixed
    }

    /// So many wrong attempts must not keep all pages waiting.
    pub fn busy(&self) -> bool {
        self.waiting.load(Ordering::Relaxed) >= MOST_WAITING
    }

    pub fn is_right(&self, password: &str) -> bool {
        self.waiting.fetch_add(1, Ordering::Relaxed);
        let right = self.compare(password);
        self.waiting.fetch_sub(1, Ordering::Relaxed);
        right
    }

    fn compare(&self, password: &str) -> bool {
        let _one = self.attempt.lock().unwrap_or_else(PoisonError::into_inner);
        let (salt, wanted) = {
            let s = self.lock();
            (s.salt.clone(), s.hash.clone())
        };
        let right = !wanted.is_empty() && hash(password, &salt).is_ok_and(|h| same(&h, &wanted));
        if !right {
            std::thread::sleep(PENALTY);
        }
        right
    }

    /// Returns the token for the cookie.
    pub fn open_session(&self) -> Result<String> {
        let token = random()?;
        let mut s = self.lock();
        s.sessions.retain(|(_, until)| *until > now());
        if s.sessions.len() >= MOST_SESSIONS {
            s.sessions.remove(0);
        }
        s.sessions
            .push((hex(&Sha256::digest(&token)), now() + DAYS * 86_400));
        self.store(&s)?;
        Ok(token)
    }

    pub fn knows(&self, token: &str) -> bool {
        let hash = hex(&Sha256::digest(token));
        let s = self.lock();
        s.sessions
            .iter()
            .any(|(h, until)| same(h, &hash) && *until > now())
    }

    pub fn close_session(&self, token: &str) -> Result<()> {
        let hash = hex(&Sha256::digest(token));
        let mut s = self.lock();
        s.sessions.retain(|(h, _)| *h != hash);
        self.store(&s)
    }

    /// An empty password switches the login off. Ends all sessions.
    pub fn set(&self, password: &str) -> Result<()> {
        ensure!(!self.fixed, "the password is set from outside");
        let new = match password {
            "" => Stored::default(),
            p => {
                check_length(p)?;
                new_password(p)?
            }
        };
        let mut s = self.lock();
        self.store(&new)?;
        *s = new;
        Ok(())
    }
}

fn check_length(password: &str) -> Result<()> {
    ensure!(
        password.chars().count() >= SHORTEST,
        "the password needs at least {SHORTEST} characters"
    );
    Ok(())
}

fn new_password(password: &str) -> Result<Stored> {
    let salt = random()?;
    Ok(Stored {
        hash: hash(password, &salt)?,
        salt,
        sessions: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_and_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("g.db");
        let login = Login::load(&db).unwrap();
        assert!(!login.needed());
        assert!(!login.is_right(""), "no password is not an empty one");
        assert!(login.set("short").is_err());
        login.set("correct horse").unwrap();
        let token = login.open_session().unwrap();

        // after a restart
        let login = Login::load(&db).unwrap();
        assert!(login.needed() && login.knows(&token) && !login.knows("x"));
        assert!(login.is_right("correct horse") && !login.is_right("Correct horse"));
        let text = std::fs::read_to_string(dir.path().join("login.json")).unwrap();
        assert!(!text.contains(&token) && !text.contains("horse"));
        login.close_session(&token).unwrap();
        assert!(!login.knows(&token));
        let token = login.open_session().unwrap();
        login.set("another one").unwrap();
        assert!(!login.knows(&token), "a new password ends all sessions");
        login.set("").unwrap();
        assert!(!login.needed());

        std::fs::write(dir.path().join("login.json"), "{").unwrap();
        assert!(Login::load(&db).is_err());
    }
}
