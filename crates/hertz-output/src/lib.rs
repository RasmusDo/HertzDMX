//! Sends DMX over the network with Art-Net and sACN.

mod artnet;
mod config;
mod network;
mod sacn;

pub use config::{validate, OutputConfig, Protocol, DEFAULT_PRIORITY};
pub use network::{networks, NetworkInfo};
pub use uuid::Uuid;

use artnet::ArtNetOutput;
use hertz_model::DmxOutput;
use network::{Network, Ports};
use sacn::{Destination, SacnOutput};
use std::sync::{Arc, Mutex, PoisonError, Weak};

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

    fn network(&self) -> Result<Arc<Network>, String> {
        let mut current = self.network.lock().unwrap_or_else(PoisonError::into_inner);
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
