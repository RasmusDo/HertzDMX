//! The open outputs, and saying goodbye to the ones that close.

use crate::lasers::{cut, GOODBYE};
use crate::show::Rendered;
use hertz_model::{DmxOutput, UNIVERSE_SIZE};
use std::sync::mpsc::Sender;

#[derive(Default)]
pub struct Open {
    pub current: Vec<Box<dyn DmxOutput>>,
    /// Closed outputs that still have to turn lasers off, with the number of frames left.
    leaving: Vec<(Box<dyn DmxOutput>, u8)>,
    /// Told when nothing is leaving any more.
    closing: Vec<Sender<()>>,
}

impl Open {
    /// Outputs that go to the same place as before carry on without a break.
    pub fn replace(&mut self, new: Vec<Box<dyn DmxOutput>>) {
        let place = |output: &dyn DmxOutput| (output.target(), output.universe());
        for old in std::mem::replace(&mut self.current, new) {
            let mut current = self.current.iter();
            if !current.any(|new| place(&**new) == place(&*old)) {
                self.leaving.push((old, GOODBYE));
            }
        }
    }

    pub fn close(&mut self, reply: Sender<()>) {
        self.replace(Vec::new());
        self.closing.push(reply);
    }

    pub fn send(&mut self, rendered: &Rendered) {
        let empty = [0; UNIVERSE_SIZE as usize];
        if !self.leaving.is_empty() {
            let dark = cut(&rendered.universes, &rendered.lasers);
            for (output, frames) in &mut self.leaving {
                output.send(dark.get(&output.universe()).unwrap_or(&empty));
                *frames -= 1;
            }
        }
        for output in &mut self.current {
            // A new output for the same place waits until the old one is done.
            let target = output.target();
            if !self.leaving.iter().any(|(old, _)| old.target() == target) {
                output.send(rendered.universes.get(&output.universe()).unwrap_or(&empty));
            }
        }
        self.leaving.retain(|(_, frames)| *frames > 0);
        if self.leaving.is_empty() {
            for reply in self.closing.drain(..) {
                let _ = reply.send(());
            }
        }
    }
}
