//! Fetches what the players know about the tracks on their decks.

use crate::database::read_track;
use crate::packet::TrackId;
use crate::track::Track;
use crate::DeckTrack;
use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long to wait after each failure. A player may still be busy with loading the track.
const WAITS: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
];

/// Tells versions apart, so that the interface knows when to ask again.
static NEXT_VERSION: AtomicU32 = AtomicU32::new(1);

pub struct Request {
    pub deck: u8,
    pub address: Ipv4Addr,
    /// The player that Hertz speaks for.
    pub asking: u8,
    pub id: TrackId,
}

pub struct Answer {
    deck: u8,
    id: TrackId,
    /// Whether the track is complete.
    result: io::Result<(Track, bool)>,
}

impl Answer {
    /// The player that has the track did not say hello yet.
    pub fn missing(deck: u8, id: TrackId) -> Self {
        let result = Err(ErrorKind::NotConnected.into());
        Self { deck, id, result }
    }
}

/// Works on one request at a time, until there will be no more.
pub fn answer_all(
    requests: &Receiver<Request>,
    lookup_port: u16,
    mut send: impl FnMut(Answer) -> bool,
) {
    for Request {
        deck,
        address,
        asking,
        id,
    } in requests
    {
        let result = read_track(address, lookup_port, asking, id);
        if !send(Answer { deck, id, result }) {
            return;
        }
    }
}

/// The tracks on all decks.
#[derive(Default)]
pub struct Library(BTreeMap<u8, Loaded>);

struct Loaded {
    id: TrackId,
    /// With its version.
    track: Option<(u32, Arc<Track>)>,
    attempts: usize,
    /// Empty while waiting for an answer, and when there is nothing more to ask.
    ask_at: Option<Instant>,
    problem: Option<String>,
}

impl Library {
    pub fn load(&mut self, deck: u8, id: Option<TrackId>, now: Instant) {
        let Some(id) = id else {
            self.0.remove(&deck);
            return;
        };
        if self.0.get(&deck).is_none_or(|loaded| loaded.id != id) {
            let loaded = Loaded {
                id,
                track: None,
                attempts: 0,
                ask_at: Some(now),
                problem: None,
            };
            self.0.insert(deck, loaded);
        }
    }

    /// The next deck to ask about, its track and how often that failed.
    pub fn due(&self, now: Instant) -> Option<(u8, TrackId, usize)> {
        let mut decks = self.0.iter();
        decks.find_map(|(deck, loaded)| {
            let due = loaded.ask_at.is_some_and(|at| at <= now);
            due.then_some((*deck, loaded.id, loaded.attempts))
        })
    }

    pub fn asked(&mut self, deck: u8) {
        if let Some(loaded) = self.0.get_mut(&deck) {
            loaded.ask_at = None;
        }
    }

    pub fn receive(&mut self, answer: Answer, now: Instant) {
        let Some(loaded) = self.0.get_mut(&answer.deck) else {
            return;
        };
        // The DJ may have loaded another one since.
        if loaded.id != answer.id {
            return;
        }
        let complete = matches!(answer.result, Ok((_, true)));
        match answer.result {
            Ok((track, _)) => {
                if complete || loaded.track.is_none() {
                    let version = NEXT_VERSION.fetch_add(1, Ordering::Relaxed);
                    loaded.track = Some((version, Arc::new(track)));
                }
                loaded.problem = None;
            }
            Err(error) => loaded.problem = Some(explain(&error)),
        }
        if !complete {
            loaded.ask_at = WAITS.get(loaded.attempts).map(|wait| now + *wait);
            loaded.attempts += 1;
        }
    }

    /// Adds what is known to `track`, which only has a number so far.
    pub fn describe(&self, deck: u8, position_ms: Option<u32>, track: &mut DeckTrack) {
        let Some(loaded) = self.0.get(&deck).filter(|l| l.id.id == track.id) else {
            return;
        };
        track.problem.clone_from(&loaded.problem);
        if let Some((version, data)) = &loaded.track {
            track.title.clone_from(&data.title);
            track.artist.clone_from(&data.artist);
            track.version = Some(*version);
            track.phrase = position_ms.and_then(|ms| Some(data.phrase(ms)?.name));
            track.data = Some(data.clone());
        }
    }
}

fn explain(error: &io::Error) -> String {
    match error.kind() {
        ErrorKind::NotFound => "The player does not know this track.".into(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut => {
            "The player does not answer questions about its tracks.".into()
        }
        _ => format!("The player did not send the track: {error}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::tests::ID;

    fn title(library: &Library) -> DeckTrack {
        let mut track = DeckTrack {
            id: ID.id,
            ..DeckTrack::default()
        };
        library.describe(1, None, &mut track);
        track
    }

    fn answer(id: TrackId, result: io::Result<(&str, bool)>) -> Answer {
        let result = result.map(|(title, complete)| {
            let title = title.into();
            let track = Track {
                title,
                ..Track::default()
            };
            (track, complete)
        });
        Answer {
            deck: 1,
            id,
            result,
        }
    }

    #[test]
    fn asks_again_after_a_failure_but_not_forever() {
        let mut now = Instant::now();
        let mut library = Library::default();
        library.load(1, Some(ID), now);
        for attempt in 0..=WAITS.len() {
            assert_eq!(library.due(now), Some((1, ID, attempt)));
            library.asked(1);
            // The status repeats the same track several times a second.
            library.load(1, Some(ID), now);
            assert_eq!(library.due(now), None);
            library.receive(answer(ID, Err(ErrorKind::TimedOut.into())), now);
            assert!(title(&library).problem.is_some());
            assert_eq!(library.due(now), None);
            now += Duration::from_secs(8);
        }
        assert_eq!(library.due(now), None);
    }

    #[test]
    fn keeps_the_best_answer_for_the_loaded_track() {
        let now = Instant::now();
        let mut library = Library::default();
        library.load(1, Some(ID), now);
        library.asked(1);
        library.receive(answer(ID, Ok(("Half", false))), now);
        assert_eq!(title(&library).title, "Half");
        library.receive(answer(ID, Err(ErrorKind::TimedOut.into())), now);
        assert_eq!(title(&library).title, "Half");
        library.receive(answer(ID, Ok(("Whole", true))), now);
        assert_eq!(title(&library).title, "Whole");

        let other = TrackId { id: 5, ..ID };
        library.load(1, Some(other), now);
        library.receive(answer(ID, Ok(("Late", true))), now);
        assert_eq!(title(&library).title, "");
        assert_eq!(library.due(now), Some((1, other, 0)));
        library.load(1, None, now);
        assert_eq!(library.due(now), None);
    }
}
