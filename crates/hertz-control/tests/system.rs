//! Checks the MIDI ports of the real operating system, which differ between Windows and macOS.
#![cfg(any(windows, target_os = "macos"))]

use hertz_control::{MidiSystem, SystemMidi};

#[test]
fn ports_can_be_listed_again_and_again() {
    let mut midi = SystemMidi::default();
    for _ in 0..20 {
        for port in midi.inputs().into_iter().chain(midi.outputs()) {
            assert!(!port.name.is_empty());
        }
    }
}

/// Windows has no virtual ports, so this runs on macOS only. The controller is another program,
/// because macOS reports ports of other programs and real controllers in the same way.
#[cfg(target_os = "macos")]
#[test]
fn a_controller_plugged_in_later_is_found_and_works_both_ways() {
    use hertz_control::Port;
    use midir::ext::{VirtualInput, VirtualOutput};
    use std::process::{Child, Command};
    use std::sync::mpsc::channel;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    const NAME: &str = "Hertz test pad";
    const CHILD: &str = "HERTZ_TEST_PAD";

    if std::env::var_os(CHILD).is_some() {
        // The controller. It answers every message with the same message, one note higher.
        let output = midir::MidiOutput::new(NAME).unwrap();
        let mut output = output.create_virtual(NAME).unwrap();
        let answer = move |_: u64, bytes: &[u8], (): &mut ()| {
            output.send(&[bytes[0], bytes[1] + 1, bytes[2]]).unwrap();
        };
        let input = midir::MidiInput::new(NAME).unwrap();
        let _input = input.create_virtual(NAME, answer, ()).unwrap();
        sleep(Duration::from_secs(60));
        return;
    }

    struct Pad(Child);
    impl Drop for Pad {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn wait_for(midi: &mut SystemMidi, plugged: bool) -> Option<Port> {
        let start = Instant::now();
        loop {
            let port = midi.inputs().into_iter().find(|p| p.name.contains(NAME));
            if port.is_some() == plugged {
                return port;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "still {} after 20 seconds: {:?}",
                if plugged { "missing" } else { "there" },
                midi.inputs()
            );
            sleep(Duration::from_millis(100));
        }
    }

    let mut midi = SystemMidi::default();
    assert!(midi.inputs().iter().all(|p| !p.name.contains(NAME)));
    let pad = Command::new(std::env::current_exe().unwrap())
        .args([
            "a_controller_plugged_in_later_is_found_and_works_both_ways",
            "--exact",
        ])
        .env(CHILD, "1")
        .spawn();
    let pad = Pad(pad.unwrap());

    let port = wait_for(&mut midi, true).unwrap();
    let (heard, inbox) = channel();
    let listening = midi.listen(
        &port,
        Box::new(move |bytes| heard.send(bytes.to_vec()).unwrap()),
    );
    let outputs = midi.outputs();
    let output = outputs.iter().find(|p| p.name.contains(NAME)).unwrap();
    midi.open_output(output)
        .unwrap()
        .send(&[0x90, 5, 100])
        .unwrap();
    let answer = inbox.recv_timeout(Duration::from_secs(10));
    assert_eq!(answer.unwrap(), [0x90, 6, 100]);

    drop(listening);
    drop(pad);
    wait_for(&mut midi, false);
}
