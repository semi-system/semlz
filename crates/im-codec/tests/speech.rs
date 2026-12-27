use im_codec::{SPEECH_FRAME, SPEECH_RATE, Speech, SpeechDecoder, SpeechFrame};

/// Something like a voice: a pitch that glides, with overtones, in uneven syllables, and hissing between them
/// if it is to `hiss`.
fn voice_like(frames: usize, pitch: f32, hiss: f32) -> Vec<f32> {
    let mut phase = 0.0_f32;
    let mut state = 0x9E37_79B9_7F4A_7C15_u64 ^ u64::from(pitch.to_bits());
    let one = |at: usize| {
        let t = at as f32 / SPEECH_RATE as f32;
        phase = (phase + pitch * (1.0 + 0.1 * (t * 2.0).sin()) / SPEECH_RATE as f32).fract();
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let noise = state as f32 / u64::MAX as f32 * 2.0 - 1.0;
        let syllable = ((t * 7.0).sin() * (t * 1.9 + 1.0).sin()).max(0.0);
        let between = ((t * 7.0 + 2.0).sin() - 0.7).max(0.0) * hiss;
        let tone = |over: usize| (std::f32::consts::TAU * phase * over as f32).sin() / over as f32;
        0.2 * syllable * (1..12).map(tone).sum::<f32>() + between * noise
    };
    (0..frames * SPEECH_FRAME).map(one).collect()
}

fn voice(frames: usize, pitch: f32) -> Vec<f32> {
    voice_like(frames, pitch, 0.3)
}

fn speech() -> Speech {
    Speech::load().expect("the libraries that tools/build_voice.sh makes")
}

fn frames(samples: &[f32]) -> impl Iterator<Item = &SpeechFrame> {
    samples.as_chunks().0.iter()
}

fn loudness_db(samples: &[f32]) -> f32 {
    let sum: f32 = samples.iter().map(|sample| sample * sample).sum();
    10.0 * (sum / samples.len() as f32 + 1e-12).log10()
}

/// How alike two sounds are if one may come a little later, from 0 to 1.
fn likeness(a: &[f32], b: &[f32]) -> f32 {
    let at = |shift: usize| {
        let (a, b) = (&a[..a.len() - shift], &b[shift..]);
        let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f32>();
        dot(a, b) / (dot(a, a) * dot(b, b)).sqrt().max(1e-9)
    };
    (0..400).map(at).fold(0.0, f32::max)
}

#[test]
fn a_voice_is_the_same_after_the_way() {
    let said = voice(100, 140.0);
    let mut encoder = speech().encoder().unwrap();
    let mut decoder = speech().decoder().unwrap();
    let packets: Vec<_> = frames(&said).map(|frame| encoder.encode(frame)).collect();
    let bytes: usize = packets.iter().map(Vec::len).sum();
    assert!(packets.iter().all(|packet| !packet.is_empty()));
    assert!(
        (2000..8000).contains(&bytes),
        "{bytes} bytes in two seconds"
    );
    let heard: Vec<f32> = packets.iter().flat_map(|p| decoder.decode(p)).collect();
    // It keeps what can be heard, and not every single wave, least of all of a hiss.
    let likeness = likeness(&said, &heard);
    assert!(likeness > 0.7, "{likeness}");
    let louder = loudness_db(&heard) - loudness_db(&said);
    assert!(louder.abs() < 2.0, "{louder} dB louder");
}

#[test]
fn a_missing_packet_leaves_no_hole() {
    // Without hissing, which nobody could guess wave by wave.
    let said = voice_like(100, 140.0, 0.0);
    let mut encoder = speech().encoder().unwrap();
    encoder.expect_loss(20);
    let packets: Vec<_> = frames(&said).map(|frame| encoder.encode(frame)).collect();
    // Every fifth one is lost. How alike is what stands in its place?
    let lost = |n: usize| n % 5 == 3;
    let hear = |instead: fn(&mut SpeechDecoder, &[u8]) -> SpeechFrame| {
        let mut decoder = speech().decoder().unwrap();
        let heard = packets.iter().enumerate().flat_map(|(n, packet)| {
            if lost(n) {
                instead(&mut decoder, packets.get(n + 1).map_or(&[], Vec::as_slice))
            } else {
                decoder.decode(packet)
            }
        });
        likeness(&said, &heard.collect::<Vec<_>>())
    };
    let silent = hear(|_, _| [0.0; SPEECH_FRAME]);
    let guessed = hear(|decoder, _| decoder.conceal());
    let recovered = hear(SpeechDecoder::recover);
    assert!(guessed > silent, "{guessed} instead of {silent}");
    assert!(recovered > guessed, "{recovered} instead of {guessed}");
}

#[test]
fn nonsense_from_a_stranger_is_only_a_noise() {
    let mut decoder = speech().decoder().unwrap();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    for round in 0..5000_usize {
        let packet: Vec<u8> = (0..round % 300)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()[0]
            })
            .collect();
        for frame in [decoder.decode(&packet), decoder.recover(&packet)] {
            assert!(frame.iter().all(|sample| sample.is_finite()));
        }
    }
}

/// The loudspeaker plays, the microphone hears it 80 ms later from two walls, and then somebody speaks.
#[test]
fn the_other_side_does_not_hear_itself() {
    const SECOND: usize = 50;
    let far = voice(20 * SECOND, 120.0);
    let mut near = voice(20 * SECOND, 210.0);
    let speaks_from = 12 * SECOND * SPEECH_FRAME;
    near[..speaks_from].fill(0.0);
    let late = |at: usize, by: usize, loud: f32| if at < by { 0.0 } else { far[at - by] * loud };
    let echo: Vec<f32> = (0..far.len())
        .map(|at| late(at, 1280, 0.5) + late(at, 1500, -0.2))
        .collect();
    let mut cleaner = speech().cleaner().unwrap();
    let mut sent = Vec::new();
    for ((played, echo), near) in frames(&far).zip(frames(&echo)).zip(frames(&near)) {
        let mut heard: SpeechFrame = std::array::from_fn(|at| echo[at] + near[at]);
        cleaner.clean(played, &mut heard);
        sent.extend(heard);
    }
    let alone = 5 * SECOND * SPEECH_FRAME..speaks_from;
    let less = loudness_db(&echo[alone.clone()]) - loudness_db(&sent[alone]);
    assert!(less > 25.0, "the echo is only {less} dB quieter");
    let both = speaks_from + SECOND * SPEECH_FRAME..far.len();
    let kept = loudness_db(&sent[both.clone()]) - loudness_db(&near[both]);
    assert!(
        (-9.0..9.0).contains(&kept),
        "the voice here changed by {kept} dB"
    );
}
