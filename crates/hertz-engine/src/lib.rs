//! Owns the show, turns it into DMX and keeps the output running.

mod arrange;
mod clock;
mod edit;
mod effects;
mod lasers;
mod layers;
mod outputs;
mod patch;
mod playback;
mod recolour;
mod runtime;
mod show;
mod timeline;
mod trial;
mod visuals;

pub use clock::LiveBeat;
pub use edit::{NewLane, NewLooks, ScenePlace};
pub use lasers::LaserSlots;
pub use patch::{edited, plan, Place, Planned};
pub use playback::{LiveScene, Phase};
pub use runtime::{Engine, Event, LiveFrame, OutputStatus};
pub use show::{Command, LiveEffect, LiveFixture, Rendered, Show, Snapshot};
pub use timeline::LiveTimeline;
pub use trial::Trial;
pub use visuals::{LiveVisuals, ReadRig, Role, SoundLight, SoundLook, SoundRig};
