use crate::artnet::MAX_PORT_ADDRESS;
use crate::sacn::{MAX_PRIORITY, MAX_SACN_UNIVERSE};
use hertz_model::MAX_UNIVERSE;
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

pub const DEFAULT_PRIORITY: u8 = 100;

/// Saved per computer, not in the project, because each computer has its own network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "Saved")]
pub struct OutputConfig {
    pub enabled: bool,
    /// Show universe, from 1.
    pub universe: u16,
    #[serde(flatten)]
    pub protocol: Protocol,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "protocol",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Protocol {
    ArtNet {
        ip: Ipv4Addr,
        /// The universe number set on the Art-Net device, from 0.
        port_address: u16,
    },
    Sacn {
        /// The universe number set on the sACN device, from 1.
        sacn_universe: u16,
        /// When several computers send the same universe, devices follow the highest one.
        priority: u8,
        /// Sends to this device only. Without it, every device on the network can listen.
        #[serde(default)]
        ip: Option<Ipv4Addr>,
        /// This computer's address on the network to send to. Without it, all networks are used.
        #[serde(default)]
        network: Option<Ipv4Addr>,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Saved {
    #[serde(rename_all = "camelCase")]
    Current {
        enabled: bool,
        universe: u16,
        #[serde(flatten)]
        protocol: Protocol,
    },
    /// Before sACN, every output was Art-Net.
    #[serde(rename_all = "camelCase")]
    First {
        enabled: bool,
        universe: u16,
        ip: Ipv4Addr,
        port_address: u16,
    },
}

impl From<Saved> for OutputConfig {
    fn from(saved: Saved) -> Self {
        match saved {
            Saved::Current {
                enabled,
                universe,
                protocol,
            } => Self {
                enabled,
                universe,
                protocol,
            },
            Saved::First {
                enabled,
                universe,
                ip,
                port_address,
            } => Self {
                enabled,
                universe,
                protocol: Protocol::ArtNet { ip, port_address },
            },
        }
    }
}

impl OutputConfig {
    fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_UNIVERSE).contains(&self.universe) {
            return Err(format!("Universe must be between 1 and {MAX_UNIVERSE}."));
        }
        let device = match self.protocol {
            Protocol::ArtNet { ip, port_address } => {
                if port_address > MAX_PORT_ADDRESS {
                    return Err(format!(
                        "Art-Net universe must be between 0 and {MAX_PORT_ADDRESS}."
                    ));
                }
                Some(ip)
            }
            Protocol::Sacn {
                sacn_universe,
                priority,
                ip,
                ..
            } => {
                if !(1..=MAX_SACN_UNIVERSE).contains(&sacn_universe) {
                    return Err(format!(
                        "sACN universe must be between 1 and {MAX_SACN_UNIVERSE}."
                    ));
                }
                if priority > MAX_PRIORITY {
                    return Err(format!(
                        "sACN priority must be between 0 and {MAX_PRIORITY}."
                    ));
                }
                ip
            }
        };
        if device.is_some_and(|ip| ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast()) {
            return Err("Enter the IP address shown on the device.".into());
        }
        Ok(())
    }

    /// Explains why two outputs cannot run together, if they would reach the same device universe.
    fn conflict(&self, other: &Self) -> Option<String> {
        match (&self.protocol, &other.protocol) {
            (Protocol::ArtNet { ip, port_address }, _) if self.protocol == other.protocol => {
                Some(format!(
                    "Two outputs send to Art-Net universe {port_address} on {ip}. Remove one of \
                     them or change its universe."
                ))
            }
            (
                Protocol::Sacn {
                    sacn_universe: universe,
                    ip,
                    network,
                    ..
                },
                Protocol::Sacn {
                    sacn_universe,
                    ip: other_ip,
                    network: other_network,
                    ..
                },
            ) if universe == sacn_universe => {
                let conflict = match (ip, other_ip) {
                    (Some(ip), Some(other)) => ip == other,
                    // Without a network of its own, an output covers all of them.
                    (None, None) => {
                        network == other_network || network.is_none() || other_network.is_none()
                    }
                    // The one device can hear the other output too, so both must carry the same.
                    _ => self.universe != other.universe,
                };
                conflict.then(|| {
                    format!(
                        "Two outputs send to sACN universe {universe}. Remove one of them or \
                         change its universe."
                    )
                })
            }
            _ => None,
        }
    }
}

/// Checks outputs that will run together.
pub fn validate(configs: &[OutputConfig]) -> Result<(), String> {
    for config in configs {
        config.validate()?;
    }
    let enabled: Vec<_> = configs.iter().filter(|c| c.enabled).collect();
    for (i, config) in enabled.iter().enumerate() {
        if let Some(problem) = enabled[..i].iter().find_map(|c| config.conflict(c)) {
            return Err(problem);
        }
    }
    Ok(())
}
