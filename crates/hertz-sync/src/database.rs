//! Asks a player what it knows about a track, over its "remote database". It only reads. The
//! messages are described at https://djl-analysis.deepsymmetry.org.

use crate::packet::TrackId;
use crate::track::{self, Track};
use std::io::{self, BufReader, ErrorKind, Read, Take, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

/// Players tell on this port where their database is.
pub const LOOKUP_PORT: u16 = 12523;
/// For one answer.
const TIMEOUT: Duration = Duration::from_secs(4);
/// For everything about one track.
const TOTAL_TIME: Duration = Duration::from_secs(20);
const TOTAL_BYTES: u64 = 16 << 20;

const MAGIC: u32 = 0x8723_49ae;
/// The transaction for saying hello and goodbye.
const SETUP: u32 = 0xffff_fffe;
/// Longer than any waveform. More than this is a damaged message.
const MAX_LENGTH: u32 = 8 << 20;
const MAX_FIELDS: usize = 12;
const MAX_ITEMS: u32 = 256;
const ITEMS_AT_ONCE: u32 = 64;
const MAX_LETTERS: usize = 300;
/// The type of a track that rekordbox prepared.
const REKORDBOX: u8 = 1;

mod kind {
    pub const HELLO: u16 = 0x0000;
    pub const GOODBYE: u16 = 0x0100;
    pub const TRACK: u16 = 0x2002;
    pub const OTHER_TRACK: u16 = 0x2202;
    pub const OVERVIEW: u16 = 0x2004;
    pub const BEATS: u16 = 0x2204;
    pub const DETAIL: u16 = 0x2904;
    pub const ANALYSIS: u16 = 0x2c04;
    pub const ITEMS: u16 = 0x3000;
    pub const OK: u16 = 0x4000;
    /// Comes before the items, without one of its own.
    pub const FIRST_ITEM: u16 = 0x4001;
    pub const ITEM: u16 = 0x4101;
    /// Comes after the items.
    pub const LAST_ITEM: u16 = 0x4201;
}

/// What a request is about.
mod menu {
    pub const MAIN: u8 = 1;
    pub const DATA: u8 = 8;
}

#[derive(Debug, Clone, PartialEq)]
enum Field {
    Number(u32),
    Text(String),
    Bytes(Vec<u8>),
}

use Field::{Bytes, Number, Text};

#[derive(Debug, PartialEq)]
struct Message {
    transaction: u32,
    kind: u16,
    fields: Vec<Field>,
}

impl Message {
    fn number(&self, field: usize) -> Option<u32> {
        match self.fields.get(field)? {
            Number(number) => Some(*number),
            _ => None,
        }
    }

    fn text(&self, field: usize) -> Option<&str> {
        match self.fields.get(field)? {
            Text(text) => Some(text),
            _ => None,
        }
    }

    fn write(&self) -> Vec<u8> {
        let mut out = Vec::new();
        write_number(&mut out, MAGIC);
        write_number(&mut out, self.transaction);
        out.push(0x10);
        out.extend(self.kind.to_be_bytes());
        out.extend([0x0f, self.fields.len() as u8]);
        let mut kinds = [0; MAX_FIELDS];
        for (kind, field) in kinds.iter_mut().zip(&self.fields) {
            *kind = match field {
                Number(_) => 6,
                Text(_) => 2,
                Bytes(_) => 3,
            };
        }
        write_bytes(&mut out, &kinds);
        for field in &self.fields {
            match field {
                Number(number) => write_number(&mut out, *number),
                Text(text) => {
                    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
                    out.push(0x26);
                    out.extend((text.len() as u32).to_be_bytes());
                    out.extend(text.into_iter().flat_map(u16::to_be_bytes));
                }
                // Players leave out empty data, as its length is in the number before it.
                Bytes(bytes) if bytes.is_empty() => {}
                Bytes(bytes) => write_bytes(&mut out, bytes),
            }
        }
        out
    }

    fn read(from: &mut impl Read) -> io::Result<Self> {
        if read_number(from)? != MAGIC {
            return Err(damaged());
        }
        let transaction = read_number(from)?;
        let kind = read_number(from)? as u16;
        let count = read_number(from)? as usize;
        let Bytes(kinds) = read_field(from)? else {
            return Err(damaged());
        };
        let mut fields = Vec::new();
        for kind in kinds.get(..count).ok_or_else(damaged)? {
            let empty = *kind == 3 && fields.last() == Some(&Number(0));
            fields.push(if empty {
                Bytes(Vec::new())
            } else {
                read_field(from)?
            });
        }
        Ok(Self {
            transaction,
            kind,
            fields,
        })
    }
}

fn damaged() -> io::Error {
    ErrorKind::InvalidData.into()
}

fn write_number(out: &mut Vec<u8>, number: u32) {
    out.push(0x11);
    out.extend(number.to_be_bytes());
}

fn write_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(0x14);
    out.extend((bytes.len() as u32).to_be_bytes());
    out.extend(bytes);
}

fn read_number(from: &mut impl Read) -> io::Result<u32> {
    match read_field(from)? {
        Number(number) => Ok(number),
        _ => Err(damaged()),
    }
}

fn read_field(from: &mut impl Read) -> io::Result<Field> {
    let [kind] = read_array(from)?;
    Ok(match kind {
        0x0f => Number(u8::from_be_bytes(read_array(from)?).into()),
        0x10 => Number(u16::from_be_bytes(read_array(from)?).into()),
        0x11 => Number(u32::from_be_bytes(read_array(from)?)),
        0x14 => {
            let length = u32::from_be_bytes(read_array(from)?);
            Bytes(read_bytes(from, length)?)
        }
        0x26 => {
            let length = u32::from_be_bytes(read_array(from)?);
            let bytes = read_bytes(from, length.saturating_mul(2))?;
            let letters = bytes.as_chunks().0.iter().map(|b| u16::from_be_bytes(*b));
            let text: Vec<u16> = letters.take_while(|letter| *letter != 0).collect();
            Text(String::from_utf16_lossy(&text))
        }
        _ => return Err(damaged()),
    })
}

fn read_array<const N: usize>(from: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    from.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_bytes(from: &mut impl Read, length: u32) -> io::Result<Vec<u8>> {
    if length > MAX_LENGTH {
        return Err(damaged());
    }
    let mut bytes = Vec::new();
    from.take(length.into()).read_to_end(&mut bytes)?;
    if bytes.len() < length as usize {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    Ok(bytes)
}

/// Reads a track from the player at `address`. `asking` is the player that Hertz speaks for. The
/// second value is false when the connection broke after the title, so that some parts are missing.
pub fn read_track(
    address: Ipv4Addr,
    lookup_port: u16,
    asking: u8,
    id: TrackId,
) -> io::Result<(Track, bool)> {
    let mut database = Database::open(address, lookup_port, asking, id)?;
    let mut track = database.names()?;
    let complete = id.kind != REKORDBOX || database.analysis(&mut track).is_ok();
    database.close();
    Ok((track, complete))
}

struct Database {
    stream: BufReader<Take<Limited>>,
    asking: u8,
    id: TrackId,
    transaction: u32,
}

impl Database {
    fn open(address: Ipv4Addr, lookup_port: u16, asking: u8, id: TrackId) -> io::Result<Self> {
        let until = Instant::now() + TOTAL_TIME;
        let mut lookup = Limited::connect(address, lookup_port, until)?;
        lookup.stream.write_all(b"\0\0\0\x0fRemoteDBServer\0")?;
        let port = u16::from_be_bytes(read_array(&mut lookup)?);
        if port == u16::MAX {
            // The player is still starting.
            return Err(ErrorKind::NotConnected.into());
        }
        let mut limited = Limited::connect(address, port, until)?;
        let mut greeting = Vec::new();
        write_number(&mut greeting, 1);
        limited.stream.write_all(&greeting)?;
        let mut database = Self {
            stream: BufReader::new(limited.take(TOTAL_BYTES)),
            asking,
            id,
            transaction: 0,
        };
        if read_number(&mut database.stream)? != 1 {
            return Err(damaged());
        }
        database.send(SETUP, kind::HELLO, vec![Number(asking.into())])?;
        if Message::read(&mut database.stream)?.kind != kind::OK {
            return Err(ErrorKind::ConnectionRefused.into());
        }
        Ok(database)
    }

    fn close(mut self) {
        // The player closes the connection either way.
        let _ = self.send(SETUP, kind::GOODBYE, Vec::new());
    }

    fn send(&mut self, transaction: u32, kind: u16, fields: Vec<Field>) -> io::Result<()> {
        let message = Message {
            transaction,
            kind,
            fields,
        };
        let stream = &mut self.stream.get_mut().get_mut().stream;
        stream.write_all(&message.write())
    }

    /// Sends a request about something in the place where the track comes from.
    fn ask(&mut self, kind: u16, menu: u8, fields: &[Field]) -> io::Result<Message> {
        self.transaction += 1;
        let place = u32::from_be_bytes([self.asking, menu, self.id.slot, self.id.kind]);
        let fields = [&[Number(place)], fields].concat();
        self.send(self.transaction, kind, fields)?;
        self.answer()
    }

    fn answer(&mut self) -> io::Result<Message> {
        let answer = Message::read(&mut self.stream)?;
        if answer.transaction != self.transaction {
            return Err(damaged());
        }
        Ok(answer)
    }

    /// The title, artist and length.
    fn names(&mut self) -> io::Result<Track> {
        const TITLE: u32 = 0x04;
        const ARTIST: u32 = 0x07;
        const SECONDS: u32 = 0x0b;
        let request = if self.id.kind == REKORDBOX {
            kind::TRACK
        } else {
            kind::OTHER_TRACK
        };
        let answer = self.ask(request, menu::MAIN, &[Number(self.id.id)])?;
        // More than this means that there is no such track.
        let count = answer.number(1).filter(|n| (1..=MAX_ITEMS).contains(n));
        let count = count.filter(|_| answer.kind == kind::OK);
        let count = count.ok_or(ErrorKind::NotFound)?;
        let mut track = Track::default();
        for start in (0..count).step_by(ITEMS_AT_ONCE as usize) {
            let part = ITEMS_AT_ONCE.min(count - start);
            let fields = [start, part, 0, count, 0].map(Number);
            if self.ask(kind::ITEMS, menu::MAIN, &fields)?.kind != kind::FIRST_ITEM {
                return Err(damaged());
            }
            for _ in 0..part {
                let item = self.answer()?;
                if item.kind != kind::ITEM {
                    return Err(damaged());
                }
                let text = || {
                    let text = item.text(3).unwrap_or_default().trim();
                    text.chars().take(MAX_LETTERS).collect()
                };
                match item.number(6).map(|kind| kind & 0xffff) {
                    Some(TITLE) => track.title = text(),
                    Some(ARTIST) => track.artist = text(),
                    Some(SECONDS) => {
                        track.length_ms = item.number(1).unwrap_or(0).saturating_mul(1000);
                    }
                    _ => {}
                }
            }
            if self.answer()?.kind != kind::LAST_ITEM {
                return Err(damaged());
            }
        }
        Ok(track)
    }

    /// Adds as much as the player has.
    fn analysis(&mut self, track: &mut Track) -> io::Result<()> {
        let id = Number(self.id.id);
        track.beats =
            track::beats(&self.data(kind::BEATS, menu::DATA, std::slice::from_ref(&id))?);
        track.phrases = track::phrases(&self.tag(b"PSSI")?, &track.beats);
        track.overview = track::colour_overview(&self.tag(b"PWV4")?);
        if track.overview.is_empty() {
            let fields = [Number(1), id.clone(), Number(0)];
            let data = self.data(kind::OVERVIEW, menu::DATA, &fields)?;
            track.overview = track::plain_overview(&data);
        }
        track.detail = track::colour_detail(&self.tag(b"PWV5")?);
        if track.detail.is_empty() {
            let data = self.data(kind::DETAIL, menu::MAIN, &[id, Number(0)])?;
            track.detail = track::plain_detail(&data);
        }
        let slices = track.detail.len() as u64;
        if slices > 0 {
            // More exact than the whole seconds from before.
            track.length_ms = (slices * 1000 / u64::from(track::DETAIL_PER_SECOND)) as u32;
        }
        Ok(())
    }

    /// Empty when the player has no such data.
    fn data(&mut self, kind: u16, menu: u8, fields: &[Field]) -> io::Result<Vec<u8>> {
        let mut answer = self.ask(kind, menu, fields)?;
        // Every answer names the request it is for, except when there is nothing.
        let fits = answer.number(0) == Some(kind.into()) && answer.fields.len() > 3;
        Ok(match fits.then(|| answer.fields.swap_remove(3)) {
            Some(Bytes(bytes)) => bytes,
            _ => Vec::new(),
        })
    }

    /// A part of the newer analysis file. Names are sent backwards.
    fn tag(&mut self, name: &[u8; 4]) -> io::Result<Vec<u8>> {
        let fields = [
            Number(self.id.id),
            Number(u32::from_le_bytes(*name)),
            Number(u32::from_le_bytes(*b"EXT\0")),
        ];
        self.data(kind::ANALYSIS, menu::MAIN, &fields)
    }
}

/// A connection that ends in time, even when the player keeps sending a little.
struct Limited {
    stream: TcpStream,
    until: Instant,
}

impl Limited {
    fn connect(address: Ipv4Addr, port: u16, until: Instant) -> io::Result<Self> {
        let stream = TcpStream::connect_timeout(&SocketAddr::from((address, port)), TIMEOUT)?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.set_nodelay(true)?;
        Ok(Self { stream, until })
    }
}

impl Read for Limited {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left.min(TIMEOUT)))?;
        self.stream.read(buffer)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::track::tests::{sent, song};
    use std::net::TcpListener;
    use std::thread;

    pub const ID: TrackId = TrackId {
        player: 1,
        slot: 3,
        kind: REKORDBOX,
        id: 1967,
    };

    fn item(kind: u32, number: u32, text: &str) -> Message {
        let mut fields = vec![Number(0); 12];
        fields[1] = Number(number);
        fields[3] = Text(text.into());
        fields[5] = Text(String::new());
        fields[6] = Number(kind);
        Message {
            transaction: 0,
            kind: kind::ITEM,
            fields,
        }
    }

    /// What a player answers to one request, without the transaction.
    fn answers(request: &Message, plain: bool) -> Vec<Message> {
        let about = Number(request.kind.into());
        let one = |kind, fields| {
            vec![Message {
                transaction: 0,
                kind,
                fields,
            }]
        };
        let data = |kind, bytes: Vec<u8>| {
            let length = Number(bytes.len() as u32);
            one(kind, vec![about.clone(), Number(0), length, Bytes(bytes)])
        };
        let place = |menu| Some(u32::from_be_bytes([1, menu, 3, 1]));
        match request.kind {
            kind::TRACK => {
                assert_eq!(request.number(0), place(menu::MAIN));
                let count = if request.number(1) == Some(ID.id) {
                    3
                } else {
                    u32::MAX
                };
                one(kind::OK, vec![about, Number(count)])
            }
            kind::ITEMS => [
                one(kind::FIRST_ITEM, vec![Number(1), Number(0)]),
                vec![
                    item(0x04, 1967, "Förändring"),
                    item(0x07, 5, "DJ Å"),
                    item(0x0b, 2, ""),
                ],
                one(kind::LAST_ITEM, Vec::new()),
            ]
            .into_iter()
            .flatten()
            .collect(),
            kind::BEATS => {
                assert_eq!(request.number(0), place(menu::DATA));
                let mut bytes = vec![0; 0x14];
                for beat in 0..4_u32 {
                    bytes.extend([beat as u8 + 1, 0]);
                    bytes.extend(14_000_u16.to_le_bytes());
                    bytes.extend((beat * 429 + 25).to_le_bytes());
                    bytes.extend([0; 8]);
                }
                data(0x4602, bytes)
            }
            kind::ANALYSIS => match request.number(2) {
                // "PSSI" and "EXT", as players ask each other.
                Some(0x4953_5350) => {
                    assert_eq!(request.number(3), Some(0x0054_5845));
                    data(0x4f02, song(2, &[(1, 1), (3, 9)], 4))
                }
                _ if plain => data(0x4f02, Vec::new()),
                Some(0x3456_5750) => data(0x4f02, sent(b"PWV4", &[0; 8], 6, &[0, 0, 0, 0, 0, 9])),
                _ => data(0x4f02, sent(b"PWV5", &[0; 8], 2, &[0xe0, 0x7c].repeat(300))),
            },
            kind::OVERVIEW => data(0x4402, vec![31, 7]),
            kind::DETAIL => data(0x4a02, vec![0xff; 19 + 150]),
            other => panic!("unknown request {other:x}"),
        }
    }

    /// Plays the database of a player for `connections`, and returns its lookup port.
    pub fn serve(connections: usize, plain: bool) -> u16 {
        let lookup = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let database = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = lookup.local_addr().unwrap().port();
        thread::spawn(move || {
            for _ in 0..connections {
                let (mut stream, _) = lookup.accept().unwrap();
                assert_eq!(
                    &read_array(&mut stream).unwrap(),
                    b"\0\0\0\x0fRemoteDBServer\0"
                );
                let port = database.local_addr().unwrap().port();
                stream.write_all(&port.to_be_bytes()).unwrap();
                let (mut stream, _) = database.accept().unwrap();
                assert_eq!(read_array(&mut stream).unwrap(), [0x11, 0, 0, 0, 1]);
                stream.write_all(&[0x11, 0, 0, 0, 1]).unwrap();
                loop {
                    let request = Message::read(&mut stream).unwrap();
                    let answers = match request.kind {
                        kind::GOODBYE => break,
                        kind::HELLO => vec![Message {
                            transaction: 0,
                            kind: kind::OK,
                            fields: vec![Number(0), Number(1)],
                        }],
                        _ => answers(&request, plain),
                    };
                    for mut answer in answers {
                        answer.transaction = request.transaction;
                        stream.write_all(&answer.write()).unwrap();
                    }
                }
            }
        });
        port
    }

    #[test]
    fn reads_everything_about_a_track() {
        let port = serve(1, false);
        let (track, complete) = read_track(Ipv4Addr::LOCALHOST, port, 1, ID).unwrap();
        assert!(complete);
        assert_eq!(track.title, "Förändring");
        assert_eq!(track.artist, "DJ Å");
        assert_eq!(track.beats, [(25, 1), (454, 2), (883, 3), (1312, 4)]);
        assert_eq!(track.phrase(900).unwrap().name, "Chorus");
        assert_eq!(track.overview, [[0, 0, 255, 255]]);
        assert_eq!(track.detail, [[255, 0, 0, 255]; 300]);
        assert_eq!(track.length_ms, 2000);
    }

    #[test]
    fn older_tracks_have_a_plain_waveform() {
        let port = serve(1, true);
        let (track, complete) = read_track(Ipv4Addr::LOCALHOST, port, 1, ID).unwrap();
        assert!(complete);
        assert_eq!(track.overview, [[255; 4]]);
        assert_eq!(track.detail, [[255; 4]; 150]);
    }

    #[test]
    fn a_player_that_never_finishes_is_given_up() {
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            while stream.write_all(&[0x11]).is_ok() {
                thread::sleep(Duration::from_millis(20));
            }
        });
        let start = Instant::now();
        let until = start + Duration::from_millis(200);
        let mut limited = Limited::connect(Ipv4Addr::LOCALHOST, port, until).unwrap();
        let error = limited.read_to_end(&mut Vec::new()).unwrap_err();
        assert!(matches!(
            error.kind(),
            ErrorKind::TimedOut | ErrorKind::WouldBlock
        ));
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn an_unknown_track_is_an_error() {
        let port = serve(1, false);
        let other = TrackId { id: 5, ..ID };
        let error = read_track(Ipv4Addr::LOCALHOST, port, 1, other).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn messages_have_the_documented_bytes() {
        let message = Message {
            transaction: 5,
            kind: kind::TRACK,
            fields: vec![Number(0x0201_0301), Number(1967)],
        };
        let bytes = [
            &[
                0x11, 0x87, 0x23, 0x49, 0xae, 0x11, 0, 0, 0, 5, 0x10, 0x20, 0x02,
            ][..],
            &[
                0x0f, 2, 0x14, 0, 0, 0, 12, 6, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            &[0x11, 2, 1, 3, 1, 0x11, 0, 0, 7, 0xaf],
        ]
        .concat();
        assert_eq!(message.write(), bytes);
        assert_eq!(Message::read(&mut &bytes[..]).unwrap(), message);
        for length in 0..bytes.len() {
            assert!(Message::read(&mut &bytes[..length]).is_err());
        }
        // A length that cannot be true must not take up the memory.
        assert!(read_field(&mut &[0x14, 0xff, 0xff, 0xff, 0xff][..]).is_err());
    }
}
