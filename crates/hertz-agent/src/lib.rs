//! Lets AI agents read and edit the open show over the Model Context Protocol, while the user goes
//! on working in it. It is off until the user turns it on.

mod bridge;
mod check;
mod desk;
mod items;
mod server;
#[cfg(test)]
mod tests;

pub use bridge::run as run_bridge;
pub use desk::Host;

use desk::Desk;
use hertz_autoscript::STROBE_LIMITS;
use hertz_engine::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use server::Server;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Nothing well known uses this port.
const PORT: u16 = 47_310;

/// They belong to this computer. The bridge reads them too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub on: bool,
    pub port: u16,
    /// Only programs that know it are let in.
    pub key: String,
    /// The most flashes per second in anything that an agent makes.
    pub strobe_limit: f32,
}

impl Settings {
    /// Off, with a key that nobody has seen.
    pub fn new() -> Result<Self, String> {
        let mut key = [0; 24];
        getrandom::fill(&mut key).map_err(|e| format!("There is no key for agents: {e}"))?;
        Ok(Self {
            on: false,
            port: PORT,
            key: key.iter().map(|byte| format!("{byte:02x}")).collect(),
            // The usual advice for events with an audience.
            strobe_limit: 4.0,
        })
    }
}

/// A call that the bridge passes on.
#[derive(Debug, Serialize, Deserialize)]
struct Remote {
    tool: String,
    args: Value,
    agent: Option<String>,
}

/// Handle to the server for agents. It stops when every handle is dropped or it is turned off.
#[derive(Clone)]
pub struct Agents {
    engine: Engine,
    host: Arc<dyn Host>,
    settings: Arc<Mutex<Option<Settings>>>,
    server: Arc<Mutex<Option<Server>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Agents {
    /// Nobody is let in before the first settings.
    pub fn new(engine: Engine, host: Arc<dyn Host>) -> Self {
        Self {
            engine,
            host,
            settings: Arc::default(),
            server: Arc::default(),
        }
    }

    /// Starts or stops the server. Returns the port that it uses.
    pub fn set(&self, settings: Settings) -> Result<Option<u16>, String> {
        let mut server = lock(&self.server);
        let same = |old: &Settings| old.port == settings.port && old.key == settings.key;
        let keep = settings.on && lock(&self.settings).as_ref().is_some_and(same);
        *lock(&self.settings) = Some(settings.clone());
        if !keep {
            *server = None;
        }
        if settings.on && server.is_none() {
            // Without the handle to the server itself, which would keep it running for ever.
            let desk = Self {
                server: Arc::default(),
                ..self.clone()
            };
            *server = Some(Server::start(desk, settings.port, settings.key)?);
        }
        Ok(server.as_ref().map(|server| server.port))
    }

    /// Runs one tool.
    fn call(&self, tool: &str, args: Value, agent: Option<String>) -> Result<Value, String> {
        let settings = lock(&self.settings).clone();
        let settings = settings.filter(|settings| settings.on);
        let settings = settings.ok_or("The user has turned AI agents off in Hertz.")?;
        let limit = settings.strobe_limit;
        let desk = Desk {
            engine: &self.engine,
            host: &*self.host,
            strobe_limit: limit.clamp(*STROBE_LIMITS.start(), *STROBE_LIMITS.end()),
            agent,
        };
        desk.call(tool, args)
    }
}
