use super::*;
use hertz_model::OutputState;
use std::net::{Ipv4Addr, UdpSocket};
use std::time::Duration;

const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

fn artnet(universe: u16, port_address: u16) -> OutputConfig {
    OutputConfig {
        enabled: true,
        universe,
        protocol: Protocol::ArtNet {
            ip: HERE,
            port_address,
        },
    }
}

fn sacn(universe: u16, sacn_universe: u16, ip: Option<Ipv4Addr>) -> OutputConfig {
    OutputConfig {
        enabled: true,
        universe,
        protocol: Protocol::Sacn {
            sacn_universe,
            priority: DEFAULT_PRIORITY,
            ip,
            network: None,
        },
    }
}

/// A stand-in for a device, and outputs that send to it.
fn device() -> (UdpSocket, Outputs) {
    let socket = UdpSocket::bind((HERE, 0)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    let port = socket.local_addr().unwrap().port();
    let mut outputs = Outputs::new(Uuid::from_u128(7));
    outputs.ports = Ports {
        artnet: port,
        sacn: port,
    };
    (socket, outputs)
}

fn receive(socket: &UdpSocket) -> Option<Vec<u8>> {
    let mut buffer = [0; 2000];
    let length = socket.recv(&mut buffer).ok()?;
    Some(buffer[..length].to_vec())
}

#[test]
fn settings_from_before_sacn_still_open() {
    let old = r#"[{"enabled":true,"ip":"2.0.0.10","universe":1,"portAddress":3}]"#;
    let configs: Vec<OutputConfig> = serde_json::from_str(old).unwrap();
    let expected = OutputConfig {
        enabled: true,
        universe: 1,
        protocol: Protocol::ArtNet {
            ip: Ipv4Addr::new(2, 0, 0, 10),
            port_address: 3,
        },
    };
    assert_eq!(configs, [expected]);
}

#[test]
fn settings_survive_saving() {
    let configs = [artnet(1, 0), sacn(2, 5, None), sacn(3, 6, Some(HERE))];
    let json = serde_json::to_value(&configs).unwrap();
    assert_eq!(json[0]["protocol"], "artNet");
    assert_eq!(json[1]["sacnUniverse"], 5);
    let read: Vec<OutputConfig> = serde_json::from_value(json).unwrap();
    assert_eq!(read, configs);
}

#[test]
fn outputs_that_would_disturb_each_other_are_refused() {
    let other = Some(Ipv4Addr::new(2, 0, 0, 9));
    let on = |network| {
        let mut config = sacn(1, 1, None);
        if let Protocol::Sacn { network: n, .. } = &mut config.protocol {
            *n = network;
        }
        config
    };
    for (a, b, fine) in [
        (artnet(1, 0), artnet(1, 1), true),
        (artnet(1, 0), artnet(2, 0), false),
        (artnet(1, 1), sacn(2, 1, None), true),
        (sacn(1, 1, None), sacn(2, 2, None), true),
        (sacn(1, 1, None), sacn(2, 1, None), false),
        (sacn(1, 1, None), sacn(1, 1, None), false),
        (sacn(1, 1, None), sacn(1, 1, other), true),
        (sacn(1, 1, None), sacn(2, 1, other), false),
        (sacn(1, 1, Some(HERE)), sacn(2, 1, other), true),
        (sacn(1, 1, other), sacn(2, 1, other), false),
        (on(Some(HERE)), on(other), true),
        (on(Some(HERE)), on(None), false),
    ] {
        let off = OutputConfig {
            enabled: false,
            ..b.clone()
        };
        assert_eq!(
            validate(&[a.clone(), b.clone()]).is_ok(),
            fine,
            "{a:?} {b:?}"
        );
        assert!(validate(&[a, off]).is_ok());
    }
}

#[test]
fn impossible_settings_are_refused() {
    let mut priority = sacn(1, 1, None);
    if let Protocol::Sacn { priority, .. } = &mut priority.protocol {
        *priority = 201;
    }
    for bad in [
        artnet(0, 0),
        artnet(257, 0),
        artnet(1, 0x8000),
        sacn(1, 0, None),
        sacn(1, 64000, None),
        sacn(1, 1, Some(Ipv4Addr::BROADCAST)),
        priority,
    ] {
        assert!(validate(std::slice::from_ref(&bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn every_universe_arrives_with_its_own_values() {
    let (device, outputs) = device();
    let configs: Vec<_> = (1..=256)
        .map(|u| match u % 2 {
            0 => artnet(u, u - 1),
            _ => sacn(u, u, Some(HERE)),
        })
        .collect();
    let mut open = outputs.open(&configs).unwrap();
    assert_eq!(open.len(), 256);
    // In small groups, because the test receiver is slower than a real network.
    for outputs in open.chunks_mut(16) {
        for output in outputs.iter_mut() {
            output.send(&[(output.universe() - 1) as u8; 512]);
        }
        for output in outputs.iter() {
            let packet = receive(&device).unwrap();
            let (universe, first) = match output.universe() % 2 {
                0 => (u16::from_le_bytes([packet[14], packet[15]]) + 1, 18),
                _ => (u16::from_be_bytes([packet[113], packet[114]]), 126),
            };
            assert_eq!(universe, output.universe());
            assert_eq!(packet[first..], [(universe - 1) as u8; 512]);
        }
    }
}

#[test]
fn saving_the_settings_does_not_interrupt_unchanged_outputs() {
    let (device, outputs) = device();
    let (kept, removed) = (sacn(1, 1, Some(HERE)), sacn(2, 2, Some(HERE)));
    let mut before = outputs.open(&[kept.clone(), removed]).unwrap();
    for output in &mut before {
        output.send(&[1; 512]);
        assert_eq!(receive(&device).unwrap()[111], 0);
    }

    let mut after = outputs.open(std::slice::from_ref(&kept)).unwrap();
    drop(before);
    for sequence in 1..=3 {
        let end = receive(&device).unwrap();
        assert_eq!((end[114], end[111], end[112]), (2, sequence, 0x40));
    }
    after[0].send(&[1; 512]);
    let next = receive(&device).unwrap();
    assert_eq!((next[114], next[111], next[112]), (1, 1, 0));

    // Art-Net devices drop packets that are out of order, so its counter carries on too.
    let mut before = outputs.open(&[artnet(1, 0)]).unwrap();
    drop(after);
    while receive(&device).is_some() {}
    before[0].send(&[1; 512]);
    let mut after = outputs.open(&[artnet(1, 0)]).unwrap();
    drop(before);
    after[0].send(&[1; 512]);
    let counts = [(); 2].map(|()| receive(&device).unwrap()[12]);
    assert_eq!(counts, [1, 2]);
}

#[test]
fn a_missing_network_is_reported() {
    let (_, outputs) = device();
    let mut config = sacn(1, 1, None);
    if let Protocol::Sacn { network, .. } = &mut config.protocol {
        // Reserved for documentation, so no computer has it.
        *network = Some(Ipv4Addr::new(192, 0, 2, 1));
    }
    let mut open = outputs.open(&[config]).unwrap();
    open[0].send(&[0; 512]);
    let health = open[0].status();
    assert_eq!(health.state, OutputState::Error);
    assert!(health.message.contains("192.0.2.1"), "{}", health.message);
}
