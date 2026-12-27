//! Tells the other side which packets have come and when, so that it learns how fast the way is. Without this it
//! sends its picture as if the way were a bad one. The form is that of "RTP Extensions for Transport-wide Congestion
//! Control" (draft-holmer-rmcat-transport-wide-cc-extensions-01).

use std::collections::BTreeMap;

/// Of time in a report, in µs: where it begins, and between packets.
const BEGINS_AT: u64 = 64_000;
const STEP: i64 = 250;
/// So many packets are in one report at most, so that it fits into one packet itself.
const COVERED: usize = 300;
/// Numbers that are further away are those of somebody who has begun again.
const FAR: i64 = 5000;

const MISSING: u16 = 0;
const SOON: u16 = 1;
const LATER: u16 = 2;

/// When packets have come, by the number that counts everything the other side sends.
#[derive(Default)]
pub struct Arrivals {
    times: BTreeMap<i64, u64>,
    highest: Option<i64>,
    /// The first number that no report has covered.
    next: i64,
    reports: u8,
}

impl Arrivals {
    /// `now_us` may count from any moment.
    pub fn note(&mut self, number: u16, now_us: u64) {
        let number = match self.highest {
            Some(highest) => {
                let ahead = i64::from(number.wrapping_sub(highest as u16) as i16);
                if ahead.abs() > FAR {
                    self.times.clear();
                    self.next = highest + ahead;
                }
                highest + ahead
            }
            None => {
                self.next = i64::from(number);
                i64::from(number)
            }
        };
        self.highest = Some(self.highest.map_or(number, |highest| highest.max(number)));
        if number < self.next {
            // It was said to be missing. Reports may overlap, so the next one puts that right.
            self.next = number;
        }
        self.times.entry(number).or_insert(now_us);
    }

    /// The report about everything since the last one, or `None` if nothing has come.
    pub fn report(&mut self, us: u32, them: u32) -> Option<Vec<u8>> {
        let first = *self.times.keys().next()?;
        let begin = self.next.min(first).max(first - COVERED as i64 / 2);
        let last = *self.times.keys().next_back()?;
        let end = last.min(begin + COVERED as i64 - 1);
        let covered: Vec<_> = (begin..=end)
            .map(|number| self.times.get(&number).copied())
            .collect();
        self.times = self.times.split_off(&(end + 1));
        self.next = end + 1;

        let start = covered.iter().flatten().next()? / BEGINS_AT;
        let mut time = (start * BEGINS_AT).cast_signed();
        let mut marks = Vec::with_capacity(covered.len());
        let mut deltas = Vec::with_capacity(covered.len());
        for came in &covered {
            let Some(came) = came else {
                marks.push(MISSING);
                continue;
            };
            let steps = (came.cast_signed() - time) / STEP;
            // What is rounded away must not add up.
            let steps = steps.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16;
            time += i64::from(steps) * STEP;
            if let Ok(small) = u8::try_from(steps) {
                marks.push(SOON);
                deltas.push(small);
            } else {
                marks.push(LATER);
                deltas.extend(steps.to_be_bytes());
            }
        }

        let mut body = Vec::with_capacity(20 + covered.len() * 3);
        body.extend(us.to_be_bytes());
        body.extend(them.to_be_bytes());
        body.extend((begin as u16).to_be_bytes());
        body.extend(u16::try_from(covered.len()).unwrap_or(0).to_be_bytes());
        body.extend(&(start as u32).to_be_bytes()[1..]);
        body.push(self.reports);
        self.reports = self.reports.wrapping_add(1);
        for chunk in chunks(&marks) {
            body.extend(chunk.to_be_bytes());
        }
        body.extend(deltas);
        let padding = (4 - body.len() % 4) % 4;
        if let Some(count) = u8::try_from(padding).ok().filter(|count| *count > 0) {
            body.resize(body.len() + padding, 0);
            *body.last_mut()? = count;
        }
        let words = u16::try_from(body.len() / 4).ok()?;
        let mut report = vec![0x80 | 0x20 * u8::from(padding > 0) | 15, 205];
        report.extend(words.to_be_bytes());
        report.extend(body);
        Some(report)
    }
}

/// Many of the same in one, and otherwise seven at a time.
fn chunks(mut marks: &[u16]) -> Vec<u16> {
    let mut chunks = Vec::new();
    while let Some(first) = marks.first() {
        let same = marks.iter().take_while(|mark| *mark == first).count();
        let taken = if same >= 7 || same == marks.len() {
            chunks.push(first << 13 | same as u16);
            same
        } else {
            let seven = marks.iter().take(7).enumerate();
            let bits = seven.map(|(place, mark)| mark << (12 - 2 * place));
            chunks.push(bits.fold(0xC000, |chunk, bits| chunk | bits));
            marks.len().min(7)
        };
        marks = &marks[taken..];
    }
    chunks
}
