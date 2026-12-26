use std::fmt::Write;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Lower case without accents, so that "duong" finds "Đường".
pub(crate) fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'đ' { 'd' } else { c })
        .collect()
}

/// Turns what a person typed into a full-text query, or `None` if it has no letters or digits.
/// Every word is quoted, so nothing typed can act as query syntax.
pub(crate) fn match_expression(query: &str) -> Option<String> {
    let mut expression = String::new();
    for word in fold(query)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let _ = write!(expression, "\"{word}\"* ");
    }
    (!expression.is_empty()).then_some(expression)
}
