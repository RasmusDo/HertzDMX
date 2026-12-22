//! Finds and downloads fixtures on GDTF Share, with the user's own account.
//!
//! The rules at https://gdtf-share.com/help ask every program to let its users sign in themselves,
//! to say who uploaded a file, and to keep the list for a day at most.

use crate::gdtf;
use crate::library::{ModeSummary, SearchText};
use hertz_model::FixtureProfile;
use serde::Serialize;
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::io::Cursor;
use std::time::{Duration, Instant};
use ureq::http::{Response, StatusCode};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Body};

const ADDRESS: &str = "https://gdtf-share.com";
/// GDTF Share renews its list about this often.
const FRESH: Duration = Duration::from_secs(2 * 60 * 60);
const TOO_OLD: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ShareError {
    #[error("GDTF Share does not know this user name and password.")]
    WrongPassword,
    #[error("Sign in to GDTF Share first.")]
    SignedOut,
    #[error("Could not reach GDTF Share. Check the internet connection. ({0})")]
    NoConnection(String),
    /// GDTF Share answered, but not with what was asked for.
    #[error("GDTF Share could not do that: {0}")]
    Refused(String),
    #[error("The downloaded fixture could not be read: {0}.")]
    Unreadable(String),
}

/// Who put a fixture on GDTF Share. Lists of fixtures have to show this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Uploader {
    Manufacturer,
    User,
}

/// A fixture that can be downloaded.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareFixture {
    /// Give this to `GdtfShare::download`.
    pub revision_id: u64,
    /// The ID that the fixture gets in the library, to tell whether it is there already.
    pub id: String,
    pub manufacturer: String,
    pub name: String,
    pub revision: String,
    pub uploader: Uploader,
    pub creator: String,
    /// Stars from 0 to 5, or nothing if nobody has rated it.
    pub rating: Option<f32>,
    /// Seconds since 1970.
    pub modified: u64,
    pub modes: Vec<ModeSummary>,
}

/// A connection to GDTF Share. Its functions wait for the internet, so call them away from the
/// user interface.
pub struct GdtfShare {
    address: String,
    agent: Agent,
    account: Option<Account>,
    list: Option<List>,
}

/// Only kept in memory, to sign in again when GDTF Share ends the session after two hours. It has
/// no `Debug`, so it cannot end up in a log.
struct Account {
    user: String,
    password: String,
}

struct List {
    loaded: Instant,
    fixtures: Vec<(SearchText, ShareFixture)>,
}

impl Default for GdtfShare {
    fn default() -> Self {
        Self::new()
    }
}

impl GdtfShare {
    pub fn new() -> Self {
        Self::at(ADDRESS)
    }

    fn at(address: &str) -> Self {
        Self {
            address: address.to_owned(),
            agent: agent(address),
            account: None,
            list: None,
        }
    }

    /// The name of the user who is signed in.
    pub fn user(&self) -> Option<&str> {
        self.account.as_ref().map(|account| account.user.as_str())
    }

    pub fn sign_in(&mut self, user: &str, password: &str) -> Result<(), ShareError> {
        self.sign_out();
        let account = Account {
            user: user.to_owned(),
            password: password.to_owned(),
        };
        self.log_in(&account)?;
        self.account = Some(account);
        Ok(())
    }

    /// Forgets the account and everything that was loaded with it.
    pub fn sign_out(&mut self) {
        *self = Self::at(&self.address);
    }

    /// Fixtures that match every word of `query`, best matches first.
    pub fn search(&mut self, query: &str, limit: usize) -> Result<Vec<ShareFixture>, ShareError> {
        let list = self.list()?;
        let words = SearchText::new(query).words;
        let mut found: Vec<(u32, &ShareFixture)> = list
            .fixtures
            .iter()
            .filter_map(|(text, fixture)| Some((text.rank(&words)?, fixture)))
            .collect();
        found.sort_by_cached_key(|(rank, fixture)| {
            let stars = fixture.rating.unwrap_or(0.0) * 100.0;
            (
                *rank,
                fixture.manufacturer.to_lowercase(),
                fixture.name.to_lowercase(),
                // Several people can upload the same light.
                fixture.uploader,
                Reverse(stars as u32),
                Reverse(fixture.modified),
            )
        });
        let found = found.into_iter().take(limit);
        Ok(found.map(|(_, fixture)| fixture.clone()).collect())
    }

    /// Downloads a fixture. `Library::add` saves it.
    pub fn download(&mut self, revision_id: u64) -> Result<FixtureProfile, ShareError> {
        let path = format!("/apis/public/downloadFile.php?rid={revision_id}");
        let file = self.get(&path)?;
        let mut profile = gdtf::read(Cursor::new(file)).map_err(ShareError::Unreadable)?;
        let listed = self.list.iter().flat_map(|list| &list.fixtures);
        let listed = listed
            .map(|(_, fixture)| fixture)
            .find(|fixture| fixture.revision_id == revision_id);
        if let Some(source) = &mut profile.source {
            source.library = "GDTF Share".into();
            if let Some(listed) = listed.filter(|f| !f.creator.is_empty()) {
                source.authors = vec![listed.creator.clone()];
            }
        }
        Ok(profile)
    }

    fn list(&mut self) -> Result<&List, ShareError> {
        if self.account.is_none() {
            return Err(ShareError::SignedOut);
        }
        let age = self.list.as_ref().map(|list| list.loaded.elapsed());
        if age.is_none_or(|age| age > FRESH) {
            match self.load_list() {
                Ok(list) => self.list = Some(list),
                // Yesterday's list is better than none when the connection drops.
                Err(ShareError::NoConnection(_)) if age.is_some_and(|age| age < TOO_OLD) => {}
                Err(e) => return Err(e),
            }
        }
        self.list.as_ref().ok_or(ShareError::SignedOut)
    }

    fn load_list(&mut self) -> Result<List, ShareError> {
        let answer = self.get("/apis/public/getList.php")?;
        let answer: Value = serde_json::from_slice(&answer)
            .map_err(|_| ShareError::Refused("the list is damaged".into()))?;
        let Some(fixtures) = answer["list"].as_array() else {
            return Err(refused(&answer));
        };
        let fixtures = fixtures.iter().filter_map(read_fixture).map(|fixture| {
            let text = format!("{} {}", fixture.manufacturer, fixture.name);
            (SearchText::new(&text), fixture)
        });
        Ok(List {
            loaded: Instant::now(),
            fixtures: fixtures.collect(),
        })
    }

    /// Reads a page that needs an account, and signs in again if the session has ended.
    fn get(&mut self, path: &str) -> Result<Vec<u8>, ShareError> {
        let account = self.account.as_ref().ok_or(ShareError::SignedOut)?;
        let request = || self.agent.get(format!("{}{path}", self.address)).call();
        let mut answer = request().map_err(no_connection)?;
        if answer.status() == StatusCode::UNAUTHORIZED {
            self.log_in(account)?;
            answer = request().map_err(no_connection)?;
        }
        let status = answer.status();
        let body = read_body(answer)?;
        if status.is_success() {
            Ok(body)
        } else {
            Err(refused_with(status, &body))
        }
    }

    fn log_in(&self, account: &Account) -> Result<(), ShareError> {
        let body = json!({ "user": account.user, "password": account.password });
        let answer = self
            .agent
            .post(format!("{}/apis/public/login.php", self.address))
            .content_type("application/json")
            .send(body.to_string())
            .map_err(no_connection)?;
        let status = answer.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(ShareError::WrongPassword);
        }
        let body = read_body(answer)?;
        let accepted = serde_json::from_slice::<Value>(&body)
            .is_ok_and(|answer| answer["result"].as_bool() == Some(true));
        if status.is_success() && accepted {
            Ok(())
        } else {
            Err(refused_with(status, &body))
        }
    }
}

fn agent(address: &str) -> Agent {
    // The system's own TLS and certificates, like a browser on the same computer.
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .https_only(address.starts_with("https:"))
        .http_status_as_error(false)
        .user_agent(concat!("Hertz/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into()
}

fn no_connection(error: ureq::Error) -> ShareError {
    ShareError::NoConnection(error.to_string())
}

fn read_body(answer: Response<Body>) -> Result<Vec<u8>, ShareError> {
    let mut body = answer.into_body();
    let body = body.with_config().limit(MAX_BYTES).read_to_vec();
    body.map_err(|e| match e {
        ureq::Error::BodyExceedsLimit(_) => ShareError::Refused("the file is too large".into()),
        other => no_connection(other),
    })
}

fn refused_with(status: StatusCode, body: &[u8]) -> ShareError {
    match serde_json::from_slice::<Value>(body) {
        Ok(answer) if answer["error"].is_string() => refused(&answer),
        _ => ShareError::Refused(format!("it answered with error {}", status.as_u16())),
    }
}

fn refused(answer: &Value) -> ShareError {
    let error = answer["error"].as_str().unwrap_or("it gave no reason");
    ShareError::Refused(error.to_owned())
}

/// Reads one entry of the list. Numbers can be written as text.
fn read_fixture(entry: &Value) -> Option<ShareFixture> {
    let text = |name: &str| entry[name].as_str().unwrap_or_default().trim().to_owned();
    let number = |value: &Value| {
        let written = value.as_str().and_then(|text| text.trim().parse().ok());
        value.as_f64().or(written).filter(|n: &f64| n.is_finite())
    };
    let name = text("fixture");
    if name.is_empty() {
        return None;
    }
    let modes = entry["modes"].as_array().into_iter().flatten();
    Some(ShareFixture {
        revision_id: number(&entry["rid"])? as u64,
        id: format!("gdtf/{}", text("uuid").to_lowercase()),
        manufacturer: text("manufacturer"),
        name,
        revision: text("revision"),
        uploader: if text("uploader").to_lowercase().starts_with("manu") {
            Uploader::Manufacturer
        } else {
            Uploader::User
        },
        creator: text("creator"),
        rating: number(&entry["rating"])
            .map(|stars| stars as f32)
            .filter(|stars| *stars > 0.0),
        modified: number(&entry["lastModified"]).unwrap_or(0.0) as u64,
        modes: modes
            .map(|mode| ModeSummary {
                name: mode["name"].as_str().unwrap_or_default().to_owned(),
                channels: number(&mode["dmxfootprint"]).unwrap_or(0.0) as u16,
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Answers like GDTF Share. A session lasts for `requests` pages.
    struct Fake {
        address: String,
        log: Arc<Mutex<Vec<String>>>,
    }

    fn fake(requests: usize) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let log: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = log.clone();
        std::thread::spawn(move || {
            let mut session = 0;
            let mut left = 0;
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
                let (mut length, mut cookie) = (0, String::new());
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    let header = header.trim().to_lowercase();
                    if let Some(value) = header.strip_prefix("content-length: ") {
                        length = value.parse().unwrap();
                    } else if let Some(value) = header.strip_prefix("cookie: ") {
                        cookie = value.to_owned();
                    } else if header.is_empty() {
                        break;
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                seen.lock().unwrap().push(path.clone());

                let signed_in = left > 0 && cookie == format!("session={session}");
                let mut headers = String::new();
                let (status, answer): (u16, Vec<u8>) = if path.ends_with("login.php") {
                    let given: Value = serde_json::from_slice(&body).unwrap();
                    if given == json!({ "user": "lamp", "password": "se\"cret" }) {
                        session += 1;
                        left = requests;
                        headers = format!("Set-Cookie: session={session}; path=/\r\n");
                        (200, br#"{"result":true,"notice":"Welcome"}"#.to_vec())
                    } else {
                        (
                            401,
                            br#"{"result":false,"error":"No valid user."}"#.to_vec(),
                        )
                    }
                } else if !signed_in {
                    (401, br#"{"result":false,"error":"Unauthorized."}"#.to_vec())
                } else {
                    left -= 1;
                    match path.rsplit('/').next().unwrap() {
                        "getList.php" => (200, LIST.into()),
                        "downloadFile.php?rid=7" => (200, gdtf_file()),
                        "downloadFile.php?rid=8" => (200, b"not a fixture".to_vec()),
                        _ => (
                            404,
                            br#"{"result":false,"error":"File not found."}"#.to_vec(),
                        ),
                    }
                };
                let length = answer.len();
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n{headers}\r\n"
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(&answer).unwrap();
            }
        });
        Fake { address, log }
    }

    const LIST: &str = r#"{"result":true,"timestamp":1,"list":[
        {"rid":5,"fixture":"Spot 1","manufacturer":"Acme","revision":"v1","lastModified":1600000000,
         "uploader":"User","rating":"4.5","creator":"Someone","uuid":"AB-2","modes":[]},
        {"rid":"7","fixture":"Spot 1","manufacturer":"Acme","revision":"v2","lastModified":1700000000,
         "uploader":"Manuf.","rating":null,"creator":"Acme Ltd","uuid":"AB-1",
         "modes":[{"name":"Basic","dmxfootprint":1}]},
        {"rid":9,"fixture":"Wash","manufacturer":"Other","uploader":"User","modes":null},
        {"rid":10,"fixture":null}]}"#;

    fn gdtf_file() -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("description.xml", options).unwrap();
        let xml = r#"<GDTF><FixtureType Name="Spot 1" Manufacturer="Acme" FixtureTypeID="AB-1"><DMXModes>
            <DMXMode Name="Basic"><DMXChannels><DMXChannel Offset="1" Geometry="Body">
            <LogicalChannel Attribute="Dimmer"><ChannelFunction Attribute="Dimmer"/></LogicalChannel>
            </DMXChannel></DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#;
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn fixtures_can_be_found_and_downloaded() {
        let fake = fake(100);
        let mut share = GdtfShare::at(&fake.address);
        assert!(matches!(share.search("", 5), Err(ShareError::SignedOut)));
        share.sign_in("lamp", "se\"cret").unwrap();
        assert_eq!(share.user(), Some("lamp"));

        let found = share.search("spot acme", 5).unwrap();
        assert_eq!(found.len(), 2);
        // The manufacturer's own file comes first.
        assert_eq!(found[0].revision_id, 7);
        assert_eq!(found[0].uploader, Uploader::Manufacturer);
        assert_eq!((found[0].rating, found[1].rating), (None, Some(4.5)));
        assert_eq!(found[0].modes[0].channels, 1);
        assert_eq!(share.search("", 50).unwrap().len(), 3);

        let profile = share.download(7).unwrap();
        assert_eq!(profile.id, found[0].id);
        let source = profile.source.unwrap();
        assert_eq!(
            (source.library.as_str(), &source.authors[..]),
            ("GDTF Share", &["Acme Ltd".to_owned()][..])
        );
        let error = share.download(8).unwrap_err();
        assert!(matches!(error, ShareError::Unreadable(_)));
        let error = share.download(99).unwrap_err();
        assert!(matches!(error, ShareError::Refused(e) if e == "File not found."));

        // The list is loaded once.
        let log = fake.log.lock().unwrap();
        assert_eq!(log.iter().filter(|p| p.ends_with("getList.php")).count(), 1);
    }

    #[test]
    fn a_session_that_ends_is_renewed() {
        let fake = fake(1);
        let mut share = GdtfShare::at(&fake.address);
        share.sign_in("lamp", "se\"cret").unwrap();
        share.search("spot", 5).unwrap();
        share.download(7).unwrap();
        let log = fake.log.lock().unwrap();
        assert_eq!(log.iter().filter(|p| p.ends_with("login.php")).count(), 2);
    }

    #[test]
    fn a_wrong_password_is_not_a_missing_connection() {
        let fake = fake(1);
        let mut share = GdtfShare::at(&fake.address);
        let error = share.sign_in("lamp", "guess").unwrap_err();
        assert!(matches!(error, ShareError::WrongPassword));
        assert_eq!(share.user(), None);

        // Nothing listens on a port that was just given back.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", closed.local_addr().unwrap());
        drop(closed);
        let mut share = GdtfShare::at(&address);
        let error = share.sign_in("lamp", "hidden-word").unwrap_err();
        assert!(matches!(error, ShareError::NoConnection(_)));
        assert!(!format!("{error} {error:?}").contains("hidden-word"));
    }

    #[test]
    fn signing_out_forgets_everything() {
        let fake = fake(100);
        let mut share = GdtfShare::at(&fake.address);
        share.sign_in("lamp", "se\"cret").unwrap();
        share.search("spot", 5).unwrap();
        share.sign_out();
        assert!(matches!(share.download(7), Err(ShareError::SignedOut)));
        assert!(matches!(share.search("", 5), Err(ShareError::SignedOut)));
    }
}
