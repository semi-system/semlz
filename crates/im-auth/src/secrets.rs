use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where the keys of the encrypted files are kept.
pub trait SecretStore: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, SecretError>;
    fn set(&self, name: &str, secret: &[u8]) -> Result<(), SecretError>;
    fn delete(&self, name: &str) -> Result<(), SecretError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretError {
    /// Locked, or access was refused.
    Denied,
    /// This system has no such service, or it does not work.
    Unavailable,
}

/// Credential Manager, Keychain or Secret Service. Calls may wait for the person to unlock it,
/// so make them on a thread that is allowed to block.
pub struct SystemSecrets {
    service: String,
}

impl SystemSecrets {
    pub fn new(service: &str) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, name: &str) -> Result<keyring::Entry, SecretError> {
        keyring::Entry::new(&self.service, name).map_err(|error| convert(&error))
    }
}

impl SecretStore for SystemSecrets {
    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, SecretError> {
        match self.entry(name)?.get_secret() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(convert(&error)),
        }
    }

    fn set(&self, name: &str, secret: &[u8]) -> Result<(), SecretError> {
        self.entry(name)?
            .set_secret(secret)
            .map_err(|error| convert(&error))
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(convert(&error)),
        }
    }
}

fn convert(error: &keyring::Error) -> SecretError {
    match error {
        keyring::Error::NoStorageAccess(_) => SecretError::Denied,
        _ => SecretError::Unavailable,
    }
}

/// Files that only the current user may read. Weaker than the system's service: any program
/// running as this user can read them, and so can whoever holds the disk.
pub struct FileSecrets {
    folder: PathBuf,
}

impl FileSecrets {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
        }
    }
}

impl SecretStore for FileSecrets {
    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, SecretError> {
        match fs::read(self.folder.join(name)) {
            Ok(secret) => Ok(Some(secret)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(SecretError::Denied),
        }
    }

    fn set(&self, name: &str, secret: &[u8]) -> Result<(), SecretError> {
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(&self.folder)?;
            let mut options = fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let mut file = options.open(self.folder.join(name))?;
            file.write_all(secret)?;
            file.sync_all()
        };
        write().map_err(|_| SecretError::Denied)
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        match fs::remove_file(self.folder.join(name)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(SecretError::Denied),
            _ => Ok(()),
        }
    }
}

/// The system's service or, on a Linux desktop without one, files. The flag tells whether the
/// person should be warned about the weaker protection.
pub fn best_secret_store(service: &str, folder: &Path) -> (Arc<dyn SecretStore>, bool) {
    let system = SystemSecrets::new(service);
    // A locked store is still the right one; only a missing one is replaced.
    if cfg!(target_os = "linux") && system.get("probe") == Err(SecretError::Unavailable) {
        return (Arc::new(FileSecrets::new(folder)), true);
    }
    (Arc::new(system), false)
}
