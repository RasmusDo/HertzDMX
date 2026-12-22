use crate::Universe;
use serde::{Deserialize, Serialize};

/// Somewhere DMX can be sent. All methods run on the frame loop, so they must never block.
pub trait DmxOutput: Send {
    fn label(&self) -> String;
    /// Where the values go. Two outputs with the same target would disturb each other.
    fn target(&self) -> String {
        self.label()
    }
    /// The show universe this output carries.
    fn universe(&self) -> u16;
    /// Sends one frame. Problems show up in `status`, because the next frame tries again anyway.
    fn send(&mut self, data: &Universe);
    fn status(&self) -> OutputHealth;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutputState {
    /// Waiting for the network or for a device to answer.
    Connecting,
    Sending,
    /// Hertz sends, but the lights probably do not get it.
    Warning,
    /// Nothing is sent.
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputHealth {
    pub state: OutputState,
    /// One or two sentences for the user.
    pub message: String,
}

impl OutputHealth {
    pub fn new(state: OutputState, message: impl Into<String>) -> Self {
        Self {
            state,
            message: message.into(),
        }
    }
}
