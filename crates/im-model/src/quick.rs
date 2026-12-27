/// A text that the user has prepared, and the word that finds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuickMessage {
    /// 0 for a new one.
    pub id: i64,
    pub keyword: String,
    pub text: String,
}
