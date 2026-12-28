/// Something that everyone in a conversation is reminded of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reminder {
    pub id: String,
    pub title: String,
    pub start_ms: i64,
    pub repeat: Repeat,
    /// Whether we made it.
    pub ours: bool,
    pub maker: String,
    /// How many of a group come, and how many do not.
    pub yes: u32,
    pub no: u32,
    /// Whether we come, once we have said so.
    pub answer: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Never,
    Daily,
    Weekly,
    Monthly,
}
