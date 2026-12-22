//! Talks to the players on a thread of its own, plus one for each port.

use crate::database::LOOKUP_PORT;
use crate::decks::{BeatClock, Decks};
use crate::library::{answer_all, Answer, Library, Request};
use crate::packet::{hello, parse, Packet, Port, TrackId};
use crate::{SyncSettings, SyncState, SyncStatus};
use hertz_model::{OutsideBeat, TempoSource};
use network_interface::{Addr, NetworkInterface, NetworkInterfaceConfig};
use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(50);
const STATUS_EVERY: Duration = Duration::from_millis(100);
const HELLO_EVERY: Duration = Duration::from_millis(1500);
/// Long enough to hear every device say hello, and so to know which numbers are in use.
const LISTEN_FIRST: Duration = Duration::from_millis(2500);
const RETRY_EVERY: Duration = Duration::from_secs(2);
/// How long a closing port may take to notice it.
const READ_TIMEOUT: Duration = Duration::from_millis(200);
/// Players use 1 to 6 for themselves.
const OWN_NUMBERS: std::ops::RangeInclusive<u8> = 7..=15;
/// The numbers that a player answers questions from.
const ASKING_NUMBERS: std::ops::RangeInclusive<u8> = 1..=4;
/// These answer everyone. Others only answer a few, so that Hertz must speak for one of those.
const OPEN_PLAYERS: [&str; 2] = ["XDJ-AZ", "CDJ-3000"];
/// A number counts as free again after this long.
const NUMBER_AGE: Duration = Duration::from_secs(7);
/// Players answer within a second, so after this long they will not.
const ANSWER_TIME: Duration = Duration::from_secs(5);

const PORTS_IN_USE: &str = "Another program uses the network ports of PRO DJ LINK, most likely \
    rekordbox. Close it, and Hertz continues by itself.";
const ONLY_BEATS: &str = "Only beats and tempo arrive. On an XDJ-AZ, turn on PRO DJ LINK mode in \
    the UTILITY screen to also get the position, the master deck and what is on air. That turns \
    off decks 3 and 4.";

/// How this computer reaches the players.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Route {
    ip: Ipv4Addr,
    mac: [u8; 6],
    broadcast: Ipv4Addr,
}

/// Where to listen and send. Always the standard ports, except in tests.
#[derive(Clone, Copy)]
struct Network {
    /// For announcements, beats and status.
    ports: [u16; 3],
    announce_to: u16,
    /// Where players tell the port of their database.
    lookup: u16,
    route: fn(Ipv4Addr) -> Option<Route>,
}

const NETWORK: Network = Network {
    ports: [50000, 50001, 50002],
    announce_to: 50000,
    lookup: LOOKUP_PORT,
    route: find_route,
};

enum Input {
    Settings(SyncSettings),
    /// A message, who sent it and when it came.
    Packet(Ipv4Addr, Instant, Packet),
    Track(Answer),
    Stop,
}

/// Handle to the running sync. It stops when this is dropped.
pub struct Sync {
    inputs: Sender<Input>,
    thread: Option<JoinHandle<()>>,
}

/// What the engine follows.
pub struct SyncClock(Arc<Mutex<Option<(BeatClock, f64)>>>);

impl Sync {
    /// `on_status` runs on the thread of the sync, about ten times a second while decks play.
    pub fn start(
        settings: SyncSettings,
        on_status: impl FnMut(SyncStatus) + Send + 'static,
    ) -> (Self, SyncClock) {
        Self::start_on(NETWORK, settings, on_status)
    }

    fn start_on(
        network: Network,
        settings: SyncSettings,
        on_status: impl FnMut(SyncStatus) + Send + 'static,
    ) -> (Self, SyncClock) {
        let (inputs, inbox) = channel();
        let clock = Arc::new(Mutex::default());
        let service = Service {
            network,
            settings: SyncSettings::default(),
            packets: inputs.clone(),
            clock: clock.clone(),
            on_status: Box::new(on_status),
            last_status: None,
            link: None,
            retry_at: Instant::now(),
        };
        let thread = thread::Builder::new()
            .name("hertz-sync".into())
            .spawn(move || service.run(inbox))
            .expect("could not start the sync thread");
        let sync = Self {
            inputs,
            thread: Some(thread),
        };
        sync.set_settings(settings);
        (sync, SyncClock(clock))
    }

    pub fn set_settings(&self, settings: SyncSettings) {
        let _ = self.inputs.send(Input::Settings(settings));
    }
}

impl Drop for Sync {
    fn drop(&mut self) {
        let _ = self.inputs.send(Input::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl TempoSource for SyncClock {
    fn follow(&mut self) -> Option<OutsideBeat> {
        let (clock, delay_ms) = (*lock(&self.0))?;
        Some(OutsideBeat {
            bpm: clock.bpm,
            bar: clock.bar(Instant::now(), delay_ms)?,
        })
    }
}

struct Service {
    network: Network,
    settings: SyncSettings,
    packets: Sender<Input>,
    clock: Arc<Mutex<Option<(BeatClock, f64)>>>,
    on_status: Box<dyn FnMut(SyncStatus) + Send>,
    last_status: Option<(Instant, SyncStatus)>,
    /// Empty while the sync is off or the ports are in use.
    link: Option<Link>,
    retry_at: Instant,
}

impl Service {
    fn run(mut self, inbox: Receiver<Input>) {
        loop {
            // Nothing happens while it is off.
            let input = if self.settings.on {
                inbox.recv_timeout(TICK)
            } else {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match input {
                Ok(Input::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Input::Settings(settings)) => {
                    if !settings.on {
                        // Closes the ports, so that rekordbox can use them.
                        self.link = None;
                    }
                    self.settings = settings;
                    self.last_status = None;
                    self.retry_at = Instant::now();
                }
                Ok(Input::Packet(from, at, packet)) => {
                    if let Some(link) = &mut self.link {
                        link.receive(from, at, packet);
                    }
                }
                Ok(Input::Track(answer)) => {
                    if let Some(link) = &mut self.link {
                        link.library.receive(answer, Instant::now());
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            let status = self.update(Instant::now());
            self.report(status);
        }
    }

    fn update(&mut self, now: Instant) -> SyncStatus {
        if !self.settings.on {
            *lock(&self.clock) = None;
            return SyncStatus::default();
        }
        if self.link.is_none() && now >= self.retry_at {
            self.retry_at = now + RETRY_EVERY;
            match Link::open(self.network, &self.packets, now) {
                Ok(link) => self.link = Some(link),
                Err(error) => return failed(&error),
            }
        }
        let Some(link) = &mut self.link else {
            // Still waiting to try again.
            let last = self.last_status.as_ref();
            return last.map(|(_, status)| status.clone()).unwrap_or_default();
        };
        link.announce(now);
        link.ask_for_tracks(now);
        let beat = link.decks.follow(&self.settings, now);
        *lock(&self.clock) = beat.map(|beat| (beat, self.settings.light_delay_ms));
        link.status(beat.is_some(), now)
    }

    fn report(&mut self, status: SyncStatus) {
        let now = Instant::now();
        if let Some((at, last)) = &self.last_status {
            // A new state is shown at once, and running positions a little later.
            let soon = now.saturating_duration_since(*at) < STATUS_EVERY;
            if *last == status || (soon && last.state == status.state) {
                return;
            }
        }
        (self.on_status)(status.clone());
        self.last_status = Some((now, status));
    }
}

fn failed(error: &io::Error) -> SyncStatus {
    let message = match error.kind() {
        // Windows says that access is denied when the other program does not share its ports.
        ErrorKind::AddrInUse | ErrorKind::PermissionDenied => PORTS_IN_USE.into(),
        _ => format!("Hertz cannot listen for DJ players: {error}."),
    };
    SyncStatus {
        state: SyncState::Error,
        message,
        ..SyncStatus::default()
    }
}

/// Everything that lasts as long as the ports are open.
struct Link {
    network: Network,
    socket: UdpSocket,
    closing: Arc<AtomicBool>,
    readers: Vec<JoinHandle<()>>,
    decks: Decks,
    opened: Instant,
    /// The address of a player, and when the first one was heard.
    player: Option<(Ipv4Addr, Instant)>,
    devices: BTreeMap<u8, Device>,
    library: Library,
    /// For a thread of its own, as a player may take seconds to answer.
    requests: Sender<Request>,
    own_number: u8,
    announced: Option<Instant>,
    announce_at: Instant,
    problem: Option<String>,
}

/// Anything that uses a player number.
struct Device {
    heard: Instant,
    address: Ipv4Addr,
    name: String,
}

impl Link {
    fn open(network: Network, packets: &Sender<Input>, now: Instant) -> io::Result<Self> {
        let mut sockets = Vec::new();
        for port in network.ports {
            let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?;
            socket.set_read_timeout(Some(READ_TIMEOUT))?;
            sockets.push(socket);
        }
        let socket = sockets[0].try_clone()?;
        socket.set_broadcast(true)?;
        let (requests, waiting) = channel();
        let answers = packets.clone();
        // Not waited for at the end, because a silent player could hold it up.
        thread::Builder::new()
            .name("hertz-sync-tracks".into())
            .spawn(move || {
                answer_all(&waiting, network.lookup, |answer| {
                    answers.send(Input::Track(answer)).is_ok()
                });
            })?;
        let mut link = Self {
            network,
            socket,
            closing: Arc::default(),
            readers: Vec::new(),
            decks: Decks::default(),
            opened: now,
            player: None,
            devices: BTreeMap::new(),
            library: Library::default(),
            requests,
            own_number: *OWN_NUMBERS.start(),
            announced: None,
            announce_at: now,
            problem: None,
        };
        let ports = [Port::Announce, Port::Beat, Port::Status];
        for (port, socket) in ports.into_iter().zip(sockets) {
            let (packets, closing) = (packets.clone(), link.closing.clone());
            let reader = thread::Builder::new()
                .name("hertz-sync-port".into())
                .spawn(move || read(port, &socket, &packets, &closing))?;
            link.readers.push(reader);
        }
        Ok(link)
    }

    fn receive(&mut self, from: Ipv4Addr, at: Instant, packet: Packet) {
        match &packet {
            Packet::Hello { number, name } => {
                // Hertz hears itself as well.
                if *number == self.own_number
                    && (self.network.route)(from).is_some_and(|route| route.ip == from)
                {
                    return;
                }
                self.hear(*number, from, name, at);
                let since = self.player.map_or(at, |(_, since)| since);
                self.player = Some((from, since));
            }
            Packet::NumberTaken { number } => {
                self.hear(*number, from, "", at);
            }
            _ => {}
        }
        self.decks.receive(packet, at);
    }

    fn hear(&mut self, number: u8, address: Ipv4Addr, name: &str, heard: Instant) {
        let device = Device {
            heard,
            address,
            name: name.into(),
        };
        self.devices.insert(number, device);
    }

    /// Asks about tracks that were loaded since.
    fn ask_for_tracks(&mut self, now: Instant) {
        for (deck, id) in self.decks.tracks(now) {
            self.library.load(deck, id, now);
        }
        while let Some((deck, id, attempts)) = self.library.due(now) {
            self.library.asked(deck);
            let Some(player) = self.devices.get(&id.player) else {
                let missing = Answer::missing(deck, id);
                self.library.receive(missing, now);
                continue;
            };
            let request = Request {
                deck,
                address: player.address,
                asking: self.speak_for(id, attempts),
                id,
            };
            let _ = self.requests.send(request);
        }
    }

    /// Players check who asks. Most only answer the other players, so Hertz speaks for one of
    /// them, and for another one after each failure.
    fn speak_for(&self, id: TrackId, attempts: usize) -> u8 {
        let Some(player) = self.devices.get(&id.player).filter(|_| id.player < 16) else {
            // rekordbox answers everyone.
            return self.own_number;
        };
        let others = || ASKING_NUMBERS.filter(|n| *n != id.player);
        let known = others().filter(|n| self.devices.contains_key(n));
        let unused = others().filter(|n| !self.devices.contains_key(n));
        let mut numbers: Vec<u8> = known.chain(unused).collect();
        let open = OPEN_PLAYERS.iter().any(|n| player.name.starts_with(n));
        let own_place = if open { 0 } else { numbers.len() };
        numbers.insert(own_place, id.player);
        numbers[attempts % numbers.len()]
    }

    /// Says hello, once it is clear which network the players are on and which number is free.
    fn announce(&mut self, now: Instant) {
        let Some((player, since)) = self.player else {
            return;
        };
        if now < since + LISTEN_FIRST || now < self.announce_at {
            return;
        }
        self.announce_at = now + HELLO_EVERY;
        self.devices
            .retain(|_, device| now.saturating_duration_since(device.heard) < NUMBER_AGE);
        if self.devices.is_empty() {
            // Everyone left, so there is nobody to talk to.
            self.player = None;
            self.announced = None;
            self.problem = None;
            return;
        }
        if self.devices.contains_key(&self.own_number) {
            let free = OWN_NUMBERS.clone().find(|n| !self.devices.contains_key(n));
            let Some(free) = free else {
                self.problem = Some("Too many devices use PRO DJ LINK here.".into());
                return;
            };
            self.own_number = free;
        }
        let Some(route) = (self.network.route)(player) else {
            self.problem = Some(format!(
                "A player uses the address {player}, which this computer cannot reach. Connect \
                 both to the same router, then restart the player with its cable plugged in."
            ));
            return;
        };
        let packet = hello(self.own_number, route.mac, route.ip);
        let target = (route.broadcast, self.network.announce_to);
        self.problem = match self.socket.send_to(&packet, target) {
            Ok(_) => {
                self.announced.get_or_insert(now);
                None
            }
            Err(error) => {
                let mac = if cfg!(target_os = "macos") {
                    " Allow Hertz in System Settings, Privacy & Security, Local Network."
                } else {
                    ""
                };
                Some(format!("Hertz cannot answer the players: {error}.{mac}"))
            }
        };
    }

    fn status(&self, following: bool, now: Instant) -> SyncStatus {
        let deck = self.decks.followed().filter(|_| following);
        let (state, message) = match (deck, self.decks.name()) {
            (Some(deck), Some(name)) => (
                SyncState::Following,
                format!("The tempo follows deck {deck} of {name}."),
            ),
            (_, Some(name)) => (
                SyncState::Waiting,
                format!("Connected to {name}. The tempo follows as soon as a deck plays."),
            ),
            (_, None) => (SyncState::Searching, "Looking for DJ players.".into()),
        };
        let silent = self
            .announced
            .is_some_and(|at| now.saturating_duration_since(at) > ANSWER_TIME)
            && !self.decks.has_status(now)
            && self.decks.has_beat(now);
        let alone = state == SyncState::Searching
            && now.saturating_duration_since(self.opened) > ANSWER_TIME;
        let advice = if self.problem.is_some() {
            self.problem.clone()
        } else if silent {
            Some(ONLY_BEATS.into())
        } else if alone {
            let advice = "Connect the player and this computer to the same router with a network \
                cable, and allow Hertz if the firewall asks.";
            Some(advice.into())
        } else {
            None
        };
        let mut decks = self.decks.live(now);
        for deck in &mut decks {
            if let Some(track) = &mut deck.track {
                let position = deck.position_ms;
                self.library.describe(deck.number, position, track);
            }
        }
        SyncStatus {
            state,
            message,
            advice,
            following: deck,
            decks,
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Relaxed);
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
    }
}

/// Notes when each message came, so that a busy computer does not move the beat.
fn read(port: Port, socket: &UdpSocket, packets: &Sender<Input>, closing: &AtomicBool) {
    let mut buffer = [0; 2048];
    while !closing.load(Ordering::Relaxed) {
        match socket.recv_from(&mut buffer) {
            Ok((length, SocketAddr::V4(from))) => {
                let now = Instant::now();
                if let Some(packet) = parse(port, &buffer[..length]) {
                    let input = Input::Packet(*from.ip(), now, packet);
                    if packets.send(input).is_err() {
                        return;
                    }
                }
            }
            Ok(_) => {}
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            // Such as a network that was unplugged, or a message that was too long. The next one
            // may be fine.
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// The network of this computer that a player is on.
fn find_route(player: Ipv4Addr) -> Option<Route> {
    // Sends nothing. The system only looks up which of its addresses it would use.
    let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    probe.connect((player, 9)).ok()?;
    let IpAddr::V4(own) = probe.local_addr().ok()?.ip() else {
        return None;
    };
    let interfaces = NetworkInterface::show().ok()?;
    interfaces.iter().find_map(|interface| {
        let mask = interface.addr.iter().find_map(|address| match address {
            Addr::V4(v4) if v4.ip == own => v4.netmask,
            _ => None,
        })?;
        // Anything else would go through a router, which does not pass on announcements.
        (own & mask == player & mask).then(|| Route {
            ip: own,
            mac: interface.mac_addr.as_deref().map_or([0; 6], mac),
            broadcast: own | !mask,
        })
    })
}

fn mac(text: &str) -> [u8; 6] {
    let mut bytes = [0; 6];
    for (byte, part) in bytes.iter_mut().zip(text.split([':', '-'])) {
        *byte = u8::from_str_radix(part, 16).unwrap_or(0);
    }
    bytes
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::tests::{serve, ID};
    use crate::packet::tests::{bytes, BEAT, HELLO, PLAYING, POSITION};
    use crate::DeckStatus;

    const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

    /// Plays the recorded messages of an XDJ-AZ to a Hertz on the same computer.
    struct Player {
        socket: UdpSocket,
        network: Network,
    }

    impl Player {
        fn new() -> Self {
            let socket = UdpSocket::bind((HERE, 0)).unwrap();
            socket.set_nonblocking(true).unwrap();
            // Held at the same time, so that they differ.
            let free = [(); 3].map(|()| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap());
            let network = Network {
                ports: free.map(|socket| socket.local_addr().unwrap().port()),
                announce_to: socket.local_addr().unwrap().port(),
                lookup: serve(1, false),
                route: |_| {
                    Some(Route {
                        ip: HERE,
                        mac: [0; 6],
                        broadcast: HERE,
                    })
                },
            };
            Self { socket, network }
        }

        fn send(&self, port: usize, packet: &[u8]) {
            let target = (HERE, self.network.ports[port]);
            self.socket.send_to(packet, target).unwrap();
        }

        /// Whether Hertz said hello since the last call.
        fn heard_hertz(&self) -> bool {
            let mut buffer = [0; 100];
            let mut heard = false;
            while let Ok((length, _)) = self.socket.recv_from(&mut buffer) {
                assert_eq!(buffer[..length], hello(7, [0; 6], HERE));
                heard = true;
            }
            heard
        }
    }

    type Seen = Arc<Mutex<Vec<SyncStatus>>>;

    fn start(network: Network, settings: SyncSettings) -> (Sync, SyncClock, Seen) {
        let seen = Seen::default();
        let list = seen.clone();
        let (sync, clock) = Sync::start_on(network, settings, move |s| lock(&list).push(s));
        (sync, clock, seen)
    }

    fn on() -> SyncSettings {
        SyncSettings {
            on: true,
            ..SyncSettings::default()
        }
    }

    fn wait_for(seen: &Seen, what: impl Fn(&SyncStatus) -> bool) -> SyncStatus {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            if let Some(status) = lock(seen).last().filter(|status| what(status)) {
                return status.clone();
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("last status: {:?}", lock(seen).last());
    }

    #[test]
    fn joins_the_players_and_follows_the_beat() {
        let player = Player::new();
        let (_sync, mut clock, seen) = start(player.network, on());
        wait_for(&seen, |s| s.state == SyncState::Searching);
        assert_eq!(clock.follow(), None);
        let start = Instant::now();
        while !player.heard_hertz() {
            assert!(start.elapsed() < Duration::from_secs(20));
            player.send(0, &bytes(HELLO));
            thread::sleep(Duration::from_millis(100));
        }
        assert!(start.elapsed() >= LISTEN_FIRST);

        // Like the real unit, it sends its status only after Hertz said hello.
        player.send(2, &bytes(PLAYING));
        player.send(1, &bytes(POSITION));
        player.send(1, &bytes(BEAT));
        let status = wait_for(&seen, |s| {
            // The status and the position come on different ports, in any order.
            let deck = s.decks.first();
            let track = deck.and_then(|deck| deck.track.as_ref());
            s.state == SyncState::Following
                && deck.is_some_and(|deck| deck.position_ms.is_some())
                && track.is_some_and(|track| track.version.is_some())
        });
        let deck = DeckStatus {
            number: 1,
            name: "XDJ-AZ".into(),
            playing: true,
            master: true,
            on_air: Some(true),
            bpm: Some(140.0),
            beat: Some(2),
            speed: 1.0,
            track: None,
            position_ms: None,
            length_ms: Some(365_000),
        };
        let live = status.decks[0].clone();
        let track = live.track.clone().unwrap();
        assert!((36_244..38_000).contains(&live.position_ms.unwrap()));
        assert_eq!(
            status.decks,
            [DeckStatus {
                beat: live.beat,
                position_ms: live.position_ms,
                track: live.track,
                ..deck
            }]
        );
        assert_eq!(track.title, "Förändring");
        assert_eq!(track.data.unwrap().detail.len(), 300);
        assert_eq!(status.following, Some(1));
        assert_eq!(status.message, "The tempo follows deck 1 of XDJ-AZ.");

        // The beats stop, and so the tempo is on its own again.
        wait_for(&seen, |s| s.state == SyncState::Waiting);
        assert_eq!(clock.follow(), None);
    }

    #[test]
    fn stays_silent_and_leaves_the_ports_alone_while_it_is_off() {
        let player = Player::new();
        let (sync, _clock, seen) = start(player.network, SyncSettings::default());
        assert_eq!(
            wait_for(&seen, |s| s.state == SyncState::Off).message,
            String::new()
        );
        // This only works when nobody else has the port.
        let taken = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, player.network.ports[1])).unwrap();
        sync.set_settings(on());
        let status = wait_for(&seen, |s| s.state == SyncState::Error);
        assert!(status.message.contains("rekordbox"));
        // Goes on by itself once the other program is closed.
        drop(taken);
        wait_for(&seen, |s| s.state == SyncState::Searching);

        sync.set_settings(SyncSettings::default());
        wait_for(&seen, |s| s.state == SyncState::Off);
        for port in player.network.ports {
            UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).unwrap();
        }
        for _ in 0..15 {
            player.send(0, &bytes(HELLO));
            thread::sleep(Duration::from_millis(200));
        }
        assert!(!player.heard_hertz());
    }

    #[test]
    fn uses_another_number_when_its_own_is_taken() {
        let player = Player::new();
        let (packets, _inbox) = channel();
        let start = Instant::now();
        let mut link = Link::open(player.network, &packets, start).unwrap();
        let hello = |number| Packet::Hello {
            number,
            name: "CDJ-3000".into(),
        };
        let other = Ipv4Addr::new(10, 0, 0, 2);
        link.receive(other, start, hello(7));
        link.receive(other, start, Packet::NumberTaken { number: 8 });
        link.announce(start + LISTEN_FIRST);
        assert_eq!(link.own_number, 9);
        assert!(link.announced.is_some());
        // Once every player is gone, Hertz stops calling.
        link.announce(start + LISTEN_FIRST + NUMBER_AGE);
        assert_eq!(link.player, None);
    }

    #[test]
    fn speaks_for_a_player_that_gets_answers() {
        let player = Player::new();
        let (packets, _inbox) = channel();
        let start = Instant::now();
        let mut link = Link::open(player.network, &packets, start).unwrap();
        let mut hello = |number, name: &str| {
            let name = name.into();
            link.receive(HERE, start, Packet::Hello { number, name });
        };
        hello(1, "XDJ-AZ");
        hello(3, "CDJ-2000NXS2");
        let asking = |player| {
            let id = TrackId { player, ..ID };
            [0, 1, 2, 3, 4].map(|attempts| link.speak_for(id, attempts))
        };
        assert_eq!(asking(1), [1, 3, 2, 4, 1]);
        assert_eq!(asking(3), [1, 2, 4, 3, 1]);
        assert_eq!(asking(17), [7; 5]);
    }

    #[test]
    fn a_mac_address_is_read_in_both_notations() {
        assert_eq!(mac("00:1b:63:84:45:e6"), [0, 0x1b, 0x63, 0x84, 0x45, 0xe6]);
        assert_eq!(mac("00-1B-63-84-45-E6"), [0, 0x1b, 0x63, 0x84, 0x45, 0xe6]);
    }
}
