//! Signing in with a QR code or a password, and keeping the resulting session safe on this machine.
//! Nothing here is global: every login and every account has its own values.

mod forgotten;
mod identity;
mod info;
mod passcode;
mod password;
mod picture;
mod qr;
mod secrets;
mod settings;
mod vault;

pub use forgotten::reset_password;
pub use identity::new_identity;
pub use info::refresh;
pub use passcode::Passcode;
pub use password::{PhoneLogin, login_with_password};
pub use picture::draw_code;
pub use qr::{LoginState, login_with_qr};
pub use secrets::{FileSecrets, SecretError, SecretStore, SystemSecrets, best_secret_store};
pub use settings::{AccountSettings, change_setting, fetch_settings};
pub use vault::{Vault, VaultError};
