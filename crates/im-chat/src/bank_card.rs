//! Bank cards come as a page that the service has drawn: see `contract/pages/bank_card.html`.
//! Only the words are taken from it. Nothing in it is run or shown as it is.

/// What someone needs in order to send money there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BankCard {
    pub bank: String,
    pub number: String,
    /// Often left out.
    pub holder: String,
    /// Six digits that name the bank between banks. Empty if the page does not tell.
    pub bin: String,
}

const LONGEST: usize = 256 << 10;

/// `None` without a bank or a number, or if these do not look like one.
pub fn parse_bank_card(page: &str) -> Option<BankCard> {
    if page.len() > LONGEST {
        return None;
    }
    let card = &page[page.find(r#"id="vw_card""#)?..];
    // The number ends the part with the names, and explanations follow it.
    let (names, rest) = card.split_at(card.find("number_text")?);
    let mut names = texts(names, "normal_text");
    let number = texts(rest, "number_text").next()?;
    let number: String = number.chars().filter(|c| !c.is_whitespace()).collect();
    if number.is_empty() || number.len() > 19 || !number.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return None;
    }
    let bin = page
        .find(r#"id="bank_bin""#)
        .and_then(|at| text_at(&page[at..]));
    let bin = bin.filter(|bin| bin.len() == 6 && bin.bytes().all(|b| b.is_ascii_digit()));
    Some(BankCard {
        bank: names.next()?,
        holder: names.next().unwrap_or_default(),
        number,
        bin: bin.unwrap_or_default(),
    })
}

/// What stands in the elements of this class, as far as it is not empty.
fn texts<'a>(page: &'a str, class: &'a str) -> impl Iterator<Item = String> + 'a {
    page.match_indices(class)
        .filter_map(|(at, _)| text_at(&page[at..]))
}

/// From inside a tag to the next one.
fn text_at(page: &str) -> Option<String> {
    let text = page.split_once('>')?.1.split('<').next()?;
    let text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

impl BankCard {
    /// What a VietQR code for this account says, after the standard of NAPAS, which every banking
    /// application in Vietnam reads. `None` if the bank cannot be told.
    pub fn code(&self) -> Option<String> {
        if self.bin.is_empty() {
            return None;
        }
        let field = |id: &str, value: &str| format!("{id}{:02}{value}", value.len());
        let account = field("00", &self.bin) + &field("01", &self.number);
        let place = field("00", "A000000727") + &field("01", &account) + &field("02", "QRIBFTTA");
        let code = field("00", "01")
            + &field("01", "11")
            + &field("38", &place)
            + &field("53", "704")
            + &field("58", "VN")
            + "6304";
        Some(format!("{code}{:04X}", checksum(code.as_bytes())))
    }
}

/// CRC-16/CCITT-FALSE.
fn checksum(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xffff, |sum, byte| {
        (0..8).fold(sum ^ (u16::from(*byte) << 8), |sum, _| {
            if sum & 0x8000 == 0 {
                sum << 1
            } else {
                (sum << 1) ^ 0x1021
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = include_str!("../../../contract/pages/bank_card.html");

    #[test]
    fn the_recorded_page_is_understood() {
        let card = parse_bank_card(PAGE).unwrap();
        let expected = BankCard {
            bank: "Ngân hàng Mẫu".into(),
            number: "100000000001".into(),
            holder: String::new(),
            bin: "970400".into(),
        };
        assert_eq!(card, expected);
    }

    #[test]
    fn a_holder_is_shown_and_signs_are_spelled_out() {
        let page = PAGE.replace(
            "Ngân hàng Mẫu</p>",
            "A&amp;B</p><p class=\"normal_text x\"> TRAN  THI B </p>",
        );
        let card = parse_bank_card(&page).unwrap();
        assert_eq!((&*card.bank, &*card.holder), ("A&B", "TRAN THI B"));
    }

    #[test]
    fn what_is_no_card_gives_none() {
        assert_eq!(parse_bank_card("<p>xin chào</p>"), None);
        assert_eq!(
            parse_bank_card(&PAGE.replace("100000000001", "12;34")),
            None
        );
        assert_eq!(parse_bank_card(&PAGE.replace("100000000001", "")), None);
        let unknown = parse_bank_card(&PAGE.replace("970400", "97")).unwrap();
        assert_eq!((&*unknown.bin, unknown.code()), ("", None));
    }

    #[test]
    fn the_code_follows_the_standard() {
        // The checksum of the standard's own test word.
        assert_eq!(checksum(b"123456789"), 0x29b1);
        let code = parse_bank_card(PAGE).unwrap().code().unwrap();
        let (body, sum) = code.split_at(code.len() - 4);
        assert_eq!(
            body,
            "00020101021138560010A0000007270126000697040001121000000000010208QRIBFTTA53037045802VN6304"
        );
        assert_eq!(sum, format!("{:04X}", checksum(body.as_bytes())));
    }
}
