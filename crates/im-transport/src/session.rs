//! What a signed-in account needs to talk to the service. Defined here, below the feature
//! modules, so that they can share it without depending on each other.

use std::collections::HashMap;

use im_crypto::SessionKey;
use url::Url;

use crate::Credentials;

/// Which kind of client we present ourselves as. The only place for these values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionProfile {
    pub api_type: u32,
    pub api_version: u32,
    pub user_agent: String,
    pub computer_name: String,
}

impl Default for SessionProfile {
    fn default() -> Self {
        Self {
            api_type: 23,
            api_version: 690,
            user_agent: "ZaloPC-linux-23v690".into(),
            computer_name: "PC".into(),
        }
    }
}

/// Created once per account and kept: a new one looks like a new computer to the server.
#[derive(Clone, PartialEq, Eq)]
pub struct DeviceIdentity {
    pub device_id: String,
    pub first_launch_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Service {
    /// People: the list of friends.
    Profile,
    Conversation,
    Chat,
    Group,
    /// Uploads.
    File,
    Sticker,
    Reaction,
    /// Labels and archived conversations.
    Label,
    /// Reminders and notes of a conversation.
    Board,
    /// What two people have pinned in their conversation.
    FriendBoard,
    /// Requests to become friends.
    Friend,
    /// The names we give to friends.
    Alias,
    /// What was sent to groups.
    MediaStore,
    /// Turning speech into text.
    Ai,
    /// Texts that the user has prepared.
    Quick,
    /// Everything about a call but the sound.
    Call,
    /// The ids behind the numbers that phones with Android use.
    Numbers,
    /// What the phone is to restore.
    Backup,
    /// Messages that only the devices of two people can read.
    Sealed,
    /// The settings of the account, which are kept where one signs in.
    Account,
}

impl Service {
    /// Those in the service's list of addresses, which is all but `Account`.
    pub const ALL: [Self; 19] = [
        Self::Profile,
        Self::Conversation,
        Self::Chat,
        Self::Group,
        Self::File,
        Self::Sticker,
        Self::Reaction,
        Self::Label,
        Self::Board,
        Self::FriendBoard,
        Self::Friend,
        Self::Alias,
        Self::MediaStore,
        Self::Ai,
        Self::Quick,
        Self::Call,
        Self::Numbers,
        Self::Backup,
        Self::Sealed,
    ];

    /// How the service calls it in its list of addresses.
    pub fn name(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Conversation => "conversation",
            Self::Chat => "chat",
            Self::Group => "group",
            Self::File => "file",
            Self::Sticker => "sticker",
            Self::Reaction => "reaction",
            Self::Label => "label",
            Self::Board => "group_board",
            Self::FriendBoard => "friend_board",
            Self::Friend => "friend",
            Self::Alias => "alias",
            Self::MediaStore => "media_store",
            Self::Ai => "ai_features",
            Self::Quick => "quick_message",
            Self::Call => "voice_call",
            Self::Numbers => "zwid",
            Self::Backup => "backuppcmobile",
            Self::Sealed => "chat_e2e",
            Self::Account => "auth",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Endpoints {
    pub auth: Url,
    pub sockets: Vec<Url>,
    /// In the order in which they should be tried. Never empty for a listed service.
    pub services: HashMap<Service, Vec<Url>>,
}

pub struct AuthorizedSession {
    pub remote_uid: String,
    pub display_name: String,
    /// The conversation with oneself, if the service has told.
    pub notes_id: Option<String>,
    pub key: SessionKey,
    pub credentials: Credentials,
    pub endpoints: Endpoints,
    pub identity: DeviceIdentity,
    pub profile: SessionProfile,
}
