/// What the service tells about a page, without us going there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkPreview {
    pub url: String,
    pub title: String,
    pub description: String,
    /// The name of the host.
    pub site: String,
    /// Only ever an address of the service. Empty if there is none.
    pub picture: String,
}
