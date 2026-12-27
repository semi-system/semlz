use std::path::{Path, PathBuf};

const LONGEST: usize = 120;
/// Names that Windows keeps for devices, whatever their ending.
const RESERVED: [&str; 6] = ["con", "prn", "aux", "nul", "com", "lpt"];

/// Turns a name that someone else chose into one that any system accepts as a plain file name.
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) || is_direction(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Windows drops these at the end, and a dot at the start hides a file elsewhere.
    let cleaned = cleaned
        .trim_start_matches(['.', ' '])
        .trim_end_matches(['.', ' ']);
    let (stem, ending) = split(cleaned);
    let reserved = RESERVED.iter().any(|word| {
        let rest = stem.to_ascii_lowercase();
        rest.strip_prefix(word).is_some_and(|rest| {
            rest.is_empty()
                || (word.len() == 3 && rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
        })
    });
    let ending: String = ending.chars().take(16).collect();
    let room = LONGEST - ending.chars().count();
    let stem: String = stem.chars().take(room).collect();
    match (stem.is_empty(), reserved) {
        (true, _) => format!("tep{ending}"),
        (_, true) => format!("_{stem}{ending}"),
        _ => format!("{stem}{ending}"),
    }
}

/// Characters that turn the reading direction can make "exe.pdf" out of "fdp.exe".
fn is_direction(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A path in the folder that nothing uses yet: "a.pdf", "a (2).pdf" and so on.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let name = safe_name(name);
    let (stem, ending) = split(&name);
    let candidates = std::iter::once(folder.join(&name))
        .chain((2..10_000).map(|n| folder.join(format!("{stem} ({n}){ending}"))));
    let mut last = folder.join(&name);
    for candidate in candidates {
        if !candidate.exists() {
            return candidate;
        }
        last = candidate;
    }
    last
}

/// The name before its last dot, and the rest with the dot.
fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    }
}
