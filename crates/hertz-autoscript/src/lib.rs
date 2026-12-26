//! Makes groups, presets, palettes and scenes from the lights in a show: what they can do and where
//! they stand on the stage view. The results are ordinary parts of a show, to change like any
//! other. Looks can also be placed along the music on a timeline. Everything is timed in beats, so it follows whatever sets the tempo.

mod colours;
mod drops;
mod lasers;
mod parts;
mod preview;
mod random;
mod rig;
mod script;
mod song;
mod sound;
mod toolkit;
mod travel;

pub use colours::{lights_in, schemes, Scheme, Shown};
pub use preview::{preview, Preview};
pub use rig::{LeftOut, Reason};
pub use script::{script, Choices, Energy, Function, Made, Parts, Script, STROBE_LIMITS};
pub use song::{along, in_show, Along, Part, Placed, Song};
pub use sound::sound_rig;
pub use travel::FASTEST_BPM;
