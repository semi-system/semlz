/// Words under which the service offers moving pictures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GifTopic {
    /// In Vietnamese and in English.
    pub name: String,
    pub english: String,
    /// What to look for.
    pub words: String,
}

/// A moving picture that the service offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gif {
    pub url: String,
    /// One that stands still.
    pub preview: String,
    pub width: u32,
    pub height: u32,
}
