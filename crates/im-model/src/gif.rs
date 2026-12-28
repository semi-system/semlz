/// A moving picture that the service offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gif {
    pub url: String,
    /// One that stands still.
    pub preview: String,
    pub width: u32,
    pub height: u32,
}
