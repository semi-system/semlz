//! Documents made here by hand, so that everything in them is known.

use std::io::{Read, Write};
use std::process::{Command, Stdio};

use im_pdf::{Document, PdfError};

/// One page for each of the contents, 200 points wide and 300 high.
fn document(pages: &[&str]) -> Vec<u8> {
    let kids: Vec<_> = (0..pages.len())
        .map(|n| format!("{} 0 R", 4 + n * 2))
        .collect();
    let mut objects = vec![
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        format!(
            "<</Type/Pages/Kids[{}]/Count {}>>",
            kids.join(" "),
            pages.len()
        ),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_owned(),
    ];
    for (n, content) in pages.iter().enumerate() {
        objects.push(format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]/Contents {} 0 R/Resources<</Font<</F1 3 0 R>>>>>>",
            5 + n * 2
        ));
        objects.push(format!(
            "<</Length {}>>stream\n{content}\nendstream",
            content.len()
        ));
    }
    let mut whole = "%PDF-1.4\n".to_owned();
    let mut places = Vec::new();
    for (n, object) in objects.iter().enumerate() {
        places.push(whole.len());
        whole += &format!("{} 0 obj{object}endobj\n", n + 1);
    }
    let table = whole.len();
    whole += &format!("xref\n0 {}\n0000000000 65535 f \n", places.len() + 1);
    for place in &places {
        whole += &format!("{place:010} 00000 n \n");
    }
    whole += &format!(
        "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF",
        places.len() + 1
    );
    whole.into_bytes()
}

const BLUE: &str = "0 0 1 rg 0 150 200 150 re f";
const LETTERS: &str = "BT /F1 20 Tf 20 200 Td (Hello wide world) Tj 0 -40 Td (second line) Tj ET";

#[test]
fn a_page_becomes_a_picture_of_the_wanted_width() {
    let document = Document::open(document(&[BLUE, LETTERS])).unwrap();
    assert_eq!(document.sizes(), [(200.0, 300.0); 2]);
    let painter = document.painter();
    for width in [1, 100, 333, 1000] {
        let picture = painter.draw(0, width).unwrap();
        assert_eq!(
            (picture.width, picture.height),
            (width, (f32::from(width) * 1.5) as u16)
        );
        assert_eq!(
            picture.points.len(),
            usize::from(picture.width) * usize::from(picture.height) * 4
        );
    }
    let picture = painter.draw(0, 100).unwrap();
    let at = |x: usize, y: usize| &picture.points[(y * 100 + x) * 4..][..3];
    assert_eq!(
        (at(50, 20), at(50, 120)),
        (&[255, 0, 0][..], &[255, 255, 255][..])
    );
    assert_eq!(painter.draw(2, 100), None);
    assert_eq!(painter.draw(0, 0), None);
    assert_eq!(painter.draw(0, 4001), None);
}

#[test]
fn letters_become_words_and_lines() {
    let document = Document::open(document(&[BLUE, LETTERS])).unwrap();
    assert!(document.words(0).is_empty() && document.words(7).is_empty());
    let words = document.words(1);
    let told: Vec<_> = words.iter().map(|word| (&*word.text, word.line)).collect();
    assert_eq!(
        told,
        [
            ("Hello", 0),
            ("wide", 0),
            ("world", 0),
            ("second", 1),
            ("line", 1)
        ]
    );
    let hello = &words[0];
    assert!((hello.x - 0.1).abs() < 0.01, "{hello:?}");
    // It stands at 200 of 300 from below, and reaches up.
    assert!(
        hello.y < 1.0 / 3.0 && hello.y + hello.height > 1.0 / 3.0,
        "{hello:?}"
    );
    assert!(words[1].x > hello.x + hello.width);
}

#[test]
fn what_is_no_document_is_refused() {
    let good = document(&[BLUE]);
    for bytes in [&b""[..], b"hello", &[0; 100_000], &good[..40]] {
        assert_eq!(
            Document::open(bytes.to_vec()).err(),
            Some(PdfError::Unreadable)
        );
    }
}

fn program() -> Command {
    let mut program = Command::new(env!("CARGO_BIN_EXE_im-pdf"));
    program.stdin(Stdio::piped()).stdout(Stdio::piped());
    program
}

#[test]
fn the_program_answers_while_it_is_shut_in() {
    let bytes = document(&[BLUE, LETTERS]);
    let mut child = program().spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    input
        .write_all(&(bytes.len() as i32).to_le_bytes())
        .unwrap();
    input.write_all(&bytes).unwrap();
    let mut next = |count: usize| {
        let mut bytes = vec![0; count];
        output.read_exact(&mut bytes).unwrap();
        bytes
    };
    let number = |bytes: Vec<u8>| i32::from_le_bytes(bytes.try_into().unwrap());
    assert_eq!(number(next(4)), 2);
    next(16);
    let mut ask = |question: [i32; 3]| {
        for part in question {
            input.write_all(&part.to_le_bytes()).unwrap();
        }
    };
    ask([0, 0, 100]);
    assert_eq!([0; 4].map(|_: i32| number(next(4))), [0, 0, 100, 150]);
    assert_eq!(next(100 * 150 * 4)[..3], [255, 0, 0]);
    ask([1, 1, 0]);
    assert_eq!([0; 3].map(|_: i32| number(next(4))), [1, 1, 5]);
    next(20);
    assert_eq!(number(next(4)), 5);
    assert_eq!(next(5), b"Hello");
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[cfg(feature = "test-hooks")]
#[test]
fn whoever_takes_over_the_program_is_shut_in() {
    let said = program().arg("--escape").output().unwrap();
    let said = String::from_utf8(said.stdout).unwrap();
    assert!(
        said.contains("write refused") && said.contains("program refused"),
        "{said}"
    );
    assert!(!said.contains("worked"), "{said}");
}
