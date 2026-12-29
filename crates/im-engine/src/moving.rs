//! Moves the history straight to another computer in the same network. Nobody else takes part, and it does not matter
//! whether the service lets both be signed in at the same time.
//!
//! The computer that has it writes the file of [`crate::backup`], whose password is a code that somebody types into the
//! other one. That one finds the first by calling into the network, says the same code in a form that does not reveal it,
//! and gets the file. Whoever listens only sees what they cannot open: a code is one of 2^80.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use im_model::ErrorCode;
use sha2::{Digest, Sha256};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::time::{Instant, interval, timeout, timeout_at};
use zeroize::Zeroizing;

use crate::account::Account;
use crate::backup::Leftovers;

/// For both ways of asking. Not used by anything known.
const PORT: u16 = 47_653;
const ASKED: &[u8] = b"SemlzHistory1?";
const HERE: &[u8] = b"SemlzHistory1!";
/// How long somebody has for walking to the other computer.
const OFFERED_FOR: Duration = Duration::from_secs(20 * 60);
const FOUND_WITHIN: Duration = Duration::from_secs(12);
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);
const PIECE: usize = 256 << 10;
/// More than any account has.
const LARGEST: u64 = 64 << 30;
/// Of the bar: until it is written here, and until it has come there.
const WHOLE: u64 = 1000;
const WRITTEN: u64 = 200;
const COME: u64 = 500;

/// Without those that look like others.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const LENGTH: usize = 16;

/// What has to be typed into the other computer: four times four letters.
pub(crate) fn new_code() -> Result<String, ErrorCode> {
    let mut bytes = [0; LENGTH];
    getrandom::fill(&mut bytes).map_err(|_| ErrorCode::Internal)?;
    let letters = bytes.map(|byte| char::from(LETTERS[usize::from(byte % 32)]));
    let parts = letters
        .chunks(4)
        .map(|part| part.iter().collect::<String>());
    Ok(parts.collect::<Vec<_>>().join("-"))
}

/// As it was meant, however it was typed.
fn read_code(typed: &str) -> Option<Zeroizing<String>> {
    let letters = typed.chars().filter(char::is_ascii_alphanumeric);
    let letters = letters.map(|letter| match letter.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        letter => letter,
    });
    let code: Zeroizing<String> = Zeroizing::new(letters.collect());
    let is_good = code.len() == LENGTH && code.bytes().all(|letter| LETTERS.contains(&letter));
    is_good.then_some(code)
}

/// Shows that somebody knows the code.
fn question(code: &str) -> Vec<u8> {
    let sum = Sha256::new_with_prefix(b"Semlz history ").chain_update(code);
    [ASKED, &sum.finalize()].concat()
}

/// Where the others in the network can reach this computer. Nothing is sent to find out.
pub(crate) fn own_address() -> Option<Ipv4Addr> {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) if is_near(address) => Some(address),
        _ => None,
    }
}

/// Nobody from the internet gets an answer.
fn is_near(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_loopback() || address.is_link_local()
}

fn is_near_there(address: SocketAddr) -> bool {
    matches!(address.ip(), IpAddr::V4(address) if is_near(address))
}

fn lost<E>(_: E) -> ErrorCode {
    ErrorCode::Network
}

fn full<E>(_: E) -> ErrorCode {
    ErrorCode::Internal
}

/// Waits for whoever knows the code, and gives them the file.
struct Offer {
    calls: UdpSocket,
    door: TcpListener,
    question: Vec<u8>,
}

impl Offer {
    async fn open(code: &str, port: u16) -> Result<Self, ErrorCode> {
        let taken = |_| ErrorCode::Unavailable;
        let here = (Ipv4Addr::UNSPECIFIED, port);
        let door = TcpListener::bind(here).await.map_err(taken)?;
        let port = door.local_addr().map_err(taken)?.port();
        let calls = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).await;
        Ok(Self {
            calls: calls.map_err(taken)?,
            door,
            question: question(code),
        })
    }

    async fn give(&self, file: &Path, sent: impl Fn(u64, u64)) -> Result<(), ErrorCode> {
        let end = Instant::now() + OFFERED_FOR;
        let mut heard = [0; 64];
        loop {
            tokio::select! {
                call = self.calls.recv_from(&mut heard) => {
                    // On Windows an answer that nobody took comes back as an error of the next call.
                    if let Ok((length, from)) = call
                        && is_near_there(from)
                        && heard[..length] == self.question
                    {
                        let _ = self.calls.send_to(HERE, from).await;
                    }
                }
                guest = self.door.accept() => {
                    let Ok((guest, from)) = guest else { continue };
                    if !is_near_there(from) {
                        continue;
                    }
                    match self.serve(guest, file, &sent).await {
                        Ok(()) => return Ok(()),
                        Err(error) => log::info!("history: somebody came and did not get it: {error:?}"),
                    }
                }
                () = tokio::time::sleep_until(end) => return Err(ErrorCode::Timeout),
            }
        }
    }

    async fn serve(
        &self,
        mut guest: TcpStream,
        file: &Path,
        sent: impl Fn(u64, u64),
    ) -> Result<(), ErrorCode> {
        let mut asked = vec![0; self.question.len()];
        let read = timeout(ANSWERS_WITHIN, guest.read_exact(&mut asked)).await;
        read.map_err(lost)?.map_err(lost)?;
        if asked != self.question {
            return Err(ErrorCode::Rejected);
        }
        let mut file = File::open(file).await.map_err(full)?;
        let all = file.metadata().await.map_err(full)?.len();
        guest.write_u64(all).await.map_err(lost)?;
        let (mut done, mut piece) = (0, vec![0; PIECE]);
        while done < all {
            let length = file.read(&mut piece).await.map_err(full)?;
            if length == 0 {
                return Err(ErrorCode::Internal);
            }
            let written = timeout(ANSWERS_WITHIN, guest.write_all(&piece[..length])).await;
            written.map_err(lost)?.map_err(lost)?;
            done += length as u64;
            sent(done, all);
        }
        // Whoever has everything says so.
        let read = timeout(ANSWERS_WITHIN, guest.read_u8()).await;
        read.map_err(lost)?.map_err(lost)?;
        Ok(())
    }
}

/// Calls into the network until the computer with the history answers.
async fn find(question: &[u8], to: SocketAddr) -> Result<SocketAddr, ErrorCode> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await;
    let socket = socket.map_err(lost)?;
    socket.set_broadcast(true).map_err(lost)?;
    let end = Instant::now() + FOUND_WITHIN;
    let mut again = interval(Duration::from_millis(500));
    let mut heard = [0; 64];
    loop {
        tokio::select! {
            _ = again.tick() => {
                let _ = socket.send_to(question, to).await;
            }
            answer = timeout_at(end, socket.recv_from(&mut heard)) => match answer {
                Err(_) => return Err(ErrorCode::NotFound),
                Ok(Ok((length, from))) if heard[..length] == *HERE && is_near_there(from) => {
                    return Ok(from);
                }
                Ok(_) => {}
            }
        }
    }
}

async fn fetch(
    question: &[u8],
    from: SocketAddr,
    into: &Path,
    come: impl Fn(u64, u64),
) -> Result<(), ErrorCode> {
    let host = timeout(ANSWERS_WITHIN, TcpStream::connect(from)).await;
    let mut host = host.map_err(lost)?.map_err(lost)?;
    host.write_all(question).await.map_err(lost)?;
    // Whoever does not like the code says nothing.
    let all = timeout(ANSWERS_WITHIN, host.read_u64()).await;
    let all = all.map_err(lost)?.map_err(|_| ErrorCode::Rejected)?;
    if all > LARGEST {
        return Err(ErrorCode::Rejected);
    }
    let mut file = File::create(into).await.map_err(full)?;
    let (mut done, mut piece) = (0, vec![0; PIECE]);
    while done < all {
        let wanted = usize::try_from(all - done).unwrap_or(PIECE).min(PIECE);
        let length = timeout(ANSWERS_WITHIN, host.read(&mut piece[..wanted])).await;
        let length = length.map_err(lost)?.map_err(lost)?;
        if length == 0 {
            return Err(ErrorCode::Network);
        }
        file.write_all(&piece[..length]).await.map_err(full)?;
        done += length as u64;
        come(done, all);
    }
    file.flush().await.map_err(full)?;
    let _ = host.write_u8(1).await;
    Ok(())
}

impl Account {
    /// Tells how many messages the other computer got.
    pub(crate) async fn offer_history(
        &self,
        code: &str,
        progressed: impl Fn(u64, u64) + Clone + Send + 'static,
    ) -> Result<u64, ErrorCode> {
        let code = read_code(code).ok_or(ErrorCode::Rejected)?;
        // Nobody writes a file for long and then learns that nobody can come.
        let offer = Offer::open(&code, PORT).await?;
        let files = Leftovers([self.folder.join("for-another-computer")]);
        let tell = progressed.clone();
        let written = move |done: u64, all: u64| tell(done * WRITTEN / all.max(1), WHOLE);
        let count = self.back_up(&files.0[0], &code, written).await?;
        if count == 0 {
            return Err(ErrorCode::NotFound);
        }
        let sent = |done: u64, all: u64| {
            let share = done.saturating_mul(WHOLE - WRITTEN) / all.max(1);
            progressed(WRITTEN + share, WHOLE);
        };
        offer.give(&files.0[0], sent).await?;
        Ok(count)
    }

    /// `address` is only needed if the other computer cannot be found.
    pub(crate) async fn fetch_history(
        &self,
        code: &str,
        address: &str,
        progressed: impl Fn(u64, u64),
    ) -> Result<u64, ErrorCode> {
        self.session()?;
        let code = read_code(code).ok_or(ErrorCode::Rejected)?;
        let question = question(&code);
        let from = if address.trim().is_empty() {
            find(&question, (Ipv4Addr::BROADCAST, PORT).into()).await?
        } else {
            let address: Ipv4Addr = address.trim().parse().map_err(|_| ErrorCode::NotFound)?;
            if !is_near(address) {
                return Err(ErrorCode::NotFound);
            }
            (address, PORT).into()
        };
        let files: Leftovers<1> = Leftovers([self.folder.join("from-another-computer")]);
        let file: PathBuf = files.0[0].clone();
        let come = |done: u64, all: u64| {
            progressed(done.saturating_mul(COME) / all.max(1), WHOLE);
        };
        fetch(&question, from, &file, come).await?;
        let taken = |done: u64, all: u64| {
            progressed(COME + done * (WHOLE - COME) / all.max(1), WHOLE);
        };
        self.take_in(file, code, taken).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_read_however_it_was_typed() {
        let code = new_code().unwrap();
        assert_eq!(code.len(), LENGTH + 3);
        let plain = read_code(&code).unwrap();
        assert_eq!(*plain, code.replace('-', ""));
        assert_eq!(
            read_code(&code.to_lowercase().replace('-', "  ")),
            Some(plain)
        );
        assert_eq!(
            *read_code("oooo-iiii-llll-2345").unwrap(),
            "0000111111112345"
        );
        for wrong in ["", "ABCD", "ABCD-EFGH-JKMN-PQRU", "ABCD-EFGH-JKMN-PQRST"] {
            assert_eq!(read_code(wrong), None, "{wrong}");
        }
        assert_ne!(new_code().unwrap(), code);
    }

    #[test]
    fn only_the_same_network_is_near() {
        for near in [
            "192.168.1.5",
            "10.0.0.1",
            "172.16.9.9",
            "169.254.1.1",
            "127.0.0.1",
        ] {
            assert!(is_near(near.parse().unwrap()), "{near}");
        }
        for far in ["8.8.8.8", "100.64.0.1", "0.0.0.0", "255.255.255.255"] {
            assert!(!is_near(far.parse().unwrap()), "{far}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn whoever_knows_the_code_finds_the_file_and_gets_it_whole() {
        let folder = tempfile::tempdir().unwrap();
        let (here, there) = (folder.path().join("a"), folder.path().join("b"));
        let content: Vec<u8> = (0..700_000_u32).map(|n| (n % 251) as u8).collect();
        std::fs::write(&here, &content).unwrap();
        let offer = Offer::open("CODE", 0).await.unwrap();
        let port = offer.door.local_addr().unwrap().port();
        let given = tokio::spawn(async move { offer.give(&here, |_, _| {}).await });
        let near = SocketAddr::from((Ipv4Addr::LOCALHOST, port));

        let wrong = question("OTHER");
        let refused = fetch(&wrong, near, &there, |_, _| {}).await;
        assert_eq!(refused, Err(ErrorCode::Rejected));
        assert!(!there.exists());

        let right = question("CODE");
        assert_eq!(find(&right, near).await, Ok(near));
        fetch(&right, near, &there, |_, _| {}).await.unwrap();
        assert_eq!(std::fs::read(&there).unwrap(), content);
        assert_eq!(given.await.unwrap(), Ok(()));
        // Only once.
        assert_eq!(
            fetch(&right, near, &there, |_, _| {}).await,
            Err(ErrorCode::Network)
        );
    }
}
