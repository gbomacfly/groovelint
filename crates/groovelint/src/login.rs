//! The optional login: one password, sessions in cookies.

use crate::backup::write_private;
use crate::oidc::Oidc;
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
/// The other service may have locked somebody out in the meantime.
pub const GUEST_SECONDS: u64 = 86_400;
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
    /// Whoever came through the other service.
    guests: Vec<Guest>,
    /// In use: it has let somebody in already.
    oidc: Option<Oidc>,
    /// Not tried yet, so nobody can lock themselves out.
    draft: Option<Oidc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Guest {
    hash: String,
    until: u64,
    name: String,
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
                stored = stored.with(new_password(p)?);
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
        let s = self.lock();
        !s.hash.is_empty() || s.oidc.is_some()
    }

    pub fn has_password(&self) -> bool {
        !self.lock().hash.is_empty()
    }

    /// The service in use.
    pub fn oidc(&self) -> Option<Oidc> {
        self.lock().oidc.clone()
    }

    /// Settings that still have to prove themselves.
    pub fn draft(&self) -> Option<Oidc> {
        self.lock().draft.clone()
    }

    pub fn set_draft(&self, draft: Option<Oidc>) -> Result<()> {
        let mut s = self.lock();
        let mut new = s.clone();
        new.draft = draft;
        self.store(&new)?;
        *s = new;
        Ok(())
    }

    /// The draft has let somebody in. All others have to come again.
    /// `false`: it has been changed in the meantime.
    pub fn use_draft(&self, tried: &Oidc) -> Result<bool> {
        let mut s = self.lock();
        if s.draft.as_ref() != Some(tried) {
            return Ok(false);
        }
        let mut new = s.clone();
        new.oidc = new.draft.take();
        new.guests.clear();
        self.store(&new)?;
        *s = new;
        Ok(true)
    }

    /// The settings stay as a draft.
    pub fn stop_oidc(&self) -> Result<()> {
        let mut s = self.lock();
        let mut new = s.clone();
        new.draft = new.oidc.take().or(new.draft);
        new.guests.clear();
        self.store(&new)?;
        *s = new;
        Ok(())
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

    /// For somebody whom the other service knows.
    pub fn open_guest(&self, name: &str) -> Result<String> {
        let token = random()?;
        let mut s = self.lock();
        s.guests.retain(|g| g.until > now());
        if s.guests.len() >= MOST_SESSIONS {
            s.guests.remove(0);
        }
        s.guests.push(Guest {
            hash: hex(&Sha256::digest(&token)),
            until: now() + GUEST_SECONDS,
            name: name.to_owned(),
        });
        self.store(&s)?;
        Ok(token)
    }

    /// Their name.
    pub fn guest(&self, token: &str) -> Option<String> {
        let hash = hex(&Sha256::digest(token));
        let s = self.lock();
        let mut all = s.guests.iter();
        let found = all.find(|g| same(&g.hash, &hash) && g.until > now());
        found.map(|g| g.name.clone())
    }

    pub fn knows(&self, token: &str) -> bool {
        let hash = hex(&Sha256::digest(token));
        let s = self.lock();
        let mut all = s.sessions.iter().map(|(h, until)| (h, *until));
        let mut guests = s.guests.iter().map(|g| (&g.hash, g.until));
        let good = |(h, until): (&String, u64)| same(h, &hash) && until > now();
        all.any(good) || guests.any(good)
    }

    pub fn close_session(&self, token: &str) -> Result<()> {
        let hash = hex(&Sha256::digest(token));
        let mut s = self.lock();
        s.sessions.retain(|(h, _)| *h != hash);
        s.guests.retain(|g| g.hash != hash);
        self.store(&s)
    }

    /// Without a password, only the other service is left, if there is one. Ends all sessions.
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
        let new = s.with(new);
        self.store(&new)?;
        *s = new;
        Ok(())
    }
}

impl Stored {
    /// Another password; the other service stays as it is.
    fn with(&self, password: Self) -> Self {
        Self {
            oidc: self.oidc.clone(),
            draft: self.draft.clone(),
            ..password
        }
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
        ..Stored::default()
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

        // through another service
        let one = Oidc {
            client_id: "one".to_owned(),
            ..Oidc::default()
        };
        login.set_draft(Some(one.clone())).unwrap();
        assert!(!login.needed(), "a draft locks nobody out");
        assert!(!login.use_draft(&Oidc::default()).unwrap());
        assert!(login.use_draft(&one).unwrap() && login.draft().is_none());
        let token = login.open_guest("Ann").unwrap();
        let login = Login::load(&db).unwrap();
        assert!(login.needed() && !login.has_password() && login.knows(&token));
        assert_eq!(login.guest(&token).as_deref(), Some("Ann"));
        assert!(!login.is_right(""), "there is no password at all");
        login.set("one more").unwrap();
        assert!(!login.knows(&token));
        login.set("").unwrap();
        assert_eq!(
            login.oidc(),
            Some(one.clone()),
            "a password changes nothing here"
        );
        assert!(login.needed());
        login.stop_oidc().unwrap();
        assert!(!login.needed() && login.draft() == Some(one));

        std::fs::write(dir.path().join("login.json"), "{").unwrap();
        assert!(Login::load(&db).is_err());
    }
}
