//! What rekordbox knows about a track. The layouts come from
//! https://djl-analysis.deepsymmetry.org.

use serde::Serialize;

/// Slices of `Track::detail` for each second.
pub const DETAIL_PER_SECOND: u32 = 150;

// Far more than any track has. They keep damaged data from filling up the memory and the screen.
const MAX_DETAIL: usize = DETAIL_PER_SECOND as usize * 3600 * 4;
const MAX_OVERVIEW: usize = 4096;
const MAX_BEATS: usize = 100_000;
const MAX_PHRASES: usize = 500;

/// One slice of a waveform as red, green, blue and height, each from 0 to 255.
pub type Slice = [u8; 4];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub length_ms: u32,
    /// When each beat comes in milliseconds, and its place in the bar from 1 to 4.
    pub beats: Vec<(u32, u8)>,
    /// Empty when rekordbox did not analyze them.
    pub phrases: Vec<Phrase>,
    /// The whole track in about a thousand slices.
    #[serde(skip)]
    pub overview: Vec<Slice>,
    #[serde(skip)]
    pub detail: Vec<Slice>,
}

/// A part of the track, such as the chorus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Phrase {
    pub name: &'static str,
    pub from_ms: u32,
    pub to_ms: u32,
}

impl Track {
    pub fn phrase(&self, ms: u32) -> Option<&Phrase> {
        let mut phrases = self.phrases.iter();
        phrases.find(|phrase| (phrase.from_ms..phrase.to_ms).contains(&ms))
    }
}

pub fn beats(data: &[u8]) -> Vec<(u32, u8)> {
    let (entries, _) = data.get(0x14..).unwrap_or_default().as_chunks::<16>();
    let beats = entries.iter().take(MAX_BEATS).map(|entry| {
        let [beat, _, _, _, ms @ ..] = entry.first_chunk::<8>().unwrap_or(&[0; 8]);
        (u32::from_le_bytes(*ms), *beat)
    });
    beats.collect()
}

pub fn colour_overview(data: &[u8]) -> Vec<Slice> {
    // The first three bytes of each are for other ways to draw it.
    let entries = entries::<6>(data, b"PWV4");
    let colours = || {
        entries
            .iter()
            .take(MAX_OVERVIEW)
            .map(|[_, _, _, colour @ ..]| *colour)
    };
    let height = |colour: [u8; 3]| colour.into_iter().max().unwrap_or_default();
    let highest = colours().map(height).max().unwrap_or_default().max(1);
    let slices = colours().map(|colour| {
        let height = height(colour);
        let [r, g, b] = colour.map(|part| scale(part, height.max(1)));
        [r, g, b, scale(height, highest)]
    });
    slices.collect()
}

pub fn colour_detail(data: &[u8]) -> Vec<Slice> {
    let slices = entries(data, b"PWV5").iter().take(MAX_DETAIL);
    let slices = slices.map(|entry| {
        let bits = u16::from_be_bytes(*entry);
        let part = |shift: u32, most: u8| scale((bits >> shift) as u8 & most, most);
        [part(13, 7), part(10, 7), part(7, 7), part(2, 31)]
    });
    slices.collect()
}

/// For tracks that were analyzed without colors.
pub fn plain_overview(data: &[u8]) -> Vec<Slice> {
    // Another version for small screens follows.
    let (pairs, _) = data.get(..800).unwrap_or(data).as_chunks();
    let slices = pairs.iter().map(|[height, white]| plain(*height, *white));
    slices.collect()
}

pub fn plain_detail(data: &[u8]) -> Vec<Slice> {
    let slices = data.get(19..).unwrap_or_default().iter();
    slices
        .take(MAX_DETAIL)
        .map(|byte| plain(byte & 31, byte >> 5))
        .collect()
}

/// From blue to white.
fn plain(height: u8, whiteness: u8) -> Slice {
    let whiteness = u16::from(whiteness.min(7));
    let part = |blue: u16| (blue + (255 - blue) * whiteness / 7) as u8;
    [part(43), part(110), 255, scale(height.min(31), 31)]
}

/// Moves a value of up to `most` to the range from 0 to 255.
fn scale(value: u8, most: u8) -> u8 {
    (u16::from(value) * 255 / u16::from(most)) as u8
}

/// The part of an analysis file with this name.
fn tag<'d>(data: &'d [u8], name: &[u8; 4]) -> Option<&'d [u8]> {
    // Its length comes first.
    let start = data.windows(4).take(32).position(|bytes| bytes == name)?;
    data.get(start..)
}

fn entries<'d, const SIZE: usize>(data: &'d [u8], name: &[u8; 4]) -> &'d [[u8; SIZE]] {
    let entries = tag(data, name).and_then(|tag| {
        let header = number(tag, 4, 4)?;
        let known = number(tag, 0x0c, 4)? == SIZE;
        tag.get(header..).filter(|_| known)
    });
    entries.unwrap_or_default().as_chunks().0
}

fn number(bytes: &[u8], at: usize, length: usize) -> Option<usize> {
    let bytes = bytes.get(at..at + length)?;
    Some(bytes.iter().fold(0, |n, byte| n << 8 | usize::from(*byte)))
}

/// Phrases only name the beats they start on.
pub fn phrases(data: &[u8], beats: &[(u32, u8)]) -> Vec<Phrase> {
    read_phrases(data, beats).unwrap_or_default()
}

fn read_phrases(data: &[u8], beats: &[(u32, u8)]) -> Option<Vec<Phrase>> {
    const NAME: &[u8; 4] = b"PSSI";
    const COUNT: usize = 0x10;
    const MOOD: usize = 0x12;
    const END: usize = 0x1a;
    const MASK: [u8; 19] = [
        0xcb, 0xe1, 0xee, 0xfa, 0xe5, 0xee, 0xad, 0xee, 0xe9, 0xd2, 0xe9, 0xeb, 0xe1, 0xe9, 0xf3,
        0xe8, 0xe9, 0xf4, 0xe1,
    ];
    let mut tag = tag(data, NAME)?.to_vec();
    let count = number(&tag, COUNT, 2)?;
    if !(1..=3).contains(&number(&tag, MOOD, 2)?) {
        // rekordbox scrambles everything from here on in exports.
        for (byte, mask) in tag[MOOD..].iter_mut().zip(MASK.into_iter().cycle()) {
            *byte ^= mask.wrapping_add(count as u8);
        }
    }
    let (header, size) = (number(&tag, 4, 4)?, number(&tag, 0x0c, 4)?);
    let mood = number(&tag, MOOD, 2)?;
    let at = |beat: usize| beats.get(beat.checked_sub(1)?).map(|(ms, _)| *ms);
    let mut found = Vec::new();
    for entry in tag
        .get(header..)?
        .chunks_exact(size.max(6))
        .take(count.min(MAX_PHRASES))
    {
        let (beat, kind) = (number(entry, 2, 2)?, number(entry, 4, 2)?);
        found.push((at(beat)?, phrase_name(mood, kind)?));
    }
    let last = at(number(&tag, END, 2)?).or(beats.last().map(|(ms, _)| *ms))?;
    let ends = found.iter().skip(1).map(|(from, _)| *from).chain([last]);
    let phrases = found.iter().zip(ends).map(|((from, name), to)| Phrase {
        name,
        from_ms: *from,
        to_ms: to,
    });
    Some(phrases.collect())
}

fn phrase_name(mood: usize, kind: usize) -> Option<&'static str> {
    const HIGH: &[&str] = &["Intro", "Up", "Down", "", "Chorus", "Outro"];
    const MID: &[&str] = &[
        "Intro", "Verse 1", "Verse 2", "Verse 3", "Verse 4", "Verse 5", "Verse 6", "Bridge",
        "Chorus", "Outro",
    ];
    const LOW: &[&str] = &[
        "Intro", "Verse 1", "Verse 1", "Verse 1", "Verse 2", "Verse 2", "Verse 2", "Bridge",
        "Chorus", "Outro",
    ];
    let names = [HIGH, MID, LOW].get(mood.checked_sub(1)?)?;
    let name = names.get(kind.checked_sub(1)?)?;
    Some(*name).filter(|name| !name.is_empty())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A tag as a player sends it, with its length in front.
    pub fn sent(name: &[u8; 4], header: &[u8], size: u32, entries: &[u8]) -> Vec<u8> {
        let header_length = 0x10 + header.len() as u32;
        let length = header_length + entries.len() as u32;
        let mut data = length.to_le_bytes().to_vec();
        data.extend(name);
        for number in [header_length, length, size] {
            data.extend(number.to_be_bytes());
        }
        data.extend(header);
        data.extend(entries);
        data
    }

    /// Phrases as the mood and the beat and kind of each, up to the beat `end`.
    pub fn song(mood: u8, phrases: &[(u16, u8)], end: u16) -> Vec<u8> {
        let mut header = (phrases.len() as u16).to_be_bytes().to_vec();
        header.extend([0, mood, 0, 0, 0, 0, 0, 0]);
        header.extend(end.to_be_bytes());
        header.extend([0; 4]);
        let mut entries = Vec::new();
        for (i, (beat, kind)) in phrases.iter().enumerate() {
            entries.extend([0, i as u8 + 1]);
            entries.extend(beat.to_be_bytes());
            entries.extend([0, *kind]);
            entries.resize((i + 1) * 24, 0);
        }
        sent(b"PSSI", &header, 24, &entries)
    }

    fn steady(count: u32) -> Vec<(u32, u8)> {
        (0..count).map(|i| (i * 500, i as u8 % 4 + 1)).collect()
    }

    #[test]
    fn phrases_get_their_names_and_times() {
        let data = song(1, &[(1, 1), (33, 2), (65, 5), (97, 6)], 129);
        let phrases = phrases(&data, &steady(140));
        let found: Vec<_> = phrases
            .iter()
            .map(|p| (p.name, p.from_ms, p.to_ms))
            .collect();
        assert_eq!(
            found,
            [
                ("Intro", 0, 16_000),
                ("Up", 16_000, 32_000),
                ("Chorus", 32_000, 48_000),
                ("Outro", 48_000, 64_000),
            ]
        );
        let track = Track {
            phrases,
            ..Track::default()
        };
        assert_eq!(track.phrase(32_000).unwrap().name, "Chorus");
        assert_eq!(track.phrase(64_000), None);
    }

    #[test]
    fn scrambled_phrases_are_read_too() {
        let plain = song(2, &[(1, 1), (33, 8)], 65);
        // As rekordbox 6 does it for two phrases, written out for the first bytes.
        let mut scrambled = plain.clone();
        for (byte, mask) in scrambled[4 + 0x12..].iter_mut().zip(
            [
                0xcd, 0xe3, 0xf0, 0xfc, 0xe7, 0xf0, 0xaf, 0xf0, 0xeb, 0xd4, 0xeb, 0xed, 0xe3, 0xeb,
                0xf5, 0xea, 0xeb, 0xf6, 0xe3,
            ]
            .into_iter()
            .cycle(),
        ) {
            *byte ^= mask;
        }
        let beats = steady(70);
        assert_eq!(phrases(&scrambled, &beats), phrases(&plain, &beats));
        assert_eq!(phrases(&plain, &beats)[1].name, "Bridge");
    }

    #[test]
    fn colours_and_heights_use_the_whole_range() {
        // Red at full height, then green at half of it.
        let data = sent(
            b"PWV4",
            &[0; 8],
            6,
            &[9, 9, 9, 100, 50, 0, 9, 9, 9, 0, 50, 0],
        );
        let slices = [[255, 127, 0, 255], [0, 255, 0, 127]];
        assert_eq!(colour_overview(&data), slices);
        // Red 7, green 0, blue 7 and a height of 31.
        let data = sent(b"PWV5", &[0; 8], 2, &[0b1110_0011, 0b1111_1100]);
        assert_eq!(colour_detail(&data), [[255, 0, 255, 255]]);
        assert_eq!(plain_overview(&[31, 7]), [[255; 4]]);
        let mut data = vec![0; 19];
        data.push(0b0001_1111);
        assert_eq!(plain_detail(&data), [[43, 110, 255, 255]]);
    }

    #[test]
    fn damaged_data_gives_nothing() {
        let whole = song(1, &[(1, 1), (33, 2)], 65);
        for length in 0..whole.len() {
            // Must not panic.
            let _ = phrases(&whole[..length], &steady(70));
        }
        assert_eq!(phrases(&song(1, &[(200, 1)], 65), &steady(70)), []);
        assert_eq!(colour_detail(b"PWV5"), [] as [Slice; 0]);
        assert_eq!(colour_overview(&whole), [] as [Slice; 0]);
        assert_eq!(beats(&[0; 10]), []);
    }
}
