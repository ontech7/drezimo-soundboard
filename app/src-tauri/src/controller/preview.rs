//! The Pages editor's preview: a sound played as its pad would, at the pad's volume, and stopped from the same button.
//! It goes through Voicemod like any other play, so the others hear it too.

use super::Controller;
use crate::press_again::Command;
use crate::soundboard::PlaybackMode;
use crate::voicemod::{Request, VoicemodStatus};
use std::time::Instant;

impl Controller {
    /// `volume`: the pad's own, in percent, or None for Voicemod's
    pub fn preview_sound(&mut self, id: &str, volume: Option<u8>, now: Instant) {
        if self.voicemod != VoicemodStatus::Connected {
            return;
        }
        let Some(sound) = self.sounds.get(id).filter(|sound| sound.enabled).cloned() else {
            return;
        };
        self.stop_preview(now);
        // Playing already, from a pad or a macro: the preview takes it over, its button then stops it
        if self.playback.state(id).is_some() {
            self.preview = Some(sound.id);
            return;
        }
        self.command(Command::KeyDown, &sound, now);
        self.preview_volume(&sound.id, volume);
        self.sound_started();
        self.last = Some((sound.name.clone(), now));
        self.preview = Some(sound.id);
    }

    /// The pad's volume changed while it plays
    pub fn set_preview_volume(&mut self, volume: Option<u8>) {
        if let Some(id) = self.previewing().map(str::to_string) {
            self.preview_volume(&id, volume);
        }
    }

    pub fn stop_preview(&mut self, now: Instant) {
        let Some(id) = self.preview.take() else {
            return;
        };
        if self.playback.state(&id).is_none() {
            return;
        }
        let Some(sound) = self.sounds.get(&id).cloned() else {
            return;
        };
        // While held, for Voicemod: let go first, or it plays on
        if sound.playback_mode == PlaybackMode::PlayLoopOnPress {
            self.command(Command::KeyUp, &sound, now);
        }
        self.stop_one(&id, now);
    }

    /// The sound previewed, while it plays
    pub fn previewing(&self) -> Option<&str> {
        self.preview.as_deref()
    }

    /// A preview that ended by itself is over: the same sound played later is no longer it
    pub(super) fn update_preview(&mut self) {
        if self
            .preview
            .as_ref()
            .is_some_and(|id| self.playback.state(id).is_none())
        {
            self.preview = None;
        }
    }

    /// Through the bridge, else every sound: the only stop Voicemod has without it
    fn stop_one(&mut self, id: &str, now: Instant) {
        if self.single_stop {
            self.request(Request::StopSound(id.to_string()));
            self.playback.stop(id, now);
        } else {
            self.stop_every_sound(now);
        }
    }

    fn preview_volume(&mut self, id: &str, volume: Option<u8>) {
        if !self.single_stop {
            return;
        }
        // Voicemod's own volume, when the pad has none: one left from an earlier preview would stay otherwise
        let volume = volume.map_or_else(
            || self.mixer.saved_volume(id),
            |percent| Some(f32::from(percent) / 100.0),
        );
        if let Some(volume) = volume {
            self.request(Request::SetSoundVolume {
                id: id.to_string(),
                volume,
            });
            self.mixer.play_at(id, volume);
        }
    }
}
