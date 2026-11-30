//! The game room: five games on the board's pads, knob and display, with nothing sent to Voicemod (docs/project.md).
//! Each game moves on the time it is given, as the rest of the controller, and asks for its next wake-up.

use super::{COLUMNS, Controller, Output, PADS, STOP};
use crate::display::screens::{GameScreen, SNAKE_COLUMNS, SNAKE_ROWS, Screen};
use crate::display::texts::Texts;
use crate::protocol::{BUTTON_COUNT, Effect, Led};
use crate::stats::Event as Stat;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

/// Left alone this long, the room gives the board back
pub const IDLE: Duration = Duration::from_secs(120);
/// How long a game's end shows before a press goes back to the games
const END_HOLD: Duration = Duration::from_millis(700);
/// How long a record's rainbow runs over the pads
const RAINBOW_FOR: Duration = Duration::from_secs(3);
const RAINBOW_STEP: Duration = Duration::from_millis(150);
/// A lost game's last picture, before its end
const LOST_FOR: Duration = Duration::from_millis(900);

const RED: [u8; 3] = [255, 42, 42];
const GREEN: [u8; 3] = [34, 224, 90];
const AMBER: [u8; 3] = [255, 176, 32];
const LIME: [u8; 3] = [160, 230, 40];
const WHITE: [u8; 3] = [255, 255, 255];
const CARD_BACK: [u8; 3] = [46, 46, 56];
const RAINBOW: [[u8; 3]; 6] = [
    [255, 60, 50],
    [255, 140, 40],
    [255, 215, 30],
    [40, 200, 90],
    [40, 170, 255],
    [150, 70, 255],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Game {
    Moles,
    Simon,
    Memory,
    Reflex,
    Snake,
}

impl Game {
    pub const ALL: [Game; 5] = [Game::Moles, Game::Simon, Game::Memory, Game::Reflex, Game::Snake];

    pub fn id(self) -> &'static str {
        match self {
            Game::Moles => "moles",
            Game::Simon => "simon",
            Game::Memory => "memory",
            Game::Reflex => "reflex",
            Game::Snake => "snake",
        }
    }

    pub fn from_id(id: &str) -> Option<Game> {
        Game::ALL.into_iter().find(|game| game.id() == id)
    }

    /// Whether `value` can be a record at all: no points and no levels are none, and Memory takes a move a pair
    pub fn counts(self, value: u32) -> bool {
        match self {
            Game::Memory => value >= (CARDS / 2) as u32,
            _ => value > 0,
        }
    }

    /// Whether `value` does better than `best`: fewer moves and fewer milliseconds win
    pub fn beats(self, value: u32, best: u32) -> bool {
        match self {
            Game::Memory | Game::Reflex => value < best,
            _ => value > best,
        }
    }

    fn index(self) -> usize {
        Game::ALL.iter().position(|game| *game == self).unwrap_or(0)
    }

    fn name(self, texts: &Texts) -> &'static str {
        texts.games.names[self.index()]
    }

    /// A result as the display writes it, such as "34 POINTS"
    fn value(self, texts: &Texts, value: u32) -> String {
        let games = &texts.games;
        match self {
            Game::Moles | Game::Snake => format!("{value} {}", games.points),
            Game::Simon => format!("{} {value}", games.level),
            Game::Memory => format!("{value} {}", games.moves),
            Game::Reflex => format!("{value} MS"),
        }
    }
}

/// A short sound for the computer's own output, never for Voicemod
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beep {
    /// The knob moved to another game
    Move,
    Start,
    Hit,
    Bomb,
    /// One of Simon's four colours
    Tone(u8),
    Wrong,
    Flip,
    Match,
    /// Riflessi: now
    Go,
    Eat,
    Over,
    Record,
}

/// The window's view of the room
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomView {
    /// The game the knob is on, or the one played
    pub selected: &'static str,
    pub playing: bool,
    pub ended: bool,
    pub pads: Vec<Led>,
    pub keys: Vec<Led>,
}

/// Enough for games: xorshift, seeded afresh at each start
pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn fresh() -> Self {
        Self::new(RandomState::new().hash_one(0u8))
    }

    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % count.max(1) as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn millis(&mut self, from: u64, spread: u64) -> Duration {
        Duration::from_millis(from + self.below(spread as usize) as u64)
    }
}

/// What a game did at a press or with time
#[derive(Debug, Default, PartialEq)]
pub(super) struct Step {
    beeps: Vec<Beep>,
    /// The game is over, with this result
    over: Option<u32>,
}

impl Step {
    fn beep(beep: Beep) -> Self {
        Self {
            beeps: vec![beep],
            over: None,
        }
    }

    fn over(value: u32) -> Self {
        Self {
            beeps: Vec::new(),
            over: Some(value),
        }
    }
}

pub(super) struct Room {
    stage: Stage,
    selected: Game,
    rng: Rng,
    last_input: Instant,
    since: Instant,
}

enum Stage {
    Menu,
    Playing(Play),
    Ended(Ended),
}

struct Ended {
    game: Game,
    /// None for a game closed before its end
    value: Option<u32>,
    record: bool,
    at: Instant,
}

impl Controller {
    /// The best result of each game so far, by id
    pub fn set_game_records(&mut self, records: HashMap<String, u32>) {
        self.game_records = Game::ALL
            .into_iter()
            .filter_map(|game| Some((game, *records.get(game.id())?)))
            .collect();
    }

    /// Takes the board for the games, on `start` if given
    pub fn open_game_room(&mut self, start: Option<Game>, now: Instant) {
        if self.room.is_none() {
            // Nothing of the soundboard goes on behind the games: a spinning roulette, a macro and its sounds
            self.roulette = None;
            self.stop_macro(now);
            self.menu = None;
            self.peek = None;
            self.row = None;
            self.close_wheel();
            self.knob.reset();
            self.room = Some(Room {
                stage: Stage::Menu,
                selected: Game::Moles,
                rng: Rng::fresh(),
                last_input: now,
                since: now,
            });
            if self.board_connected {
                self.outputs.push(Output::Board("WAKE".to_string()));
            }
        }
        if let Some(game) = start {
            self.start_game(game, now);
        }
    }

    /// Gives the board back to the soundboard
    pub fn close_game_room(&mut self) {
        self.room = None;
    }

    pub(super) fn in_game_room(&self) -> bool {
        self.room.is_some()
    }

    fn start_game(&mut self, game: Game, now: Instant) {
        let Some(room) = &mut self.room else { return };
        room.selected = game;
        room.last_input = now;
        room.stage = Stage::Playing(Play::new(game, now, &mut room.rng));
        self.beep(Beep::Start);
    }

    fn beep(&mut self, beep: Beep) {
        self.outputs.push(Output::Beep(beep));
    }

    fn apply(&mut self, step: Step, now: Instant) {
        for beep in step.beeps {
            self.beep(beep);
        }
        if let Some(value) = step.over {
            self.end_game(Some(value), now);
        }
    }

    fn end_game(&mut self, value: Option<u32>, now: Instant) {
        let Some(room) = &mut self.room else { return };
        let game = room.selected;
        let record = value.is_some_and(|value| {
            game.counts(value) && self.game_records.get(&game).is_none_or(|best| game.beats(value, *best))
        });
        room.stage = Stage::Ended(Ended {
            game,
            value,
            record,
            at: now,
        });
        if let Some(value) = value {
            if record {
                self.game_records.insert(game, value);
            }
            self.outputs.push(Output::Stat(Stat::Game { game: game.id(), value }));
            self.beep(if record { Beep::Record } else { Beep::Over });
        }
    }

    pub(super) fn room_pad(&mut self, pad: u8, now: Instant) {
        let Some(room) = &mut self.room else { return };
        room.last_input = now;
        match &mut room.stage {
            Stage::Menu => {
                let game = room.selected;
                self.start_game(game, now);
            }
            Stage::Playing(play) => {
                let step = play.press(usize::from(pad), now, &mut room.rng);
                self.apply(step, now);
            }
            Stage::Ended(_) => self.leave_end(now),
        }
    }

    /// From a game's end back to the games, once it has shown a moment
    fn leave_end(&mut self, now: Instant) {
        let Some(room) = &mut self.room else { return };
        if matches!(&room.stage, Stage::Ended(ended) if now >= ended.at + END_HOLD) {
            room.stage = Stage::Menu;
            room.since = now;
        }
    }

    /// STOP ends a game, then leaves the room; the other keys do nothing meanwhile
    pub(super) fn room_key(&mut self, key: u8, now: Instant) {
        let Some(room) = &mut self.room else { return };
        room.last_input = now;
        if key != STOP {
            return;
        }
        match &room.stage {
            // A game already decided, in its last picture, keeps its result
            Stage::Playing(play) => {
                let settled = play.settled();
                self.end_game(settled, now);
            }
            Stage::Ended(_) => {
                room.stage = Stage::Menu;
                room.since = now;
            }
            Stage::Menu => self.close_game_room(),
        }
    }

    pub(super) fn room_turn(&mut self, step: i8, now: Instant) {
        let Some(room) = &mut self.room else { return };
        room.last_input = now;
        match &mut room.stage {
            Stage::Menu => {
                let count = Game::ALL.len() as isize;
                let next = (room.selected.index() as isize + isize::from(step.signum())).rem_euclid(count);
                room.selected = Game::ALL[next as usize];
                room.since = now;
                self.beep(Beep::Move);
            }
            Stage::Playing(Play::Snake(snake)) => snake.turn(step),
            _ => {}
        }
    }

    /// The knob's press starts the game it is on, or leaves a game's end; in a game it does nothing
    pub(super) fn room_knob(&mut self, pressed: bool, now: Instant) {
        let Some(room) = &mut self.room else { return };
        room.last_input = now;
        if !pressed {
            return;
        }
        match room.stage {
            Stage::Menu => {
                let game = room.selected;
                self.start_game(game, now);
            }
            Stage::Ended(_) => self.leave_end(now),
            Stage::Playing(_) => {}
        }
    }

    /// What time does: games move on, and the room closes when left alone
    pub(super) fn advance_room(&mut self, now: Instant) {
        let Some(room) = &mut self.room else { return };
        if now >= room.last_input + IDLE {
            self.close_game_room();
            return;
        }
        if let Stage::Playing(play) = &mut room.stage {
            let step = play.advance(now, &mut room.rng);
            self.apply(step, now);
        }
    }

    pub(super) fn room_wake(&self, now: Instant) -> Option<Instant> {
        let room = self.room.as_ref()?;
        let idle = room.last_input + IDLE;
        let stage = match &room.stage {
            Stage::Menu => preview_wake(room.selected, room.since, now),
            Stage::Playing(play) => play.wake(now),
            Stage::Ended(ended) if ended.record && now < ended.at + RAINBOW_FOR => {
                Some(next_tick(ended.at, RAINBOW_STEP, now))
            }
            Stage::Ended(_) => None,
        };
        Some(stage.map_or(idle, |stage| stage.min(idle)))
    }

    pub(super) fn room_led(&self, index: usize, now: Instant) -> Option<Led> {
        let room = self.room.as_ref()?;
        if index >= PADS {
            let stop = index - PADS == usize::from(STOP);
            return Some(if stop { Led::solid(RED) } else { Led::OFF });
        }
        Some(match &room.stage {
            Stage::Menu => preview(room.selected, room.since, now)[index],
            Stage::Playing(play) => play.leds(now)[index],
            Stage::Ended(ended) if ended.record => {
                let shift = now
                    .min(ended.at + RAINBOW_FOR)
                    .saturating_duration_since(ended.at)
                    .as_millis()
                    / RAINBOW_STEP.as_millis();
                let band = (index % COLUMNS + index / COLUMNS + shift as usize) % RAINBOW.len();
                Led::solid(RAINBOW[band])
            }
            Stage::Ended(_) => Led::OFF,
        })
    }

    pub(super) fn room_screen(&self, now: Instant) -> Option<Screen> {
        let room = self.room.as_ref()?;
        let texts = self.texts;
        let games = &texts.games;
        let record = |game: Game| match self.game_records.get(&game) {
            Some(best) => format!("{} {}", games.record, game.value(texts, *best).to_lowercase()),
            None => games.no_record.to_string(),
        };
        let screen = match &room.stage {
            Stage::Menu => GameScreen::Menu {
                heading: games.room.to_string(),
                counter: format!("{}/{}", room.selected.index() + 1, Game::ALL.len()),
                name: room.selected.name(texts).to_string(),
                record: record(room.selected),
            },
            Stage::Playing(play) => play.screen(texts, now),
            Stage::Ended(ended) => GameScreen::Play {
                heading: ended.game.name(texts).to_string(),
                right: games.end.to_string(),
                big: match ended.value {
                    Some(value) => ended.game.value(texts, value),
                    None => games.closed.to_string(),
                },
                small: match ended.value {
                    Some(_) if ended.record => games.new_record.to_string(),
                    Some(_) => record(ended.game),
                    None => String::new(),
                },
                bar: None,
            },
        };
        Some(Screen::Game(screen))
    }

    /// None while the room is closed
    pub fn room_view(&self, now: Instant) -> Option<RoomView> {
        let room = self.room.as_ref()?;
        let led = |index: usize| self.room_led(index, now).unwrap_or(Led::OFF);
        Some(RoomView {
            selected: room.selected.id(),
            playing: matches!(room.stage, Stage::Playing(_)),
            ended: matches!(room.stage, Stage::Ended(_)),
            pads: (0..PADS).map(led).collect(),
            keys: (0..usize::from(BUTTON_COUNT)).map(|key| led(PADS + key)).collect(),
        })
    }
}

/// The time of the next step of `every`, counted from `from`, after `now`
fn next_tick(from: Instant, every: Duration, now: Instant) -> Instant {
    let into = now.saturating_duration_since(from).as_millis() / every.as_millis().max(1);
    from + every * (into as u32 + 1)
}

fn ticks(from: Instant, every: Duration, now: Instant) -> usize {
    (now.saturating_duration_since(from).as_millis() / every.as_millis().max(1)) as usize
}

fn dim(colour: [u8; 3], percent: u16) -> [u8; 3] {
    colour.map(|level| (u16::from(level) * percent / 100) as u8)
}

const MOLES_EVERY: Duration = Duration::from_millis(650);
const SIMON_EVERY: Duration = Duration::from_millis(520);
const MEMORY_EVERY: Duration = Duration::from_millis(700);
const SNAKE_EVERY: Duration = Duration::from_millis(160);
/// The pads round the edge, clockwise from the top left
const RING: [usize; 20] = [0, 1, 2, 3, 4, 5, 11, 17, 23, 29, 35, 34, 33, 32, 31, 30, 24, 18, 12, 6];

/// What the pads show while the knob is on a game
fn preview(game: Game, since: Instant, now: Instant) -> [Led; PADS] {
    let mut leds = [Led::OFF; PADS];
    match game {
        Game::Moles => {
            let tick = ticks(since, MOLES_EVERY, now);
            for k in 0..4 {
                let colour = if k == 3 { RED } else { GREEN };
                leds[(tick * 7 + k * 11 + 3) % PADS] = Led::solid(colour);
            }
        }
        Game::Simon => {
            let lit = (ticks(since, SIMON_EVERY, now) % 4) as u8;
            for (pad, led) in leds.iter_mut().enumerate() {
                let quadrant = quadrant(pad);
                *led = Led::solid(dim(
                    SIMON[usize::from(quadrant)],
                    if quadrant == lit { 100 } else { 16 },
                ));
            }
        }
        Game::Memory => {
            let tick = ticks(since, MEMORY_EVERY, now);
            for card in 0..CARDS {
                let open = card == tick % CARDS || card == (tick + 9) % CARDS;
                leds[FIRST_CARD + card] = Led::solid(if open { MEMORY[card % MEMORY.len()] } else { CARD_BACK });
            }
        }
        Game::Reflex => {
            leds = [Led {
                color: GREEN,
                effect: Effect::Breathe,
            }; PADS]
        }
        Game::Snake => {
            let head = ticks(since, SNAKE_EVERY, now);
            for k in 0..5 {
                let place = RING[(head + RING.len() - k) % RING.len()];
                leds[place] = Led::solid(dim(AMBER, 100 - 18 * k as u16));
            }
        }
    }
    leds
}

fn preview_wake(game: Game, since: Instant, now: Instant) -> Option<Instant> {
    let every = match game {
        Game::Moles => MOLES_EVERY,
        Game::Simon => SIMON_EVERY,
        Game::Memory => MEMORY_EVERY,
        Game::Reflex => return None,
        Game::Snake => SNAKE_EVERY,
    };
    Some(next_tick(since, every, now))
}

enum Play {
    Moles(Moles),
    Simon(Simon),
    Memory(Memory),
    Reflex(Reflex),
    Snake(Snake),
}

impl Play {
    fn new(game: Game, now: Instant, rng: &mut Rng) -> Self {
        match game {
            Game::Moles => Play::Moles(Moles::new(now)),
            Game::Simon => Play::Simon(Simon::new(now, rng)),
            Game::Memory => Play::Memory(Memory::new(now, rng)),
            Game::Reflex => Play::Reflex(Reflex::new(now, rng)),
            Game::Snake => Play::Snake(Snake::new(now, rng)),
        }
    }

    fn press(&mut self, pad: usize, now: Instant, rng: &mut Rng) -> Step {
        match self {
            Play::Moles(game) => game.press(pad, now),
            Play::Simon(game) => game.press(pad, now, rng),
            Play::Memory(game) => game.press(pad, now),
            Play::Reflex(game) => game.press(now),
            Play::Snake(_) => Step::default(),
        }
    }

    fn advance(&mut self, now: Instant, rng: &mut Rng) -> Step {
        match self {
            Play::Moles(game) => game.advance(now, rng),
            Play::Simon(game) => game.advance(now),
            Play::Memory(game) => game.advance(now),
            Play::Reflex(game) => game.advance(now, rng),
            Play::Snake(game) => game.advance(now, rng),
        }
    }

    fn leds(&self, now: Instant) -> [Led; PADS] {
        match self {
            Play::Moles(game) => game.leds(),
            Play::Simon(game) => game.leds(now),
            Play::Memory(game) => game.leds(),
            Play::Reflex(game) => game.leds(),
            Play::Snake(game) => game.leds(),
        }
    }

    fn screen(&self, texts: &Texts, now: Instant) -> GameScreen {
        match self {
            Play::Moles(game) => game.screen(texts, now),
            Play::Simon(game) => game.screen(texts),
            Play::Memory(game) => game.screen(texts, now),
            Play::Reflex(game) => game.screen(texts),
            Play::Snake(game) => game.screen(texts),
        }
    }

    /// The result of a game lost or done, while its last picture shows
    fn settled(&self) -> Option<u32> {
        match self {
            Play::Moles(_) => None,
            Play::Simon(game) => matches!(game.phase, SimonPhase::Wrong { .. }).then(|| game.sequence.len() as u32 - 1),
            Play::Memory(game) => game.done.map(|_| game.moves),
            Play::Reflex(game) => (game.times.len() == REFLEX_ROUNDS).then(|| game.average().unwrap_or(0)),
            Play::Snake(game) => game.dead.map(|_| game.score),
        }
    }

    fn wake(&self, now: Instant) -> Option<Instant> {
        match self {
            Play::Moles(game) => game.wake(now),
            Play::Simon(game) => game.wake(now),
            Play::Memory(game) => game.wake(now),
            Play::Reflex(game) => game.wake(),
            Play::Snake(game) => game.wake(),
        }
    }
}

// ---- Talpe: green moles to hit, red bombs to leave, for 30 seconds ----

const MOLES_FOR: Duration = Duration::from_secs(30);
const FLASH: Duration = Duration::from_millis(180);
/// How often the time bar and the seconds left move on
const CLOCK: Duration = Duration::from_millis(250);

struct Moles {
    start: Instant,
    score: u32,
    moles: Vec<Mole>,
    next: Instant,
    /// Pads just hit, white, or red for a bomb
    flashes: Vec<(usize, bool, Instant)>,
}

struct Mole {
    pad: usize,
    bomb: bool,
    until: Instant,
}

impl Moles {
    fn new(now: Instant) -> Self {
        Self {
            start: now,
            score: 0,
            moles: Vec::new(),
            next: now + Duration::from_millis(600),
            flashes: Vec::new(),
        }
    }

    fn end(&self) -> Instant {
        self.start + MOLES_FOR
    }

    fn advance(&mut self, now: Instant, rng: &mut Rng) -> Step {
        if now >= self.end() {
            return Step::over(self.score);
        }
        // From 0 to 1 over the game: the moles come faster and stay less
        let into = now.saturating_duration_since(self.start).as_millis() as u64;
        let total = MOLES_FOR.as_millis() as u64;
        self.moles.retain(|mole| mole.until > now);
        self.flashes.retain(|(_, _, until)| *until > now);
        if now >= self.next {
            let count = if into * 2 > total && rng.chance(35) { 2 } else { 1 };
            for _ in 0..count {
                let free: Vec<usize> = (0..PADS)
                    .filter(|pad| !self.moles.iter().any(|mole| mole.pad == *pad))
                    .collect();
                let pad = free[rng.below(free.len())];
                let stays = Duration::from_millis(1300 - 650 * into / total);
                self.moles.push(Mole {
                    pad,
                    bomb: rng.chance(18),
                    until: now + stays,
                });
            }
            let gap = 680 - 330 * into / total;
            self.next = now + rng.millis(gap * 7 / 10, gap * 6 / 10);
        }
        Step::default()
    }

    fn press(&mut self, pad: usize, now: Instant) -> Step {
        let Some(at) = self.moles.iter().position(|mole| mole.pad == pad && mole.until > now) else {
            return Step::default();
        };
        let mole = self.moles.remove(at);
        self.flashes.push((pad, mole.bomb, now + FLASH));
        if mole.bomb {
            self.score = self.score.saturating_sub(3);
            Step::beep(Beep::Bomb)
        } else {
            self.score += 1;
            Step::beep(Beep::Hit)
        }
    }

    fn leds(&self) -> [Led; PADS] {
        let mut leds = [Led::OFF; PADS];
        for mole in &self.moles {
            leds[mole.pad] = Led::solid(if mole.bomb { RED } else { GREEN });
        }
        for (pad, bomb, _) in &self.flashes {
            leds[*pad] = Led::solid(if *bomb { [255, 0, 0] } else { WHITE });
        }
        leds
    }

    fn screen(&self, texts: &Texts, now: Instant) -> GameScreen {
        let left = self.end().saturating_duration_since(now);
        GameScreen::Play {
            heading: Game::Moles.name(texts).to_string(),
            right: format!("{}s", left.as_millis().div_ceil(1000)),
            big: self.score.to_string(),
            small: String::new(),
            bar: Some((left.as_millis() * 100 / MOLES_FOR.as_millis()) as u8),
        }
    }

    fn wake(&self, now: Instant) -> Option<Instant> {
        let untils = self.moles.iter().map(|mole| mole.until);
        let flashes = self.flashes.iter().map(|(_, _, until)| *until);
        untils
            .chain(flashes)
            .chain([self.next, self.end(), next_tick(self.start, CLOCK, now)])
            .min()
    }
}

// ---- Simon: four colours, a sequence one step longer each time ----

const SIMON: [[u8; 3]; 4] = [[255, 60, 50], [34, 224, 90], [64, 120, 255], [255, 210, 31]];
const SIMON_GAP: Duration = Duration::from_millis(170);
const SIMON_PRESS: Duration = Duration::from_millis(260);
const SIMON_NEXT: Duration = Duration::from_millis(650);

/// The board's four corners of 3 by 3 pads: 0 top left, 1 top right, 2 bottom left, 3 bottom right
fn quadrant(pad: usize) -> u8 {
    let top = pad / COLUMNS < 3;
    let left = pad % COLUMNS < 3;
    u8::from(!top) * 2 + u8::from(!left)
}

struct Simon {
    sequence: Vec<u8>,
    phase: SimonPhase,
    /// The colour just pressed, lit until then
    pressed: Option<(u8, Instant)>,
    /// The steps already beeped while it shows
    beeped: usize,
}

enum SimonPhase {
    Show { from: Instant },
    Input { at: usize },
    Wrong { since: Instant },
}

impl Simon {
    fn new(now: Instant, rng: &mut Rng) -> Self {
        Self {
            sequence: vec![rng.below(4) as u8],
            phase: SimonPhase::Show {
                from: now + Duration::from_millis(700),
            },
            pressed: None,
            beeped: 0,
        }
    }

    /// Faster as the sequence grows
    fn on_for(&self) -> Duration {
        Duration::from_millis(560u64.saturating_sub(22 * self.sequence.len() as u64).max(260))
    }

    /// The step showing at `now`, if one is lit
    fn showing(&self, now: Instant) -> Option<usize> {
        let SimonPhase::Show { from } = self.phase else {
            return None;
        };
        if now < from {
            return None;
        }
        let period = self.on_for() + SIMON_GAP;
        let into = now - from;
        let step = (into.as_millis() / period.as_millis()) as usize;
        let within = into.as_millis() % period.as_millis();
        (step < self.sequence.len() && within < self.on_for().as_millis()).then_some(step)
    }

    fn advance(&mut self, now: Instant) -> Step {
        match self.phase {
            SimonPhase::Show { from } if now >= from => {
                let period = self.on_for() + SIMON_GAP;
                let step = ((now - from).as_millis() / period.as_millis()) as usize;
                if step >= self.sequence.len() {
                    self.phase = SimonPhase::Input { at: 0 };
                } else if step >= self.beeped {
                    self.beeped = step + 1;
                    return Step::beep(Beep::Tone(self.sequence[step]));
                }
                Step::default()
            }
            SimonPhase::Wrong { since } if now >= since + LOST_FOR => Step::over(self.sequence.len() as u32 - 1),
            _ => Step::default(),
        }
    }

    fn press(&mut self, pad: usize, now: Instant, rng: &mut Rng) -> Step {
        let SimonPhase::Input { at } = self.phase else {
            return Step::default();
        };
        let colour = quadrant(pad);
        self.pressed = Some((colour, now + SIMON_PRESS));
        if colour != self.sequence[at] {
            self.phase = SimonPhase::Wrong { since: now };
            return Step::beep(Beep::Wrong);
        }
        if at + 1 == self.sequence.len() {
            self.sequence.push(rng.below(4) as u8);
            self.phase = SimonPhase::Show { from: now + SIMON_NEXT };
            self.beeped = 0;
        } else {
            self.phase = SimonPhase::Input { at: at + 1 };
        }
        Step::beep(Beep::Tone(colour))
    }

    fn leds(&self, now: Instant) -> [Led; PADS] {
        if matches!(self.phase, SimonPhase::Wrong { .. }) {
            return [Led {
                color: RED,
                effect: Effect::Blink,
            }; PADS];
        }
        let pressed = self.pressed.filter(|(_, until)| *until > now).map(|(colour, _)| colour);
        let lit = pressed.or_else(|| self.showing(now).map(|step| self.sequence[step]));
        std::array::from_fn(|pad| {
            let colour = quadrant(pad);
            Led::solid(dim(
                SIMON[usize::from(colour)],
                if Some(colour) == lit { 100 } else { 16 },
            ))
        })
    }

    fn screen(&self, texts: &Texts) -> GameScreen {
        let games = &texts.games;
        let (big, small) = match self.phase {
            SimonPhase::Show { .. } => (games.watch, String::new()),
            SimonPhase::Input { at } => (
                games.your_turn,
                format!("{} {}/{}", games.step, at + 1, self.sequence.len()),
            ),
            SimonPhase::Wrong { .. } => (games.wrong, String::new()),
        };
        GameScreen::Play {
            heading: Game::Simon.name(texts).to_string(),
            right: format!("{} {}", games.level, self.sequence.len()),
            big: big.to_string(),
            small,
            bar: None,
        }
    }

    fn wake(&self, now: Instant) -> Option<Instant> {
        let pressed = self.pressed.map(|(_, until)| until).filter(|until| *until > now);
        let phase = match self.phase {
            SimonPhase::Show { from } if now < from => Some(from),
            SimonPhase::Show { from } => {
                // The next light going on or off
                let period = self.on_for() + SIMON_GAP;
                let start = from + period * ((now - from).as_millis() / period.as_millis()) as u32;
                let off = start + self.on_for();
                Some(if now < off { off } else { start + period })
            }
            SimonPhase::Input { .. } => None,
            SimonPhase::Wrong { since } => Some(since + LOST_FOR),
        };
        pressed.into_iter().chain(phase).min()
    }
}

// ---- Memory: twelve pairs of colours on the four middle rows ----

const MEMORY: [[u8; 3]; 12] = [
    [255, 60, 50],
    [255, 140, 40],
    [255, 215, 30],
    [160, 230, 40],
    [40, 200, 90],
    [30, 220, 200],
    [40, 170, 255],
    [60, 80, 255],
    [150, 70, 255],
    [230, 70, 230],
    [255, 110, 160],
    [255, 255, 255],
];
const FIRST_CARD: usize = COLUMNS;
const CARDS: usize = 24;
const MEMORY_SHUT: Duration = Duration::from_millis(750);
const SECOND: Duration = Duration::from_secs(1);

struct Memory {
    start: Instant,
    /// Each card's colour
    cards: [u8; CARDS],
    found: [bool; CARDS],
    open: Vec<usize>,
    moves: u32,
    /// Two different cards turn back then
    shut: Option<Instant>,
    done: Option<Instant>,
}

impl Memory {
    fn new(now: Instant, rng: &mut Rng) -> Self {
        let mut cards: [u8; CARDS] = std::array::from_fn(|card| (card / 2) as u8);
        for card in (1..CARDS).rev() {
            cards.swap(card, rng.below(card + 1));
        }
        Self {
            start: now,
            cards,
            found: [false; CARDS],
            open: Vec::new(),
            moves: 0,
            shut: None,
            done: None,
        }
    }

    fn advance(&mut self, now: Instant) -> Step {
        if self.shut.is_some_and(|shut| now >= shut) {
            self.open.clear();
            self.shut = None;
        }
        match self.done {
            Some(done) if now >= done + LOST_FOR => Step::over(self.moves),
            _ => Step::default(),
        }
    }

    fn press(&mut self, pad: usize, now: Instant) -> Step {
        let Some(card) = pad.checked_sub(FIRST_CARD).filter(|card| *card < CARDS) else {
            return Step::default();
        };
        if self.shut.is_some() || self.done.is_some() || self.found[card] || self.open.contains(&card) {
            return Step::default();
        }
        self.open.push(card);
        if self.open.len() < 2 {
            return Step::beep(Beep::Flip);
        }
        self.moves += 1;
        let (first, second) = (self.open[0], self.open[1]);
        if self.cards[first] != self.cards[second] {
            self.shut = Some(now + MEMORY_SHUT);
            return Step::beep(Beep::Flip);
        }
        self.found[first] = true;
        self.found[second] = true;
        self.open.clear();
        if self.found.iter().all(|found| *found) {
            self.done = Some(now);
        }
        Step::beep(Beep::Match)
    }

    fn leds(&self) -> [Led; PADS] {
        let mut leds = [Led::OFF; PADS];
        for card in 0..CARDS {
            let colour = MEMORY[usize::from(self.cards[card])];
            leds[FIRST_CARD + card] = if self.done.is_some() {
                Led {
                    color: colour,
                    effect: Effect::Breathe,
                }
            } else if self.found[card] {
                Led::solid(dim(colour, 45))
            } else if self.open.contains(&card) {
                Led::solid(colour)
            } else {
                Led::solid(CARD_BACK)
            };
        }
        leds
    }

    fn screen(&self, texts: &Texts, now: Instant) -> GameScreen {
        let seconds = self.done.unwrap_or(now).saturating_duration_since(self.start).as_secs();
        let pairs = self.found.iter().filter(|found| **found).count() / 2;
        GameScreen::Play {
            heading: Game::Memory.name(texts).to_string(),
            right: format!("{pairs}/{}", CARDS / 2),
            big: format!("{} {}", self.moves, texts.games.moves),
            small: format!("{}:{:02}", seconds / 60, seconds % 60),
            bar: None,
        }
    }

    fn wake(&self, now: Instant) -> Option<Instant> {
        let clock = self.done.is_none().then(|| next_tick(self.start, SECOND, now));
        clock
            .into_iter()
            .chain(self.shut)
            .chain(self.done.map(|done| done + LOST_FOR))
            .min()
    }
}

// ---- Riflessi: five tries, the average of how soon a pad is pressed once all turn green ----

const REFLEX_ROUNDS: usize = 5;
const REFLEX_SHOWN: Duration = Duration::from_millis(1000);
const REFLEX_EARLY: Duration = Duration::from_millis(1100);

struct Reflex {
    times: Vec<u32>,
    phase: ReflexPhase,
}

enum ReflexPhase {
    Wait { go: Instant },
    Go { since: Instant },
    Early { until: Instant },
    Shown { until: Instant, millis: u32 },
}

impl Reflex {
    fn new(now: Instant, rng: &mut Rng) -> Self {
        Self {
            times: Vec::new(),
            phase: ReflexPhase::Wait {
                go: now + rng.millis(1500, 2500),
            },
        }
    }

    fn average(&self) -> Option<u32> {
        (!self.times.is_empty()).then(|| self.times.iter().sum::<u32>() / self.times.len() as u32)
    }

    fn advance(&mut self, now: Instant, rng: &mut Rng) -> Step {
        match self.phase {
            ReflexPhase::Wait { go } if now >= go => {
                self.phase = ReflexPhase::Go { since: go };
                Step::beep(Beep::Go)
            }
            ReflexPhase::Early { until } | ReflexPhase::Shown { until, .. } if now >= until => {
                if self.times.len() == REFLEX_ROUNDS {
                    return Step::over(self.average().unwrap_or(0));
                }
                self.phase = ReflexPhase::Wait {
                    go: now + rng.millis(1500, 2500),
                };
                Step::default()
            }
            _ => Step::default(),
        }
    }

    fn press(&mut self, now: Instant) -> Step {
        match self.phase {
            ReflexPhase::Wait { .. } => {
                self.phase = ReflexPhase::Early {
                    until: now + REFLEX_EARLY,
                };
                Step::beep(Beep::Wrong)
            }
            ReflexPhase::Go { since } => {
                let millis = now.saturating_duration_since(since).as_millis() as u32;
                self.times.push(millis);
                self.phase = ReflexPhase::Shown {
                    until: now + REFLEX_SHOWN,
                    millis,
                };
                Step::beep(Beep::Hit)
            }
            _ => Step::default(),
        }
    }

    fn leds(&self) -> [Led; PADS] {
        let colour = match self.phase {
            ReflexPhase::Wait { .. } => [60, 44, 10],
            ReflexPhase::Go { .. } => GREEN,
            ReflexPhase::Early { .. } => RED,
            ReflexPhase::Shown { .. } => [20, 70, 40],
        };
        [Led::solid(colour); PADS]
    }

    fn screen(&self, texts: &Texts) -> GameScreen {
        let games = &texts.games;
        let big = match self.phase {
            ReflexPhase::Wait { .. } => games.wait.to_string(),
            ReflexPhase::Go { .. } => games.go.to_string(),
            ReflexPhase::Early { .. } => games.too_soon.to_string(),
            ReflexPhase::Shown { millis, .. } => format!("{millis} MS"),
        };
        GameScreen::Play {
            heading: Game::Reflex.name(texts).to_string(),
            right: format!("{}/{REFLEX_ROUNDS}", (self.times.len() + 1).min(REFLEX_ROUNDS)),
            big,
            small: self
                .average()
                .map(|average| format!("{} {average} ms", games.average))
                .unwrap_or_default(),
            bar: None,
        }
    }

    fn wake(&self) -> Option<Instant> {
        match self.phase {
            ReflexPhase::Wait { go } => Some(go),
            ReflexPhase::Go { .. } => None,
            ReflexPhase::Early { until } | ReflexPhase::Shown { until, .. } => Some(until),
        }
    }
}

// ---- Snake: on the display, turned by the knob ----

const SNAKE_START: Duration = Duration::from_millis(500);

struct Snake {
    /// Head first
    body: VecDeque<(u8, u8)>,
    /// 0 right, 1 down, 2 left, 3 up
    heading: u8,
    /// Turns asked for, one taken at each step
    turns: VecDeque<i8>,
    food: (u8, u8),
    score: u32,
    next: Instant,
    dead: Option<Instant>,
}

impl Snake {
    fn new(now: Instant, rng: &mut Rng) -> Self {
        let body = VecDeque::from([(8, 5), (7, 5), (6, 5)]);
        let food = free_cell(&body, rng);
        Self {
            body,
            heading: 0,
            turns: VecDeque::new(),
            food,
            score: 0,
            next: now + SNAKE_START,
            dead: None,
        }
    }

    fn turn(&mut self, step: i8) {
        if self.dead.is_none() && self.turns.len() < 2 && step != 0 {
            self.turns.push_back(step.signum());
        }
    }

    fn step_time(&self) -> Duration {
        Duration::from_millis(170u64.saturating_sub(4 * u64::from(self.score)).max(80))
    }

    fn advance(&mut self, now: Instant, rng: &mut Rng) -> Step {
        if let Some(dead) = self.dead {
            return if now >= dead + LOST_FOR {
                Step::over(self.score)
            } else {
                Step::default()
            };
        }
        if now < self.next {
            return Step::default();
        }
        if let Some(turn) = self.turns.pop_front() {
            self.heading = (self.heading as i8 + turn).rem_euclid(4) as u8;
        }
        let (x, y) = self.body[0];
        let (dx, dy) = [(1, 0), (0, 1), (-1, 0), (0, -1)][usize::from(self.heading)];
        let (x, y) = (i16::from(x) + dx, i16::from(y) + dy);
        let outside = x < 0 || y < 0 || x >= i16::from(SNAKE_COLUMNS) || y >= i16::from(SNAKE_ROWS);
        let head = (x.max(0) as u8, y.max(0) as u8);
        // The tail moves on as the head does, unless it eats
        let eats = head == self.food;
        let tail = if eats { 0 } else { 1 };
        let bites = self.body.iter().take(self.body.len() - tail).any(|cell| *cell == head);
        if outside || bites {
            self.dead = Some(now);
            return Step::beep(Beep::Wrong);
        }
        self.body.push_front(head);
        self.next = now + self.step_time();
        if eats {
            self.score += 1;
            self.food = free_cell(&self.body, rng);
            return Step::beep(Beep::Eat);
        }
        self.body.pop_back();
        Step::default()
    }

    fn leds(&self) -> [Led; PADS] {
        if self.dead.is_some() {
            return [Led {
                color: RED,
                effect: Effect::Blink,
            }; PADS];
        }
        // The score fills the pads, amber, then lime, then green
        std::array::from_fn(|pad| match pad {
            _ if pad as u32 >= self.score => Led::OFF,
            0..12 => Led::solid(AMBER),
            12..24 => Led::solid(LIME),
            _ => Led::solid(GREEN),
        })
    }

    fn screen(&self, texts: &Texts) -> GameScreen {
        GameScreen::Snake {
            heading: Game::Snake.name(texts).to_string(),
            score: self.score.to_string(),
            cells: self.body.iter().copied().collect(),
            food: Some(self.food),
        }
    }

    fn wake(&self) -> Option<Instant> {
        Some(self.dead.map_or(self.next, |dead| dead + LOST_FOR))
    }
}

fn free_cell(body: &VecDeque<(u8, u8)>, rng: &mut Rng) -> (u8, u8) {
    let free: Vec<(u8, u8)> = (0..SNAKE_ROWS)
        .flat_map(|y| (0..SNAKE_COLUMNS).map(move |x| (x, y)))
        .filter(|cell| !body.contains(cell))
        .collect();
    free.get(rng.below(free.len())).copied().unwrap_or((0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_lost_or_done_keeps_its_result_until_its_end() {
        let now = Instant::now();
        assert_eq!(Play::Moles(Moles::new(now)).settled(), None);
        let playing = Reflex {
            times: vec![200; REFLEX_ROUNDS - 1],
            phase: ReflexPhase::Wait { go: now },
        };
        assert_eq!(Play::Reflex(playing).settled(), None);
        let done = Reflex {
            times: vec![200, 300, 250, 210, 240],
            phase: ReflexPhase::Shown {
                until: now,
                millis: 240,
            },
        };
        assert_eq!(Play::Reflex(done).settled(), Some(240));
    }

    fn rng() -> Rng {
        Rng::new(42)
    }

    #[test]
    fn records_go_the_right_way() {
        assert!(Game::Moles.beats(35, 34));
        assert!(Game::Memory.beats(20, 21));
        assert!(Game::Reflex.beats(199, 200));
        assert!(!Game::Snake.beats(3, 3));
        assert!(!Game::Moles.counts(0) && !Game::Reflex.counts(0) && Game::Reflex.counts(140));
        assert!(!Game::Memory.counts(11) && Game::Memory.counts(12));
    }

    #[test]
    fn moles_score_hits_and_lose_three_for_a_bomb() {
        let now = Instant::now();
        let mut rng = rng();
        let mut moles = Moles::new(now);
        moles.moles = vec![
            Mole {
                pad: 3,
                bomb: false,
                until: now + SECOND,
            },
            Mole {
                pad: 9,
                bomb: true,
                until: now + SECOND,
            },
        ];
        moles.score = 2;
        assert_eq!(moles.press(3, now).beeps, [Beep::Hit]);
        assert_eq!(moles.score, 3);
        assert_eq!(moles.press(9, now).beeps, [Beep::Bomb]);
        assert_eq!(moles.score, 0);
        assert_eq!(moles.press(20, now), Step::default(), "an empty pad does nothing");
        // Moles keep coming, never two on a pad, and the game ends at 30 seconds
        let mut at = now;
        while at < now + MOLES_FOR {
            moles.advance(at, &mut rng);
            let mut pads: Vec<usize> = moles.moles.iter().map(|mole| mole.pad).collect();
            pads.sort();
            pads.dedup();
            assert_eq!(pads.len(), moles.moles.len());
            at += Duration::from_millis(100);
        }
        assert_eq!(moles.advance(now + MOLES_FOR, &mut rng).over, Some(0));
    }

    #[test]
    fn simon_shows_the_sequence_then_takes_it_back() {
        let now = Instant::now();
        let mut rng = rng();
        let mut simon = Simon::new(now, &mut rng);
        let first = simon.sequence[0];
        let mut beeps = Vec::new();
        let mut at = now;
        while !matches!(simon.phase, SimonPhase::Input { .. }) {
            beeps.extend(simon.advance(at).beeps);
            at += Duration::from_millis(20);
        }
        assert_eq!(beeps, [Beep::Tone(first)], "each step beeps once as it lights");
        let pad = (0..PADS).find(|pad| quadrant(*pad) == first).unwrap();
        assert_eq!(simon.press(pad, at, &mut rng).beeps, [Beep::Tone(first)]);
        assert_eq!(simon.sequence.len(), 2, "one more step");
        assert!(matches!(simon.phase, SimonPhase::Show { .. }));
        // A wrong colour loses, with the levels done
        simon.phase = SimonPhase::Input { at: 0 };
        let wrong = (0..PADS).find(|pad| quadrant(*pad) != simon.sequence[0]).unwrap();
        assert_eq!(simon.press(wrong, at, &mut rng).beeps, [Beep::Wrong]);
        assert_eq!(simon.advance(at + LOST_FOR).over, Some(1));
    }

    #[test]
    fn the_quadrants_split_the_board_in_four() {
        assert_eq!([quadrant(0), quadrant(5), quadrant(30), quadrant(35)], [0, 1, 2, 3]);
        assert_eq!([quadrant(14), quadrant(15), quadrant(20), quadrant(21)], [0, 1, 2, 3]);
    }

    #[test]
    fn memory_counts_moves_until_every_pair_is_found() {
        let now = Instant::now();
        let mut memory = Memory::new(now, &mut rng());
        let mut counts = [0; 12];
        for colour in memory.cards {
            counts[usize::from(colour)] += 1;
        }
        assert_eq!(counts, [2; 12], "twelve pairs");
        // A wrong pair turns back after a moment, and pads off the cards do nothing
        let first = (0..CARDS).find(|card| memory.cards[*card] == 0).unwrap();
        let other = (0..CARDS).find(|card| memory.cards[*card] == 1).unwrap();
        assert_eq!(memory.press(0, now), Step::default());
        memory.press(FIRST_CARD + first, now);
        memory.press(FIRST_CARD + other, now);
        assert_eq!(memory.moves, 1);
        assert_eq!(
            memory.press(FIRST_CARD + first, now),
            Step::default(),
            "waiting to turn back"
        );
        memory.advance(now + MEMORY_SHUT);
        assert!(memory.open.is_empty());
        // Every pair, in order
        for colour in 0..12u8 {
            let cards: Vec<usize> = (0..CARDS).filter(|card| memory.cards[*card] == colour).collect();
            memory.press(FIRST_CARD + cards[0], now);
            assert_eq!(memory.press(FIRST_CARD + cards[1], now).beeps, [Beep::Match]);
        }
        assert_eq!(memory.advance(now + LOST_FOR).over, Some(13));
    }

    #[test]
    fn reflex_averages_five_tries_and_a_press_too_soon_counts_none() {
        let now = Instant::now();
        let mut rng = rng();
        let mut reflex = Reflex::new(now, &mut rng);
        assert_eq!(reflex.press(now).beeps, [Beep::Wrong], "too soon");
        let mut at = now;
        let mut taken = 0;
        while taken < REFLEX_ROUNDS {
            at += Duration::from_millis(10);
            if reflex.advance(at, &mut rng).beeps == [Beep::Go] {
                let ReflexPhase::Go { since } = reflex.phase else {
                    unreachable!()
                };
                reflex.press(since + Duration::from_millis(200 + 10 * taken as u64));
                taken += 1;
            }
        }
        assert_eq!(reflex.times, [200, 210, 220, 230, 240]);
        let over = reflex.advance(at + Duration::from_secs(5), &mut rng).over;
        assert_eq!(over, Some(220));
    }

    #[test]
    fn snake_turns_with_the_knob_eats_and_dies_on_a_wall() {
        let now = Instant::now();
        let mut rng = rng();
        let mut snake = Snake::new(now, &mut rng);
        snake.food = (9, 5);
        assert_eq!(snake.advance(now + SNAKE_START, &mut rng).beeps, [Beep::Eat]);
        assert_eq!((snake.score, snake.body.len(), snake.body[0]), (1, 4, (9, 5)));
        snake.food = (0, 0);
        snake.turn(1);
        let next = snake.next;
        snake.advance(next, &mut rng);
        assert_eq!(snake.body[0], (9, 6), "turned right: down");
        // Straight on into the bottom wall
        let mut at = snake.next;
        while snake.dead.is_none() {
            snake.advance(at, &mut rng);
            at = snake.next.max(at + Duration::from_millis(1));
        }
        assert_eq!(snake.body[0].1, SNAKE_ROWS - 1);
        let dead = snake.dead.unwrap();
        assert_eq!(snake.advance(dead + LOST_FOR, &mut rng).over, Some(1));
    }

    #[test]
    fn snake_s_head_may_take_the_place_its_tail_leaves() {
        let now = Instant::now();
        let mut rng = rng();
        let mut snake = Snake::new(now, &mut rng);
        // A square of four: going round, the head goes where the tail was
        snake.body = VecDeque::from([(5, 5), (5, 6), (6, 6), (6, 5)]);
        snake.heading = 0;
        snake.food = (0, 0);
        snake.advance(now + SNAKE_START, &mut rng);
        assert!(snake.dead.is_none());
        assert_eq!(snake.body[0], (6, 5));
    }
}
