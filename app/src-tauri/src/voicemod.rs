//! The link to Voicemod's Control API (docs/project.md, section 8): a WebSocket on this computer, opened by the
//! Voicemod app, that plays the sounds and reports the soundboards and Voicemod's switches.

use crate::mixer::Channel;
use crate::soundboard::{PlaybackMode, Soundboard, Voice};
use crate::voicemod_bridge::{Bridge, BridgeEvent, NewSound, Refusal};
use base64::prelude::{BASE64_STANDARD, Engine};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const URL: &str = "ws://localhost:59129/v1/";
/// Built in from the environment or the repository's .env file, see build.rs
const CLIENT_KEY: Option<&str> = option_env!("VOICEMOD_CLIENT_KEY");
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_AFTER: Duration = Duration::from_secs(3);
/// A rejected key does not get better by asking often
const REJECTED_RETRY_AFTER: Duration = Duration::from_secs(60);

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum VoicemodStatus {
    #[default]
    Connecting,
    Connected,
    /// Voicemod is not running, or not answering
    Unreachable,
    KeyRejected,
    /// The app was built without a client key
    MissingKey,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Exactly a click on the sound in Voicemod; the key-up only matters to the sounds that play while held
    PlaySound {
        id: String,
        key_down: bool,
    },
    StopAllSounds,
    /// One sound only, through Voicemod's bridge (src/voicemod_bridge.rs); every sound while it is not found
    StopSound(String),
    LoadVoice(String),
    ToggleMuteForMe,
    ToggleVoiceChanger,
    ToggleHearMyself,
    ToggleMuteMic,
    ToggleBackground,
    /// Answered only for a sound or voice Voicemod knows
    GetPicture(Picture),
    /// The bridge's only, dropped while it is not found. `enabled` false mutes the channel, as Voicemod's mixer does
    SetGain {
        channel: Channel,
        gain: f32,
        enabled: bool,
    },
    /// For the play under way, through the bridge only
    SetSoundVolume {
        id: String,
        volume: f32,
    },
    /// The sounds' saved volumes, through the bridge only: Voicemod asks its servers for them
    ReadSoundVolumes,
    /// A sound's own mode or saved volume in Voicemod, for good, through the bridge only
    SetSoundOptions {
        id: String,
        mode: Option<PlaybackMode>,
        volume: Option<f32>,
        /// Whether it stops every other sound when it starts
        stops_others: Option<bool>,
    },
    /// The soundboards again, as after a sound's options changed: Voicemod does not tell the Control API
    ReadSoundboards,
    /// Some of a sound's own options for a while, as for a macro's run, through the bridge only: answered with
    /// `VoicemodEvent::OptionsApplied`
    OverrideSoundOptions {
        id: String,
        stops_others: Option<bool>,
        /// Whether it mutes the other sounds while it plays
        mutes_others: Option<bool>,
        loops: Option<bool>,
        /// What a press does while it plays
        mode: Option<PlaybackMode>,
        /// Putting them back as they were, which can wait for a fresh read of the options
        restore: bool,
    },
}

/// The picture of a sound or a voice, by its id
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    Sound(String),
    Voice(String),
}

impl Request {
    /// The Control API's action, none for what only the bridge does
    fn action(&self) -> Option<(&'static str, Value)> {
        Some(match self {
            Self::PlaySound { id, key_down } => ("playMeme", json!({ "FileName": id, "IsKeyDown": key_down })),
            Self::LoadVoice(id) => ("loadVoice", json!({ "voiceID": id })),
            Self::GetPicture(Picture::Sound(id)) => ("getBitmap", json!({ "memeId": id })),
            Self::GetPicture(Picture::Voice(id)) => ("getBitmap", json!({ "voiceID": id })),
            Self::StopAllSounds | Self::StopSound(_) => ("stopAllMemeSounds", json!({})),
            Self::ToggleMuteForMe => ("toggleMuteMemeForMe", json!({})),
            Self::ToggleVoiceChanger => ("toggleVoiceChanger", json!({})),
            Self::ToggleHearMyself => ("toggleHearMyVoice", json!({})),
            Self::ToggleMuteMic => ("toggleMuteMic", json!({})),
            Self::ToggleBackground => ("toggleBackground", json!({})),
            Self::ReadSoundboards => ("getAllSoundboard", json!({})),
            Self::SetGain { .. }
            | Self::SetSoundVolume { .. }
            | Self::ReadSoundVolumes
            | Self::SetSoundOptions { .. }
            | Self::OverrideSoundOptions { .. } => {
                return None;
            }
        })
    }
}

#[derive(Debug, PartialEq)]
pub enum VoicemodEvent {
    Status(VoicemodStatus),
    Soundboards(Vec<Soundboard>),
    /// Every voice, and the one loaded
    Voices {
        voices: Vec<Voice>,
        current: Option<String>,
    },
    /// The voice loaded now, wherever it was picked
    CurrentVoice(String),
    License(License),
    /// The soundboard picked in Voicemod's window
    ActiveSoundboard(String),
    MuteForMe(bool),
    VoiceChanger(bool),
    HearMyself(bool),
    MuteMic(bool),
    Background(bool),
    /// A PNG or JPEG file, none if Voicemod has no picture for it
    Picture {
        of: Picture,
        file: Option<Vec<u8>>,
    },
    /// Voicemod's own version, once per connection
    Version(String),
    /// Whether a single sound can be stopped: Voicemod's bridge was found
    SingleSoundStop(bool),
    /// Voicemod's program, by its full path, from the bridge's process: to open it again while it is closed
    Program(PathBuf),
    /// A mixer channel's gain, from the bridge, and whether it is on when Voicemod tells. `ours`: the app's own
    /// change coming back
    MixerGain {
        channel: Channel,
        gain: f32,
        enabled: Option<bool>,
        ours: bool,
    },
    /// Each sound's volume saved in Voicemod, 0 to 1, from the bridge
    SoundVolumes(HashMap<String, f32>),
    /// A sound's own options changed as the app asked, through the bridge
    SoundChanged,
    /// Options changed for a while answered, through the bridge: `changed` false when Voicemod refused
    OptionsApplied {
        sound: String,
        changed: bool,
    },
    /// Each sound's length from its file, through the bridge, in seconds
    SoundLengths(HashMap<String, f32>),
}

/// The user's Voicemod licence: Pro includes every sound and voice
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum License {
    Free,
    Pro,
}

#[derive(Clone)]
pub struct Voicemod {
    requests: UnboundedSender<Request>,
    bridge: Bridge,
}

impl Voicemod {
    /// Connects to Voicemod in the background, again whenever it goes away; `on_event` runs on the async runtime.
    pub fn start(on_event: impl Fn(VoicemodEvent) + Send + Sync + 'static) -> Self {
        let (requests, outgoing) = mpsc::unbounded_channel();
        let on_event = Arc::new(on_event);
        let found = on_event.clone();
        let bridge = Bridge::start(move |event| {
            found(match event {
                BridgeEvent::Found(there) => VoicemodEvent::SingleSoundStop(there),
                BridgeEvent::Program(program) => VoicemodEvent::Program(program),
                BridgeEvent::Gain {
                    channel,
                    gain,
                    enabled,
                    ours,
                } => VoicemodEvent::MixerGain {
                    channel,
                    gain,
                    enabled,
                    ours,
                },
                BridgeEvent::SoundVolumes(volumes) => VoicemodEvent::SoundVolumes(volumes),
                BridgeEvent::SoundChanged => VoicemodEvent::SoundChanged,
                BridgeEvent::OptionsApplied { sound, changed } => VoicemodEvent::OptionsApplied { sound, changed },
                BridgeEvent::SoundLengths(lengths) => VoicemodEvent::SoundLengths(lengths),
            })
        });
        tauri::async_runtime::spawn(keep_connected(outgoing, move |event| on_event(event), bridge.clone()));
        Self { requests, bridge }
    }

    /// Sends a request to Voicemod. Dropped if Voicemod is not connected.
    pub fn send(&self, request: Request) {
        // The connection task lives as long as the app, unless the build has no key
        let _ = self.requests.send(request);
    }

    /// Adds a sound to one of the user's own soundboards, through the bridge: its id in Voicemod. The soundboards are
    /// read again, so that the new sound shows everywhere.
    pub async fn add_sound(&self, sound: NewSound) -> Result<String, Refusal> {
        let added = self.bridge.add_sound(sound).await;
        if added.is_ok() {
            self.send(Request::ReadSoundboards);
        }
        added
    }

    pub async fn remove_sound(&self, sound: &str, soundboard: &str) -> Result<(), Refusal> {
        let removed = self.bridge.remove_sound(sound, soundboard).await;
        self.send(Request::ReadSoundboards);
        removed
    }

    pub async fn make_soundboard(&self, name: &str) -> Result<String, Refusal> {
        let made = self.bridge.make_soundboard(name).await;
        if made.is_ok() {
            self.send(Request::ReadSoundboards);
        }
        made
    }

    /// Whether sounds can be added and removed now: through the bridge only
    pub fn takes_sounds(&self) -> bool {
        self.bridge.is_there()
    }

    /// No connection: the requests go to the receiver returned.
    #[cfg(test)]
    pub fn unconnected() -> (Self, UnboundedReceiver<Request>) {
        let (requests, sent) = mpsc::unbounded_channel();
        (
            Self {
                requests,
                bridge: Bridge::absent(),
            },
            sent,
        )
    }
}

async fn keep_connected(mut requests: UnboundedReceiver<Request>, on_event: impl Fn(VoicemodEvent), bridge: Bridge) {
    let Some(key) = CLIENT_KEY.filter(|key| !key.is_empty()) else {
        on_event(VoicemodEvent::Status(VoicemodStatus::MissingKey));
        return;
    };
    let mut status = VoicemodStatus::Connecting;
    loop {
        let retry_after = match tokio::time::timeout(CONNECT_TIMEOUT, connect(key)).await {
            Ok(Ok(socket)) => {
                // Requests made while Voicemod was away are stale
                while requests.try_recv().is_ok() {}
                report(&mut status, VoicemodStatus::Connected, &on_event);
                if let Err(error) = exchange(socket, &mut requests, &on_event, &bridge).await {
                    crate::errors::log(format!("lost the connection to Voicemod: {}", socket_error(&error)));
                }
                report(&mut status, VoicemodStatus::Unreachable, &on_event);
                RETRY_AFTER
            }
            Ok(Err(Registration::Rejected(reason))) => {
                crate::errors::log(format!("Voicemod rejected the client key: {reason}"));
                report(&mut status, VoicemodStatus::KeyRejected, &on_event);
                REJECTED_RETRY_AFTER
            }
            // Not running, still starting, or not answering
            Ok(Err(Registration::Failed)) | Err(_) => {
                report(&mut status, VoicemodStatus::Unreachable, &on_event);
                RETRY_AFTER
            }
        };
        tokio::time::sleep(retry_after).await;
    }
}

/// A system error is worded in the system's language: in English instead
fn socket_error(error: &tungstenite::Error) -> String {
    match error {
        tungstenite::Error::Io(error) => crate::errors::in_english(error),
        other => other.to_string(),
    }
}

fn report(status: &mut VoicemodStatus, new: VoicemodStatus, on_event: &impl Fn(VoicemodEvent)) {
    if *status != new {
        *status = new;
        on_event(VoicemodEvent::Status(new));
    }
}

enum Registration {
    Rejected(String),
    Failed,
}

impl From<tungstenite::Error> for Registration {
    fn from(_: tungstenite::Error) -> Self {
        Self::Failed
    }
}

/// Opens the socket and registers the app with its client key.
async fn connect(key: &str) -> Result<Socket, Registration> {
    let (mut socket, _) = tokio_tungstenite::connect_async(URL).await?;
    socket
        .send(frame("registerClient", json!({ "clientKey": key })))
        .await?;
    // Voicemod greets first, then answers the registration
    while let Some(message) = socket.next().await {
        if let Message::Text(text) = message? {
            match parse(&text) {
                Some(Incoming::Registered) => return Ok(socket),
                Some(Incoming::Rejected(reason)) => return Err(Registration::Rejected(reason)),
                _ => {}
            }
        }
    }
    Err(Registration::Failed)
}

/// Asks for the current state, then passes requests and events until Voicemod goes away.
async fn exchange(
    mut socket: Socket,
    requests: &mut UnboundedReceiver<Request>,
    on_event: &impl Fn(VoicemodEvent),
    bridge: &Bridge,
) -> Result<(), tungstenite::Error> {
    // The voices before the soundboards: the board starts on the first page whatever comes first
    for action in [
        "getVoices",
        "getAllSoundboard",
        "getUserLicense",
        "getMuteMemeForMeStatus",
        "getVoiceChangerStatus",
        "getHearMyselfStatus",
        "getMuteMicStatus",
        "getBackgroundEffectStatus",
    ] {
        socket.send(frame(action, json!({}))).await?;
    }
    let mut license = None;
    let mut version_known = false;
    loop {
        tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    if !version_known && let Some(version) = app_version(&text) {
                        version_known = true;
                        on_event(VoicemodEvent::Version(version));
                    }
                    if let Some(Incoming::Event(event)) = parse(&text) {
                        // Another licence locks or unlocks sounds and voices: their lists again
                        if let VoicemodEvent::License(new) = event {
                            if license.is_some_and(|old| old != new) {
                                for action in ["getVoices", "getAllSoundboard"] {
                                    socket.send(frame(action, json!({}))).await?;
                                }
                            }
                            license = Some(new);
                        }
                        on_event(event);
                    }
                }
                // Pings are answered by tungstenite
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(error),
                None => return Ok(()),
            },
            Some(request) = requests.recv() => {
                if let Request::PlaySound { id, key_down: true } = &request {
                    bridge.pressed(id);
                }
                // Waits for Voicemod to stop it, so that a press asked next comes after it
                let stopped_alone = match &request {
                    Request::StopSound(id) => bridge.stop_sound(id).await,
                    Request::SetGain { channel, gain, enabled } => {
                        bridge.set_gain(*channel, *gain, *enabled);
                        true
                    }
                    Request::SetSoundVolume { id, volume } => {
                        bridge.set_sound_volume(id, *volume);
                        true
                    }
                    Request::ReadSoundVolumes => {
                        bridge.read_sounds();
                        true
                    }
                    Request::SetSoundOptions {
                        id,
                        mode,
                        volume,
                        stops_others,
                    } => {
                        bridge.set_sound_options(id, sound_options(*mode, *volume, *stops_others));
                        true
                    }
                    Request::OverrideSoundOptions {
                        id,
                        stops_others,
                        mutes_others,
                        loops,
                        mode,
                        restore,
                    } => {
                        let mut changes = sound_options(*mode, None, *stops_others);
                        if let Some(mutes_others) = mutes_others {
                            changes.insert("muteOtherSounds".into(), (*mutes_others).into());
                        }
                        if let Some(loops) = loops {
                            changes.insert("loop".into(), (*loops).into());
                        }
                        bridge.override_sound_options(id, changes, *restore);
                        true
                    }
                    _ => false,
                };
                if !stopped_alone && let Some((action, payload)) = request.action() {
                    socket.send(frame(action, payload)).await?;
                }
            }
        }
    }
}

/// As Voicemod's window names them
fn sound_options(
    mode: Option<PlaybackMode>,
    volume: Option<f32>,
    stops_others: Option<bool>,
) -> serde_json::Map<String, Value> {
    let mut options = serde_json::Map::new();
    if let Some(mode) = mode.and_then(PlaybackMode::option_name) {
        options.insert("reproductionMode".into(), mode.into());
    }
    if let Some(volume) = volume {
        options.insert("volume".into(), volume.clamp(0.0, 1.0).into());
    }
    if let Some(stops_others) = stops_others {
        options.insert("stopOtherSounds".into(), stops_others.into());
    }
    options
}

fn frame(action: &str, payload: Value) -> Message {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed).to_string();
    Message::text(json!({ "id": id, "action": action, "payload": payload }).to_string())
}

#[derive(Debug, PartialEq)]
enum Incoming {
    Registered,
    Rejected(String),
    Event(VoicemodEvent),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    action_type: Option<String>,
    action: Option<String>,
    #[serde(default)]
    payload: Value,
    #[serde(default)]
    action_object: Value,
}

/// Most of Voicemod's messages carry its version.
fn app_version(text: &str) -> Option<String> {
    let message: Value = serde_json::from_str(text).ok()?;
    Some(message["appVersion"].as_str()?.to_string())
}

fn parse(text: &str) -> Option<Incoming> {
    let envelope: Envelope = serde_json::from_str(text).ok()?;
    let kind = envelope.action_type.or(envelope.action)?;
    let object = &envelope.action_object;
    let switch = || object["value"].as_bool();

    let event = match kind.as_str() {
        "registerClient" => {
            let status = [&envelope.payload["status"], &object["status"]]
                .into_iter()
                .find(|status| !status.is_null())?;
            return Some(match status["code"].as_u64() {
                Some(200) => Incoming::Registered,
                _ => Incoming::Rejected(status["description"].as_str().unwrap_or_default().to_string()),
            });
        }
        "getAllSoundboard" => match Vec::<Soundboard>::deserialize(&object["soundboards"]) {
            Ok(soundboards) => VoicemodEvent::Soundboards(soundboards),
            Err(error) => {
                crate::errors::log(format!("unexpected soundboard list from Voicemod: {error}"));
                return None;
            }
        },
        "getVoices" => match Vec::<Voice>::deserialize(&object["voices"]) {
            Ok(voices) => VoicemodEvent::Voices {
                voices,
                current: object["currentVoice"].as_str().map(str::to_string),
            },
            Err(error) => {
                crate::errors::log(format!("unexpected voice list from Voicemod: {error}"));
                return None;
            }
        },
        "getCurrentVoice" | "voiceChangedEvent" | "voiceLoadedEvent" => {
            VoicemodEvent::CurrentVoice(object["voiceID"].as_str()?.to_string())
        }
        "getUserLicense" | "licenseTypeChanged" => {
            VoicemodEvent::License(License::deserialize(&object["licenseType"]).ok()?)
        }
        "getActiveSoundboardProfile" => {
            let id = envelope.payload["profileId"]
                .as_str()
                .or(object["profileId"].as_str())?;
            VoicemodEvent::ActiveSoundboard(id.to_string())
        }
        // Voicemod 3.17 answers the status requests with the toggle actions. For Mute for me it tells whether the user
        // hears the sounds: true while its mixer's soundboard channel for them is on (measured with 3.17.45)
        "toggleMuteMemeForMe" | "getMuteMemeForMeStatus" => VoicemodEvent::MuteForMe(!switch()?),
        "toggleVoiceChanger" | "getVoiceChangerStatus" => VoicemodEvent::VoiceChanger(switch()?),
        "voiceChangerEnabledEvent" => VoicemodEvent::VoiceChanger(true),
        "voiceChangerDisabledEvent" => VoicemodEvent::VoiceChanger(false),
        "toggleHearMyVoice" | "getHearMyselfStatus" => VoicemodEvent::HearMyself(switch()?),
        "toggleMuteMic" | "getMuteMicStatus" => VoicemodEvent::MuteMic(switch()?),
        "toggleBackground" | "getBackgroundEffectStatus" => VoicemodEvent::Background(switch()?),
        "getBitmap" => {
            let of = match (object["memeId"].as_str(), object["voiceID"].as_str()) {
                (Some(id), _) => Picture::Sound(id.to_string()),
                (None, Some(id)) => Picture::Voice(id.to_string()),
                (None, None) => return None,
            };
            // A voice's picture also comes on its selected tile's background: the plain one fits the window
            let file = ["transparent", "default"]
                .into_iter()
                .filter_map(|variant| object["result"][variant].as_str())
                .find(|data| !data.is_empty())
                .and_then(|data| BASE64_STANDARD.decode(data).ok());
            VoicemodEvent::Picture { of, file }
        }
        _ => return None,
    };
    Some(Incoming::Event(event))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sounds_options_take_voicemods_names() {
        let options = sound_options(Some(PlaybackMode::PlayOverlap), Some(1.4), Some(false));
        assert_eq!(options["reproductionMode"], "playOverlap");
        assert_eq!(options["volume"], 1.0, "never past Voicemod's top");
        assert_eq!(options["stopOtherSounds"], false);
        assert!(sound_options(None, None, None).is_empty(), "only what changes");
    }

    // Shapes recorded from Voicemod 3.17.43

    #[test]
    fn reads_voicemods_version() {
        let answer = r#"{"actionType": "commandNotFound", "actionObject": {}, "appVersion": "3.17.43"}"#;
        assert_eq!(app_version(answer).as_deref(), Some("3.17.43"));
        assert_eq!(app_version(r#"{"actionType": "playMeme"}"#), None);
    }

    #[test]
    fn reads_the_registration_answer() {
        let greeting = r#"{"appVersion": "3.17.43", "msg": "Pending authentication", "server": "Kestrel"}"#;
        assert_eq!(parse(greeting), None);

        let authorized = r#"{"action": "registerClient", "actionID": "1", "actionObject": {"status": {"code": 200,
            "description": "Authorized"}}, "actionType": "registerClient", "id": "1",
            "payload": {"status": {"code": 200, "description": "Authorized"}}}"#;
        assert_eq!(parse(authorized), Some(Incoming::Registered));

        let rejected = r#"{"actionType": "registerClient", "actionObject": {"status": {"code": 401,
            "description": "Unauthorized"}}}"#;
        assert_eq!(parse(rejected), Some(Incoming::Rejected("Unauthorized".into())));

        let no_status = r#"{"actionType": "registerClient", "payload": {}}"#;
        assert_eq!(parse(no_status), None);
    }

    #[test]
    fn reads_the_switches() {
        let cases = [
            ("toggleMuteMemeForMe", true, VoicemodEvent::MuteForMe(false)),
            ("toggleVoiceChanger", false, VoicemodEvent::VoiceChanger(false)),
            ("toggleHearMyVoice", true, VoicemodEvent::HearMyself(true)),
        ];
        for (action, value, expected) in cases {
            let message =
                format!(r#"{{"actionID": "9", "actionObject": {{"value": {value}}}, "actionType": "{action}"}}"#);
            assert_eq!(parse(&message), Some(Incoming::Event(expected)), "{action}");
        }
        let enabled = r#"{"actionType": "voiceChangerEnabledEvent"}"#;
        assert_eq!(parse(enabled), Some(Incoming::Event(VoicemodEvent::VoiceChanger(true))));
    }

    #[test]
    fn reads_the_voices_and_the_licence() {
        let list = r#"{"actionType": "getVoices", "actionObject": {"currentVoice": "v2", "voices": [{"id": "v1",
            "friendlyName": "Dark", "enabled": true, "favorited": false, "isNew": false, "isCustom": false,
            "bitmapChecksum": "x"}]}}"#;
        let Some(Incoming::Event(VoicemodEvent::Voices { voices, current })) = parse(list) else {
            panic!("a voice list");
        };
        assert_eq!((voices[0].name.as_str(), current.as_deref()), ("Dark", Some("v2")));

        let changed = r#"{"actionType": "voiceChangedEvent", "actionObject": {"voiceID": "v1"}}"#;
        assert_eq!(
            parse(changed),
            Some(Incoming::Event(VoicemodEvent::CurrentVoice("v1".into())))
        );
        let licence = r#"{"actionType": "getUserLicense", "actionObject": {"licenseType": "free"}}"#;
        assert_eq!(
            parse(licence),
            Some(Incoming::Event(VoicemodEvent::License(License::Free)))
        );
        assert_eq!(
            Request::LoadVoice("v1".into()).action(),
            Some(("loadVoice", json!({ "voiceID": "v1" })))
        );
    }

    #[test]
    fn reads_the_soundboards_and_the_active_one() {
        let list = r#"{"actionType": "getAllSoundboard", "actionObject": {"soundboards": [{"enabled": true,
            "id": "b1", "name": "My first soundboard", "showProLogo": false, "sounds": [{"enabled": true, "id": "s1",
            "name": "Honk", "playbackMode": "PlayRestart", "loop": false}]}]}}"#;
        let Some(Incoming::Event(VoicemodEvent::Soundboards(soundboards))) = parse(list) else {
            panic!("a soundboard list");
        };
        assert_eq!(soundboards[0].sounds[0].name, "Honk");

        let active = r#"{"action": "getActiveSoundboardProfile", "payload": {"profileId": "b1"}}"#;
        assert_eq!(
            parse(active),
            Some(Incoming::Event(VoicemodEvent::ActiveSoundboard("b1".into())))
        );
    }

    #[test]
    fn ignores_everything_else() {
        let not_found =
            r#"{"actionObject": {"commandName": "", "commandNotFound": "true"}, "actionType": "commandNotFound"}"#;
        for text in [not_found, r#"{"actionType": "playMeme"}"#, "not json"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn writes_the_requests() {
        let play = Request::PlaySound {
            id: "s1".into(),
            key_down: true,
        };
        assert_eq!(
            play.action(),
            Some(("playMeme", json!({ "FileName": "s1", "IsKeyDown": true })))
        );
        assert_eq!(Request::ToggleHearMyself.action().unwrap().0, "toggleHearMyVoice");
        let gain = Request::SetGain {
            channel: Channel::Microphone,
            gain: 1.0,
            enabled: true,
        };
        let volume = Request::SetSoundVolume {
            id: "s1".into(),
            volume: 0.5,
        };
        assert_eq!(gain.action(), None, "the bridge's only");
        assert_eq!(volume.action(), None, "the bridge's only");
        assert_eq!(Request::ReadSoundVolumes.action(), None, "the bridge's only");

        let Message::Text(text) = frame("stopAllMemeSounds", json!({})) else {
            panic!("a text message")
        };
        let sent: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(sent["action"], "stopAllMemeSounds");
        assert!(sent["id"].as_str().is_some_and(|id| !id.is_empty()));
    }

    #[test]
    fn asks_for_the_pictures_and_reads_them() {
        assert_eq!(
            Request::GetPicture(Picture::Voice("v1".into())).action(),
            Some(("getBitmap", json!({ "voiceID": "v1" })))
        );
        assert_eq!(
            Request::GetPicture(Picture::Sound("s1".into())).action(),
            Some(("getBitmap", json!({ "memeId": "s1" })))
        );

        // "iVBORw==" is the start of a PNG file
        let voice = r#"{"actionType": "getBitmap", "actionObject": {"voiceID": "v1",
            "result": {"default": "AAAA", "selected": "AAAA", "transparent": "iVBORw=="}}}"#;
        let sound = r#"{"actionType": "getBitmap", "actionObject": {"memeId": "s1",
            "result": {"default": "iVBORw==", "image": "iVBORw=="}}}"#;
        let empty = r#"{"actionType": "getBitmap", "actionObject": {"memeId": "s2", "result": {"default": ""}}}"#;
        let png = Some(vec![0x89, b'P', b'N', b'G']);
        let picture = |of, file| Some(Incoming::Event(VoicemodEvent::Picture { of, file }));
        assert_eq!(parse(voice), picture(Picture::Voice("v1".into()), png.clone()));
        assert_eq!(parse(sound), picture(Picture::Sound("s1".into()), png));
        assert_eq!(parse(empty), picture(Picture::Sound("s2".into()), None));
    }
}
