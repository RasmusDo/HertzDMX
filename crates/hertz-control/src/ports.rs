//! Finding and opening MIDI ports. Everything goes through `MidiSystem`, so tests need no hardware.

use std::any::Any;

/// A MIDI input or output on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    /// Stays the same while the controller is plugged in.
    pub id: String,
    pub name: String,
}

pub trait MidiSink {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
}

pub type OnMidi = Box<dyn FnMut(&[u8]) + Send>;

/// The MIDI ports of a computer. Lives on the control thread.
pub trait MidiSystem {
    fn inputs(&mut self) -> Vec<Port>;
    fn outputs(&mut self) -> Vec<Port>;
    /// Listens until the returned value is dropped.
    fn listen(&mut self, port: &Port, on_midi: OnMidi) -> Result<Box<dyn Any>, String>;
    fn open_output(&mut self, port: &Port) -> Result<Box<dyn MidiSink>, String>;
}

/// The port that belongs to a controller. Windows and macOS name the same controller slightly
/// differently, so a longer or shorter name also counts, as long as only one port fits.
pub fn find_port<'a>(name: &str, ports: &'a [Port]) -> Option<&'a Port> {
    let wanted = comparable(name);
    if let Some(port) = ports.iter().find(|p| comparable(&p.name) == wanted) {
        return Some(port);
    }
    let mut similar = ports.iter().filter(|p| {
        let name = comparable(&p.name);
        extends(&name, &wanted) || extends(&wanted, &name)
    });
    match (similar.next(), similar.next()) {
        (Some(port), None) => Some(port),
        _ => None,
    }
}

/// Windows cuts names off after 31 characters. Otherwise only whole words may be added.
fn extends(long: &str, short: &str) -> bool {
    !short.is_empty()
        && long.strip_prefix(short).is_some_and(|rest| {
            short.encode_utf16().count() >= 31 || rest.starts_with(|c: char| !c.is_alphanumeric())
        })
}

fn comparable(name: &str) -> String {
    let name = name.trim().to_lowercase();
    // The second port of a controller is "MIDIIN2 (Pad)" for input and "MIDIOUT2 (Pad)" for output.
    match name.strip_prefix("midiout") {
        Some(rest) => format!("midiin{rest}"),
        None => name,
    }
}

/// Windows writes "2- Pad" once a controller has been in a second USB socket.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn without_socket_number(name: &str) -> &str {
    match name.split_once("- ") {
        Some((number, rest))
            if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) =>
        {
            rest
        }
        _ => name,
    }
}

/// Numbers equal controllers in a fixed order: "Pad", "Pad (2)".
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn name_ports(found: impl Iterator<Item = (String, String)>) -> Vec<Port> {
    let mut ports: Vec<Port> = found
        .map(|(id, name)| Port {
            id,
            name: without_socket_number(name.trim()).to_owned(),
        })
        .collect();
    ports.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    let names: Vec<String> = ports.iter().map(|p| p.name.clone()).collect();
    for (index, port) in ports.iter_mut().enumerate() {
        let earlier = names[..index].iter().filter(|n| **n == port.name).count();
        if earlier > 0 {
            port.name = format!("{} ({})", port.name, earlier + 1);
        }
    }
    ports
}

pub use system::SystemMidi;

#[cfg(any(windows, target_os = "macos"))]
mod system {
    use super::{name_ports, MidiSink, MidiSystem, OnMidi, Port};
    use midir::{ConnectErrorKind, Ignore, MidiInput, MidiOutput, MidiOutputConnection};
    use std::any::Any;

    const NAME: &str = "Hertz";

    /// The real MIDI ports of this computer. Nothing else in the program may use MIDI before this
    /// does, or macOS never reports controllers that are plugged in later.
    #[derive(Default)]
    pub struct SystemMidi {
        /// Kept open, because macOS reports new controllers to the first client of a program.
        input: Option<MidiInput>,
        output: Option<MidiOutput>,
    }

    impl MidiSystem for SystemMidi {
        fn inputs(&mut self) -> Vec<Port> {
            if self.input.is_none() {
                self.input = MidiInput::new(NAME).ok();
            }
            receive_port_changes();
            let Some(input) = &self.input else {
                return Vec::new();
            };
            let ports = input.ports().into_iter();
            name_ports(ports.filter_map(|p| Some((p.id(), input.port_name(&p).ok()?))))
        }

        fn outputs(&mut self) -> Vec<Port> {
            if self.output.is_none() {
                self.output = MidiOutput::new(NAME).ok();
            }
            let Some(output) = &self.output else {
                return Vec::new();
            };
            let ports = output.ports().into_iter();
            name_ports(ports.filter_map(|p| Some((p.id(), output.port_name(&p).ok()?))))
        }

        fn listen(&mut self, port: &Port, mut on_midi: OnMidi) -> Result<Box<dyn Any>, String> {
            let mut input = MidiInput::new(NAME).map_err(|e| e.to_string())?;
            input.ignore(Ignore::All);
            let found = input.find_port_by_id(&port.id).ok_or(UNPLUGGED)?;
            let connection = input
                .connect(&found, NAME, move |_, bytes, ()| on_midi(bytes), ())
                .map_err(|e| explain(e.kind()))?;
            Ok(Box::new(connection))
        }

        fn open_output(&mut self, port: &Port) -> Result<Box<dyn MidiSink>, String> {
            let output = MidiOutput::new(NAME).map_err(|e| e.to_string())?;
            let found = output.find_port_by_id(&port.id).ok_or(UNPLUGGED)?;
            let connection = output
                .connect(&found, NAME)
                .map_err(|e| explain(e.kind()))?;
            Ok(Box::new(connection))
        }
    }

    impl MidiSink for MidiOutputConnection {
        fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
            MidiOutputConnection::send(self, bytes).map_err(|e| e.to_string())
        }
    }

    const UNPLUGGED: &str = "The controller was unplugged.";

    fn explain(kind: ConnectErrorKind) -> String {
        match kind {
            ConnectErrorKind::InvalidPort => UNPLUGGED,
            // On Windows, most controllers can only be used by one program at a time.
            ConnectErrorKind::Other(_) => {
                "The controller could not be opened. Close other programs that use it."
            }
        }
        .into()
    }

    /// macOS updates the port list only while the thread that first used MIDI handles its events.
    #[cfg(target_os = "macos")]
    fn receive_port_changes() {
        use core_foundation_sys::runloop::{
            kCFRunLoopDefaultMode, kCFRunLoopRunHandledSource, CFRunLoopRunInMode,
        };
        // SAFETY: this only runs events that are already waiting on the current thread.
        unsafe {
            while CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.0, 1) == kCFRunLoopRunHandledSource {}
        }
    }

    #[cfg(windows)]
    fn receive_port_changes() {}
}

/// Linux support comes later. Until then there are no MIDI ports there.
#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use super::{MidiSink, MidiSystem, OnMidi, Port};
    use std::any::Any;

    #[derive(Default)]
    pub struct SystemMidi;

    impl MidiSystem for SystemMidi {
        fn inputs(&mut self) -> Vec<Port> {
            Vec::new()
        }

        fn outputs(&mut self) -> Vec<Port> {
            Vec::new()
        }

        fn listen(&mut self, _: &Port, _: OnMidi) -> Result<Box<dyn Any>, String> {
            Err("MIDI is not supported on this system yet.".into())
        }

        fn open_output(&mut self, _: &Port) -> Result<Box<dyn MidiSink>, String> {
            Err("MIDI is not supported on this system yet.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ports(names: &[&str]) -> Vec<Port> {
        name_ports(names.iter().map(|n| (format!("id of {n}"), n.to_string())))
    }

    fn found(name: &str, names: &[&str]) -> Option<String> {
        find_port(name, &ports(names)).map(|p| p.name.clone())
    }

    #[test]
    fn a_controller_from_windows_is_found_on_a_mac_and_back() {
        assert_eq!(
            found(
                "nanoKONTROL2",
                &["IAC Driver Bus 1", "nanoKONTROL2 SLIDER/KNOB"]
            )
            .unwrap(),
            "nanoKONTROL2 SLIDER/KNOB"
        );
        assert_eq!(
            found("nanoKONTROL2 SLIDER/KNOB", &["2- nanoKONTROL2"]).unwrap(),
            "nanoKONTROL2"
        );
        // Windows keeps 31 characters.
        let long = "A controller with a very long name";
        assert_eq!(found(long, &[&long[..31]]).unwrap(), &long[..31]);
        assert_eq!(
            found("MIDIIN2 (Pad)", &["MIDIOUT2 (Pad)", "Pad"]).unwrap(),
            "MIDIOUT2 (Pad)"
        );
    }

    #[test]
    fn an_exact_name_wins_and_a_doubtful_one_is_left_to_the_user() {
        assert_eq!(found("Pad", &["Pad Notes", "Pad"]).unwrap(), "Pad");
        assert_eq!(found("Pad", &["Pad Notes", "Pad Control"]), None);
        assert_eq!(found("Pad", &["Padlock"]), None);
        assert_eq!(found("", &["Pad"]), None);
    }

    #[test]
    fn equal_controllers_get_their_own_names() {
        let ports = name_ports(
            [("b", "Pad"), ("a", "3- Pad"), ("c", "Knobs")]
                .map(|(id, name)| (id.to_owned(), name.to_owned()))
                .into_iter(),
        );
        let list: Vec<_> = ports
            .iter()
            .map(|p| (p.id.as_str(), p.name.as_str()))
            .collect();
        assert_eq!(list, [("c", "Knobs"), ("a", "Pad"), ("b", "Pad (2)")]);
    }
}
