//! Keys for the API: every program has its own, and none may do more than it needs.

use crate::backup::write_private;
use crate::login::{hex, now, random, same};
use anyhow::{Context, Result};
use groovelint_core::t;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

const MOST: usize = 50;
const LONGEST_NAME: usize = 60;
/// Makes keys easy to recognise, also for programs that look for published ones.
const START: &str = "groovelint_";
/// The last use is only written down this often, in seconds.
const NOTED: u64 = 3600;

/// Each one includes those before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Right {
    /// See everything, change nothing.
    Read,
    /// Also start a scan or a backup.
    Run,
    /// Also apply and undo changes.
    Change,
}

impl Right {
    pub const ALL: [Self; 3] = [Self::Read, Self::Run, Self::Change];

    pub fn id(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Run => "run",
            Self::Change => "change",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.id() == id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Key {
    pub name: String,
    pub right: Right,
    /// The key itself is long and random, so this needs no salt and no slow hash.
    hash: String,
    /// Seconds since 1970.
    pub created: u64,
    /// 0: never.
    #[serde(default)]
    pub used: u64,
}

pub struct Keys {
    file: PathBuf,
    all: Mutex<Vec<Key>>,
}

impl Keys {
    pub fn load(db_file: &Path) -> Result<Self> {
        let file = db_file.with_file_name("api.json");
        let all = match std::fs::read(&file) {
            Ok(data) => serde_json::from_slice(&data).with_context(|| {
                format!(
                    "{} is damaged; delete it and create new keys for the API",
                    file.display()
                )
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e).with_context(|| file.display().to_string()),
        };
        Ok(Self {
            file,
            all: Mutex::new(all),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Key>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn store(&self, all: &[Key]) -> Result<()> {
        let data = serde_json::to_vec(all)?;
        write_private(&self.file, &data).with_context(|| format!("writing {}", self.file.display()))
    }

    pub fn all(&self) -> Vec<Key> {
        self.lock().clone()
    }

    /// Returns the key, which nobody can see again, or what is wrong with the name.
    pub fn create(&self, name: &str, right: Right) -> Result<Result<String, String>> {
        let name = name.trim();
        let mut all = self.lock();
        let problem = if name.is_empty() {
            Some(t!("Give the key a name.").to_owned())
        } else if name.chars().count() > LONGEST_NAME {
            Some(t!("The name is too long.").to_owned())
        } else if all.iter().any(|k| k.name == name) {
            Some(t!("There is already a key with this name.")).map(str::to_owned)
        } else if all.len() >= MOST {
            Some(t!("There are too many keys. Delete some first.").to_owned())
        } else {
            None
        };
        if let Some(p) = problem {
            return Ok(Err(p));
        }
        let key = format!("{START}{}", random()?);
        let mut new = all.clone();
        new.push(Key {
            name: name.to_owned(),
            right,
            hash: hex(&Sha256::digest(&key)),
            created: now(),
            used: 0,
        });
        self.store(&new)?;
        *all = new;
        Ok(Ok(key))
    }

    /// Gives a key another right, from now on. False if there is no such key.
    pub fn allow(&self, name: &str, right: Right) -> Result<bool> {
        let mut all = self.lock();
        let mut new = all.clone();
        let Some(k) = new.iter_mut().find(|k| k.name == name) else {
            return Ok(false);
        };
        k.right = right;
        self.store(&new)?;
        *all = new;
        Ok(true)
    }

    pub fn remove(&self, name: &str) -> Result<()> {
        let mut all = self.lock();
        let mut new = all.clone();
        new.retain(|k| k.name != name);
        self.store(&new)?;
        *all = new;
        Ok(())
    }

    /// Name and right of a key, if there is such a key.
    pub fn find(&self, key: &str) -> Option<(String, Right)> {
        let hash = hex(&Sha256::digest(key));
        let mut all = self.lock();
        let i = all.iter().position(|k| same(&k.hash, &hash))?;
        let found = (all[i].name.clone(), all[i].right);
        if all[i].used + NOTED < now() {
            all[i].used = now();
            // only a hint for the page, so a full disk is no reason to refuse
            let _ = self.store(&all);
        }
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn create_find_remove() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("g.db");
        let keys = Keys::load(&db).unwrap();
        let a = keys.create(" Home ", Right::Run).unwrap().unwrap();
        assert!(keys.create("Home", Right::Read).unwrap().is_err());
        assert!(keys.create(" ", Right::Read).unwrap().is_err());
        let b = keys.create("Other", Right::Read).unwrap().unwrap();
        assert!(a != b && a.starts_with(START));

        // after a restart
        let keys = Keys::load(&db).unwrap();
        assert_eq!(keys.find(&a), Some(("Home".to_owned(), Right::Run)));
        assert_eq!(keys.find(&b), Some(("Other".to_owned(), Right::Read)));
        assert!(keys.find("").is_none() && keys.find(START).is_none());
        assert!(keys.all().iter().all(|k| k.used > 0));
        let file = dir.path().join("api.json");
        assert!(!std::fs::read_to_string(&file)
            .unwrap()
            .contains(&a[START.len()..]));
        let mode = file.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        assert!(keys.allow("Home", Right::Read).unwrap());
        assert!(!keys.allow("Nobody", Right::Change).unwrap());
        let keys = Keys::load(&db).unwrap();
        assert_eq!(keys.find(&a), Some(("Home".to_owned(), Right::Read)));
        assert_eq!(keys.find(&b), Some(("Other".to_owned(), Right::Read)));

        keys.remove("Home").unwrap();
        assert!(keys.find(&a).is_none() && keys.find(&b).is_some());
        std::fs::write(&file, "[{").unwrap();
        assert!(Keys::load(&db).is_err());
        assert!(Right::Read < Right::Run && Right::Run < Right::Change);
    }
}
