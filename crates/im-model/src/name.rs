/// The name of the conversation with oneself. The interface puts its own words in place of it.
pub const OWN_NOTES: &str = "\u{1}notes";

/// A name that others chose, without what cannot be seen: control characters, and marks that turn the
/// direction of writing. So nobody can call themselves [`OWN_NOTES`].
pub fn clean_name(name: &str) -> String {
    let turns = |c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let seen: String = name
        .chars()
        .filter(|c| !c.is_control() && !turns(*c))
        .collect();
    seen.trim().to_owned()
}
