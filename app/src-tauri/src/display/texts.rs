//! The words on the display, in the simulator's languages: English and Italian, as picked in the settings.

use crate::press_again::PressAgain;
use crate::soundboard::{Action, PlaybackMode};
use crate::tasks::Task;
use std::time::Duration;

pub struct Texts {
    pub ready: &'static str,
    pub no_sound: &'static str,
    /// The name of a sound outside the soundboards, played from Voicemod's Community
    pub community: &'static str,
    pub soundboards: &'static str,
    pub favourites: &'static str,
    pub voices: &'static str,
    /// What a voice pad does, when peeked
    pub voice: &'static str,
    /// Voicemod is not running
    pub open_voicemod: &'static str,
    /// Under a page of the user's own, its pads that need no Voicemod working meanwhile
    pub voicemod_closed: &'static str,
    pub connecting: &'static str,
    /// Voicemod refused the app's key: a newer app has a valid one
    pub update_app: &'static str,
    pub looped: &'static str,
    pub stop: &'static str,
    /// Where the voice loaded shows, while the voice changer is off
    pub voice_off: &'static str,
    pub row: &'static str,
    pub empty: &'static str,
    pub locked: &'static str,
    /// In place of the name, when a pad outside the licence is pressed
    pub pro_only: &'static str,
    pub stops_others: &'static str,
    /// A pad that stops every sound when pressed again, when peeked
    pub stops_all: &'static str,
    /// What an action pad does, when peeked
    pub action: &'static str,
    /// Before a page's name, on a pad that opens it
    pub go_to: &'static str,
    /// What a macro pad does, when peeked
    pub macro_info: &'static str,
    /// Above a volume the knob changes
    pub volume: &'static str,
    pub soundboard_others: &'static str,
    pub soundboard_you: &'static str,
    pub soundboard_all: &'static str,
    pub microphone: &'static str,
    /// The knob would change the volume of the sound playing, and none plays
    pub nothing_playing: &'static str,
    /// What the knob would do needs Voicemod's bridge, or a value it has not told yet
    pub not_available: &'static str,
    pub volumes_reset: &'static str,
    /// The display on the PC screen: the knob's button among the latest inputs
    pub knob: &'static str,
    /// The function keys, as printed on the case
    pub keys: [&'static str; 6],
    /// The display on the PC screen, before any input
    pub press_something: &'static str,
    pub wheel: Wheel,
    pub replay: Replay,
    pub pad_recording: PadRecording,
    pub games: Games,
    decimal_separator: char,
    modes: Modes,
    actions: Actions,
}

/// The action wheel's words, on the display and the PC screen
pub struct Wheel {
    pub heading: &'static str,
    /// At the centre, where nothing happens
    pub cancel: &'static str,
    pub page: &'static str,
    /// The soundboard menu, as a slice
    pub menu: &'static str,
    /// A page or a macro deleted since
    pub missing: &'static str,
    /// Under the wheel on the PC screen: opened by turning the knob held, or by a press
    pub let_go: &'static str,
    pub press: &'static str,
    /// On the display, at the centre
    pub let_go_closes: &'static str,
    pub press_closes: &'static str,
}

/// What saving an instant replay did: on the display, then on the PC overlay's notice
pub struct Replay {
    pub saved: &'static str,
    pub off: &'static str,
    pub silent: &'static str,
    pub failed: &'static str,
    pub to_cut: &'static str,
    pub sent: &'static str,
    pub off_title: &'static str,
    pub off_text: &'static str,
    pub silent_text: &'static str,
    pub failed_text: &'static str,
}

/// Recording on an empty pad held down: while it records, then what it did
pub struct PadRecording {
    pub recording: &'static str,
    pub let_go: &'static str,
    pub pad: &'static str,
    pub saving: &'static str,
    pub saved_on: &'static str,
    pub ready: &'static str,
    pub kept: &'static str,
    pub kept_text: &'static str,
    pub waiting: &'static str,
    pub silent: &'static str,
    pub silent_text: &'static str,
    pub failed: &'static str,
    pub failed_text: &'static str,
}

/// The game room's words, on the display
pub struct Games {
    pub room: &'static str,
    /// In the order of `games::Game::ALL`
    pub names: [&'static str; 5],
    pub record: &'static str,
    pub no_record: &'static str,
    pub watch: &'static str,
    pub your_turn: &'static str,
    pub wrong: &'static str,
    pub wait: &'static str,
    pub go: &'static str,
    pub too_soon: &'static str,
    pub step: &'static str,
    pub average: &'static str,
    pub end: &'static str,
    pub new_record: &'static str,
    pub closed: &'static str,
    pub points: &'static str,
    pub level: &'static str,
    pub moves: &'static str,
}

/// The playback modes' names
struct Modes {
    restart: &'static str,
    /// A pad that starts its sound from the start when pressed again
    start_over: &'static str,
    overlap: &'static str,
    stop: &'static str,
    pause: &'static str,
    hold: &'static str,
}

/// The action pads' own names
struct Actions {
    stop_sounds: &'static str,
    mute_mic: &'static str,
    voice_changer: &'static str,
    random_voice: &'static str,
    hear_myself: &'static str,
    mute_for_me: &'static str,
    background: &'static str,
    go_to_page: &'static str,
    overlay: &'static str,
    reset_volumes: &'static str,
    save_replay: &'static str,
    game_room: &'static str,
    shortcut: &'static str,
    open: &'static str,
    type_text: &'static str,
    random_sound: &'static str,
    roulette: &'static str,
}

impl Texts {
    pub fn task_name(&self, task: &Task) -> &'static str {
        let names = &self.actions;
        match task {
            Task::Shortcut { .. } => names.shortcut,
            Task::Open { .. } => names.open,
            Task::Type { .. } => names.type_text,
            Task::RandomSound { .. } => names.random_sound,
            Task::Roulette { .. } => names.roulette,
        }
    }

    pub fn action_name(&self, action: Action) -> &'static str {
        let names = &self.actions;
        match action {
            Action::StopSounds => names.stop_sounds,
            Action::MuteMic => names.mute_mic,
            Action::VoiceChanger => names.voice_changer,
            Action::RandomVoice => names.random_voice,
            Action::HearMyself => names.hear_myself,
            Action::MuteForMe => names.mute_for_me,
            Action::Background => names.background,
            Action::GoToPage => names.go_to_page,
            Action::Overlay => names.overlay,
            Action::ResetVolumes => names.reset_volumes,
            Action::SaveReplay => names.save_replay,
            Action::GameRoom => names.game_room,
        }
    }

    /// The row overview's heading, such as "ROW 2/6", from row 0.
    pub fn row_heading(&self, row: usize, rows: usize) -> String {
        format!("{} {}/{rows}", self.row, row + 1)
    }

    /// Seconds to a tenth, such as "1.5s".
    pub fn seconds(&self, duration: Duration) -> String {
        format!("{:.1}s", duration.as_secs_f64()).replace('.', &self.decimal_separator.to_string())
    }

    pub fn mode(&self, mode: PlaybackMode) -> &'static str {
        match mode {
            PlaybackMode::PlayRestart => self.modes.restart,
            PlaybackMode::PlayOverlap => self.modes.overlap,
            PlaybackMode::PlayStop => self.modes.stop,
            PlaybackMode::PlayPause => self.modes.pause,
            PlaybackMode::PlayLoopOnPress => self.modes.hold,
            PlaybackMode::Unknown => "",
        }
    }

    /// What a pad pressed again does: the sound's own mode, or what the user picked.
    pub fn press_again(&self, does: PressAgain, mode: PlaybackMode) -> &'static str {
        match does {
            PressAgain::Voicemod => self.mode(mode),
            PressAgain::Restart => self.modes.start_over,
            PressAgain::Overlap => self.modes.overlap,
            PressAgain::Stop => self.modes.stop,
            PressAgain::Pause => self.modes.pause,
            PressAgain::Hold => self.modes.hold,
        }
    }
}

pub const ENGLISH: Texts = Texts {
    ready: "Ready",
    no_sound: "No sound",
    community: "Community",
    soundboards: "SOUNDBOARDS",
    favourites: "★ Favourites",
    voices: "Voices",
    voice: "VOICE",
    open_voicemod: "OPEN IT ON THE COMPUTER",
    voicemod_closed: "VOICEMOD IS CLOSED",
    connecting: "CONNECTING",
    update_app: "UPDATE THE APP",
    looped: "LOOP",
    stop: "STOP",
    voice_off: "VOICE OFF",
    row: "ROW",
    empty: "EMPTY",
    locked: "NOT IN LICENCE",
    pro_only: "PRO ONLY",
    stops_others: "STOPS OTHERS",
    stops_all: "STOPS ALL",
    action: "ACTION",
    go_to: "Go to",
    macro_info: "MACRO",
    volume: "VOLUME",
    soundboard_others: "SOUNDBOARD OTHERS",
    soundboard_you: "SOUNDBOARD YOU",
    soundboard_all: "SOUNDBOARD ALL",
    microphone: "MICROPHONE",
    nothing_playing: "NO SOUND",
    not_available: "NOT AVAILABLE",
    volumes_reset: "VOLUMES RESET",
    knob: "Knob",
    keys: ["◀ PAGE", "PAGE ▶", "STOP", "MUTE ME", "VOICE", "HEAR ME"],
    press_something: "Press a key or turn the knob",
    wheel: Wheel {
        heading: "WHEEL",
        cancel: "Cancel",
        page: "PAGE",
        menu: "Soundboards",
        missing: "Not there",
        let_go: "Let go to pick · at the centre, nothing happens",
        press: "Press to pick · at the centre, it closes",
        let_go_closes: "LET GO TO CLOSE",
        press_closes: "PRESS TO CLOSE",
    },
    replay: Replay {
        saved: "Replay saved",
        off: "Replay off",
        silent: "Nothing heard",
        failed: "Not saved",
        to_cut: "In Sounds, ready to cut",
        sent: "Sent to Voicemod",
        off_title: "Instant replay is off",
        off_text: "Turn it on in Sounds",
        silent_text: "The last seconds were silent",
        failed_text: "Diagnostics says why",
    },
    pad_recording: PadRecording {
        recording: "REC",
        let_go: "Let go to save",
        pad: "Pad",
        saving: "Saving…",
        saved_on: "On pad",
        ready: "Ready to play",
        kept: "Saved in Sounds",
        kept_text: "Not on the pad: try again from Sounds",
        waiting: "On the pad once Voicemod is back",
        silent: "Nothing heard",
        silent_text: "Nothing was heard while you held it",
        failed: "Not saved",
        failed_text: "Diagnostics says why",
    },
    games: Games {
        room: "GAME ROOM",
        names: ["MOLES", "SIMON", "MEMORY", "REFLEX", "SNAKE"],
        record: "record",
        no_record: "no record yet",
        watch: "WATCH",
        your_turn: "YOUR TURN",
        wrong: "WRONG",
        wait: "WAIT",
        go: "NOW!",
        too_soon: "TOO SOON",
        step: "step",
        average: "average",
        end: "END",
        new_record: "NEW RECORD!",
        closed: "GAME CLOSED",
        points: "POINTS",
        level: "LEVEL",
        moves: "MOVES",
    },
    decimal_separator: '.',
    modes: Modes {
        restart: "ONE-SHOT",
        start_over: "RESTART",
        overlap: "OVERLAP",
        stop: "PLAY/STOP",
        pause: "PLAY/PAUSE",
        hold: "HOLD",
    },
    actions: Actions {
        stop_sounds: "Stop sounds",
        mute_mic: "Mute mic",
        voice_changer: "Voice changer",
        random_voice: "Random voice",
        hear_myself: "Hear myself",
        mute_for_me: "Mute for me",
        background: "Background",
        go_to_page: "Go to page",
        overlay: "Overlay",
        reset_volumes: "Volumes back",
        save_replay: "Save replay",
        game_room: "Game room",
        shortcut: "Shortcut",
        open: "Open",
        type_text: "Type text",
        random_sound: "Random sound",
        roulette: "Roulette",
    },
};

pub const ITALIAN: Texts = Texts {
    ready: "Pronto",
    no_sound: "Senza suoni",
    community: "Community",
    soundboards: "SOUNDBOARD",
    favourites: "★ Preferiti",
    voices: "Voci",
    voice: "VOCE",
    open_voicemod: "APRILO SUL COMPUTER",
    voicemod_closed: "VOICEMOD È CHIUSO",
    connecting: "CONNESSIONE",
    update_app: "AGGIORNA L'APP",
    looped: "LOOP",
    stop: "STOP",
    voice_off: "VOCE SPENTA",
    row: "RIGA",
    empty: "VUOTO",
    locked: "NON IN LICENZA",
    pro_only: "SOLO PRO",
    stops_others: "FERMA GLI ALTRI",
    stops_all: "FERMA TUTTI",
    action: "AZIONE",
    go_to: "Vai a",
    macro_info: "MACRO",
    volume: "VOLUME",
    soundboard_others: "SOUNDBOARD ALTRI",
    soundboard_you: "SOUNDBOARD TU",
    soundboard_all: "SOUNDBOARD TUTTI",
    microphone: "MICROFONO",
    nothing_playing: "NESSUN SUONO",
    not_available: "NON DISPONIBILE",
    volumes_reset: "VOLUMI RIPRISTINATI",
    knob: "Manopola",
    keys: ["◀ PAG", "PAG ▶", "STOP", "MUTO", "VOCE", "SENTI"],
    press_something: "Premi un tasto o gira la manopola",
    wheel: Wheel {
        heading: "RUOTA",
        cancel: "Annulla",
        page: "PAGINA",
        menu: "Soundboard",
        missing: "Non c'è più",
        let_go: "Lascia per scegliere · al centro non succede niente",
        press: "Premi per scegliere · al centro si chiude",
        let_go_closes: "LASCIA PER CHIUDERE",
        press_closes: "PREMI PER CHIUDERE",
    },
    replay: Replay {
        saved: "Replay salvato",
        off: "Replay spento",
        silent: "Niente da salvare",
        failed: "Non salvato",
        to_cut: "In Suoni, pronto da tagliare",
        sent: "Inviato a Voicemod",
        off_title: "Il replay istantaneo è spento",
        off_text: "Accendilo in Suoni",
        silent_text: "Gli ultimi secondi erano silenzio",
        failed_text: "Diagnostica dice perché",
    },
    pad_recording: PadRecording {
        recording: "REG",
        let_go: "Lascia per salvare",
        pad: "Pad",
        saving: "Salvataggio…",
        saved_on: "Sul pad",
        ready: "Pronto da suonare",
        kept: "Salvato in Suoni",
        kept_text: "Non è sul pad: riprova da Suoni",
        waiting: "Sul pad appena torna Voicemod",
        silent: "Niente da salvare",
        silent_text: "Non si è sentito niente",
        failed: "Non salvato",
        failed_text: "Diagnostica dice perché",
    },
    games: Games {
        room: "SALA GIOCHI",
        names: ["TALPE", "SIMON", "MEMORY", "RIFLESSI", "SNAKE"],
        record: "record",
        no_record: "nessun record",
        watch: "GUARDA",
        your_turn: "TOCCA A TE",
        wrong: "SBAGLIATO",
        wait: "ASPETTA",
        go: "ORA!",
        too_soon: "TROPPO PRESTO",
        step: "passo",
        average: "media",
        end: "FINE",
        new_record: "NUOVO RECORD!",
        closed: "PARTITA CHIUSA",
        points: "PUNTI",
        level: "LIVELLO",
        moves: "MOSSE",
    },
    decimal_separator: ',',
    modes: Modes {
        restart: "SINGOLO",
        start_over: "DA CAPO",
        overlap: "SOVRAPPOSTO",
        stop: "PLAY/STOP",
        pause: "PLAY/PAUSA",
        hold: "TIENI PREMUTO",
    },
    actions: Actions {
        stop_sounds: "Ferma tutto",
        mute_mic: "Muto mic",
        voice_changer: "Cambio voce",
        random_voice: "Voce casuale",
        hear_myself: "Senti",
        mute_for_me: "Non sentire",
        background: "Sottofondo",
        go_to_page: "Vai a pagina",
        overlay: "Overlay",
        reset_volumes: "Rimetti volumi",
        save_replay: "Salva replay",
        game_room: "Sala giochi",
        shortcut: "Scorciatoia",
        open: "Apri",
        type_text: "Scrivi testo",
        random_sound: "Suono a caso",
        roulette: "Roulette",
    },
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_seconds_with_the_languages_separator() {
        let time = Duration::from_millis(1500);
        assert_eq!(
            (ENGLISH.seconds(time), ITALIAN.seconds(time)),
            ("1.5s".into(), "1,5s".into())
        );
    }
}
