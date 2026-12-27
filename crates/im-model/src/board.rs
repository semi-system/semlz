/// One answer to choose in a poll.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PollOption {
    pub id: i64,
    pub text: String,
    pub votes: u32,
    /// Whether we chose it.
    pub ours: bool,
    /// The ids of the others who did, unless the poll hides them.
    pub voters: Vec<String>,
}

/// A question to everyone in a group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Poll {
    pub id: i64,
    pub question: String,
    pub options: Vec<PollOption>,
    /// How many people have chosen something.
    pub voters: u32,
    pub rules: PollRules,
    pub closed: bool,
    /// Whether we asked.
    pub ours: bool,
    pub created_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // They have nothing to do with each other.
pub struct PollRules {
    /// More than one answer can be chosen.
    pub several: bool,
    /// Everyone can add answers.
    pub extendable: bool,
    /// Nobody learns who chose what.
    pub anonymous: bool,
    /// The result is only shown to those who have chosen.
    pub hidden: bool,
    /// When it ends by itself, or 0.
    pub closes_ms: i64,
}

/// Something written on the board of a group, where it stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub text: String,
    /// Who wrote it.
    pub creator: String,
    pub ours: bool,
    pub created_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardItem {
    Poll(Poll),
    Note(Note),
}
