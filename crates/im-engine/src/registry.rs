use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use im_model::AccountId;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const FILE: &str = "accounts.json";

/// The list of accounts on this machine. Holds no secrets, and no remote user ids either: those
/// are only recognised through a salted hash.
pub(crate) struct Registry {
    folder: PathBuf,
    content: Content,
}

#[derive(Default, Serialize, Deserialize)]
struct Content {
    salt: String,
    accounts: Vec<Entry>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Entry {
    id: String,
    pub(crate) name: String,
    user: String,
}

impl Entry {
    pub(crate) fn id(&self) -> Option<AccountId> {
        self.id.parse().ok()
    }
}

impl Registry {
    /// A list that exists but cannot be read is an error: starting empty would overwrite it.
    pub(crate) fn load(folder: &Path) -> io::Result<Self> {
        let content = match fs::read(folder.join(FILE)) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Content {
                salt: AccountId::random().to_string(),
                accounts: Vec::new(),
            },
            Err(error) => return Err(error),
        };
        Ok(Self {
            folder: folder.into(),
            content,
        })
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.content.accounts
    }

    pub(crate) fn find(&self, remote_uid: &str) -> Option<AccountId> {
        let user = self.hash(remote_uid);
        self.content
            .accounts
            .iter()
            .find(|entry| entry.user == user)?
            .id()
    }

    /// Adds the account or updates its name.
    pub(crate) fn put(&mut self, id: AccountId, remote_uid: &str, name: &str) -> io::Result<()> {
        let entry = Entry {
            id: id.to_string(),
            name: name.into(),
            user: self.hash(remote_uid),
        };
        match self
            .content
            .accounts
            .iter_mut()
            .find(|known| known.id == entry.id)
        {
            Some(known) => *known = entry,
            None => self.content.accounts.push(entry),
        }
        self.save()
    }

    pub(crate) fn remove(&mut self, id: AccountId) -> io::Result<()> {
        let id = id.to_string();
        let before = self.content.accounts.clone();
        self.content.accounts.retain(|entry| entry.id != id);
        self.save().inspect_err(|_| self.content.accounts = before)
    }

    fn hash(&self, remote_uid: &str) -> String {
        let digest = Sha256::new()
            .chain_update(&self.content.salt)
            .chain_update(remote_uid)
            .finalize();
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Written beside the old file and swapped in, so that one of them is always whole.
    fn save(&self) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let temporary = self.folder.join("accounts.tmp");
        let mut file = File::create(&temporary)?;
        file.write_all(&serde_json::to_vec_pretty(&self.content)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(temporary, self.folder.join(FILE))
    }
}
