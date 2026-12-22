//! Sends DMX over the network with Art-Net and sACN.

mod artnet;
mod config;
mod network;
mod sacn;
mod search;

pub use config::{validate, OutputConfig, Protocol, DEFAULT_PRIORITY};
pub use network::{networks, NetworkInfo};
pub use search::{Found, FoundDevice};
pub use uuid::Uuid;

use artnet::ArtNetOutput;
use hertz_model::DmxOutput;
use network::{alive, Network, Ports};
use sacn::{Destination, SacnOutput};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;

/// Opens outputs. Keep one for as long as the app runs, so that changing one output does not
/// disturb the others.
pub struct Outputs {
    sender: Uuid,
    ports: Ports,
    /// Kept alive by the open outputs, so nothing runs while there are none.
    network: Mutex<Weak<Network>>,
}

impl Outputs {
    /// `sender` tells sACN receivers which computer this is, so it should stay the same.
    pub fn new(sender: Uuid) -> Self {
        Self {
            sender,
            ports: Ports::default(),
            network: Mutex::default(),
        }
    }

    /// Opens every output that is switched on, in the same order. Keep the previous outputs until
    /// the new ones are in use. Those that did not change then continue without a break.
    pub fn open(&self, configs: &[OutputConfig]) -> Result<Vec<Box<dyn DmxOutput>>, String> {
        validate(configs)?;
        let enabled: Vec<_> = configs.iter().filter(|c| c.enabled).collect();
        if enabled.is_empty() {
            return Ok(Vec::new());
        }
        let network = self.network()?;
        let open = |config: &&OutputConfig| -> Box<dyn DmxOutput> {
            match config.protocol {
                Protocol::ArtNet { ip, port_address } => Box::new(ArtNetOutput::new(
                    network.clone(),
                    config.universe,
                    ip,
                    port_address,
                )),
                Protocol::Sacn {
                    sacn_universe,
                    priority,
                    ip,
                    network: route,
                } => Box::new(SacnOutput::new(
                    network.clone(),
                    config.universe,
                    sacn_universe,
                    ip.map_or(Destination::Multicast(route), Destination::Device),
                    priority,
                )),
            }
        };
        let outputs = enabled.iter().map(open).collect();
        network.find_routes();
        Ok(outputs)
    }

    /// Asks every network which Art-Net devices are there. Takes a few seconds and sends no DMX.
    pub fn find_devices(&self) -> Result<Found, String> {
        let networks = networks().map_err(|e| format!("The networks could not be listed: {e}"))?;
        let port = self.ports.artnet;
        let running = self.running().upgrade();
        let searching = |on| {
            if let Some(network) = &running {
                network.searching.store(on, Ordering::Relaxed);
            }
        };
        searching(true);
        let found = search::search(&networks, port, port, search::WAIT, |ip, reply| {
            // Answers come here instead of to the outputs, which would think the device is gone.
            for device in running.iter().flat_map(|n| alive(&n.devices)) {
                if device.ip == ip {
                    device.heard(reply.clone(), true, Instant::now());
                }
            }
        });
        searching(false);
        found
    }

    fn running(&self) -> MutexGuard<'_, Weak<Network>> {
        self.network.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn network(&self) -> Result<Arc<Network>, String> {
        let mut current = self.running();
        if let Some(network) = current.upgrade() {
            return Ok(network);
        }
        let network = Network::start(self.sender, self.ports)
            .map_err(|e| format!("The network could not be used: {e}"))?;
        *current = Arc::downgrade(&network);
        Ok(network)
    }
}

#[cfg(test)]
mod tests;
