//! Reads documents from strangers, in a process that may do nothing else. A document can be made to take over whatever
//! reads it. Here it finds no messages, no session and no way out.
//!
//! All numbers are 32 bits long, the lowest byte first. Its input is the length of the document, the document, and then
//! questions of three numbers: 0 for a picture or 1 for the words, the page, and the width of the picture. It says how
//! many pages there are, or a negative number if there is nothing to show, and the width and height of each. Every answer
//! begins with the first two numbers of its question. A picture follows with its width, its height and four bytes for each
//! point; words with their number, and each with its line, its place and its letters after their length.

// It has no window of its own on Windows either.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::{self, Read, Write};
use std::process::ExitCode;

use im_pdf::{Document, PdfError, jail};

const LARGEST: usize = 200 << 20;
const UNREADABLE: i32 = -1;
const LOCKED: i32 = -2;
const NO_JAIL: i32 = -3;

fn main() -> ExitCode {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    if !jail::lock_down() {
        let _ = output.write_all(&NO_JAIL.to_le_bytes());
        return ExitCode::FAILURE;
    }
    #[cfg(feature = "test-hooks")]
    if std::env::args().any(|argument| argument == "--escape") {
        try_to_escape(&mut output);
        return ExitCode::SUCCESS;
    }
    match serve(&mut input, &mut output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE, // Nobody is there any more.
    }
}

fn number(input: &mut impl Read) -> io::Result<i32> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(i32::from_le_bytes(bytes))
}

fn serve(input: &mut impl Read, output: &mut impl Write) -> io::Result<()> {
    let size = usize::try_from(number(input)?).unwrap_or(0);
    let mut bytes = Vec::new();
    if (1..=LARGEST).contains(&size) {
        input.take(size as u64).read_to_end(&mut bytes)?;
    }
    let document = match Document::open(bytes) {
        Ok(document) => document,
        Err(error) => {
            let why = if error == PdfError::Locked {
                LOCKED
            } else {
                UNREADABLE
            };
            return output.write_all(&why.to_le_bytes());
        }
    };
    let sizes = document.sizes();
    let mut told = Vec::from((sizes.len() as i32).to_le_bytes());
    for (width, height) in sizes {
        told.extend(width.to_le_bytes());
        told.extend(height.to_le_bytes());
    }
    output.write_all(&told)?;
    output.flush()?;

    let painter = document.painter();
    while let Ok(what) = number(input) {
        let (page, width) = (number(input)?, number(input)?);
        let place = usize::try_from(page).unwrap_or(usize::MAX);
        let mut answer = Vec::from(what.to_le_bytes());
        answer.extend(page.to_le_bytes());
        if what == 0 {
            let picture = u16::try_from(width)
                .ok()
                .and_then(|width| painter.draw(place, width));
            let picture = picture.unwrap_or_default();
            answer.extend(i32::from(picture.width).to_le_bytes());
            answer.extend(i32::from(picture.height).to_le_bytes());
            answer.extend(picture.points);
        } else {
            let words = document.words(place);
            answer.extend((words.len() as i32).to_le_bytes());
            for word in words {
                answer.extend(word.line.to_le_bytes());
                for part in [word.x, word.y, word.width, word.height] {
                    answer.extend(part.to_le_bytes());
                }
                answer.extend((word.text.len() as i32).to_le_bytes());
                answer.extend(word.text.as_bytes());
            }
        }
        output.write_all(&answer)?;
        output.flush()?;
    }
    Ok(())
}

/// What somebody would try who has taken over this process.
#[cfg(feature = "test-hooks")]
fn try_to_escape(output: &mut impl Write) {
    let mut say = |what: &str, worked: bool| {
        let _ = writeln!(
            output,
            "{what} {}",
            if worked { "worked" } else { "refused" }
        );
    };
    let own = std::env::temp_dir().join("semlz-escape.txt");
    say("write", std::fs::write(own, "x").is_ok());
    say(
        "program",
        std::process::Command::new(if cfg!(windows) {
            "cmd.exe"
        } else {
            "/bin/true"
        })
        .spawn()
        .is_ok(),
    );
    if cfg!(unix) {
        say("read", std::fs::read("/etc/passwd").is_ok());
        say("network", std::net::UdpSocket::bind("127.0.0.1:0").is_ok());
    }
}
