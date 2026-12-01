//! What the instant replay and a pad held to record take, and from which devices: one choice for both, the window's
//! Quick recording tab.

use super::recorder::{self, Kind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum QuickSources {
    #[default]
    Computer,
    Microphone,
    Both,
}

impl QuickSources {
    /// What this computer can record of them: a Mac that cannot record what it plays takes the microphone, as the
    /// window shows
    pub(super) fn kinds(self) -> Vec<Kind> {
        if !recorder::computer_audio() {
            return vec![Kind::Microphone];
        }
        match self {
            QuickSources::Computer => vec![Kind::Computer],
            QuickSources::Microphone => vec![Kind::Microphone],
            QuickSources::Both => vec![Kind::Microphone, Kind::Computer],
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QuickRecording {
    pub sources: QuickSources,
    /// The devices picked, None for the system's
    pub microphone: Option<String>,
    pub output: Option<String>,
}

impl QuickRecording {
    pub(super) fn device(&self, kind: Kind) -> Option<&str> {
        match kind {
            Kind::Microphone => self.microphone.as_deref(),
            Kind::Computer => self.output.as_deref(),
        }
    }

    /// The choice of a settings file from before it was shared (1.5.0 and older): the replay's devices, and its sources
    /// if it was on, else those of a pad held to record, whose microphone was only the old default
    pub fn from_before(replay: Option<&Value>, pad: Option<&Value>) -> Value {
        let field = |of: Option<&Value>, name: &str| of.and_then(|of| of.get(name)).cloned();
        let replay_on = field(replay, "enabled").and_then(|on| on.as_bool()) == Some(true);
        let sources = if replay_on {
            field(replay, "sources")
        } else {
            field(pad, "sources").filter(|sources| sources != "microphone")
        };
        let mut quick = Map::new();
        for (name, value) in [
            ("sources", sources),
            ("microphone", field(replay, "microphone")),
            ("output", field(replay, "output")),
        ] {
            if let Some(value) = value {
                quick.insert(name.into(), value);
            }
        }
        Value::Object(quick)
    }
}
