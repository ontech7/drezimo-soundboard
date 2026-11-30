//! Drezimo Wrapped: what was played and pressed, month by month, and the trophies won over the years. Only totals are
//! kept, never a list of what happened, in `stats.json` in the app's config folder; nothing is sent anywhere. The local
//! time comes from outside, so the counting is the same whatever the clock says.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Fewer sounds in a month make no Wrapped
pub const MIN_SOUNDS: u32 = 20;
const PADS: usize = 36;
/// What a ranking shows
pub const TOP: usize = 5;
/// Sounds kept past the top five, for those whose names turn out unknown
const TOP_SPARE: usize = 20;
/// Ids and names as long as the other files allow
const MAX_ID: usize = 64;
const MAX_NAME: usize = 100;
/// Far more than anyone's library: the sets of sounds and voices ever played stop growing there
const MAX_DISTINCT: usize = 20_000;
/// The same sound this many times within a minute
const RAPID_COUNT: usize = 10;
/// Days back past which the clock was put right rather than set back
const CLOCK_PUT_RIGHT: i64 = 7;
/// Tasks that play a sound rather than work the computer
const COUNTED_AS_SOUNDS: [&str; 2] = ["randomSound", "roulette"];

/// Something that happened, as the controller and the Sounds page tell it
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A sound started, from a pad, the window, the knob, the wheel, a macro, a random pick or the roulette
    Sound {
        id: String,
        name: String,
    },
    /// One of the 36 pads pressed, whatever it holds
    Pad(u8),
    Voice {
        id: String,
        name: String,
    },
    Macro {
        id: String,
        name: String,
    },
    KnobStep,
    /// A shortcut, a program opened, a text typed, a random sound or the roulette
    Task(&'static str),
    Recorded,
    Replay,
    /// A game played to its end, with its result
    Game {
        game: &'static str,
        value: u32,
    },
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tally {
    pub name: String,
    pub count: u32,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Month {
    pub sounds: BTreeMap<String, Tally>,
    pub voices: BTreeMap<String, Tally>,
    pub macros: BTreeMap<String, Tally>,
    /// By the task's kind
    pub tasks: BTreeMap<String, u32>,
    /// Presses of each of the 36 pads
    pub pads: Vec<u32>,
    /// Sounds on each day, from the 1st
    pub days: Vec<u32>,
    /// Sounds in each hour
    pub hours: Vec<u32>,
    /// The days with anything at all
    pub used: BTreeSet<u8>,
    pub knob_steps: u32,
    pub recorded: u32,
    pub replays: u32,
    /// Games played to their end in the game room
    pub games: u32,
    /// Its sounds, or some of them, came from Voicemod's log: no pads, voices or macros for those
    pub imported: bool,
}

impl Month {
    pub fn sound_count(&self) -> u32 {
        self.sounds.values().map(|tally| tally.count).sum()
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Lifetime {
    /// The first day anything was counted, as `YYYY-MM-DD`
    pub first_day: String,
    pub last_day: String,
    pub days_used: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub sounds: u64,
    pub voices: u64,
    pub macros: u64,
    pub knob_steps: u64,
    pub tasks: u64,
    pub roulettes: u32,
    pub randoms: u32,
    pub recorded: u32,
    pub replays: u32,
    pub distinct_sounds: BTreeSet<String>,
    pub distinct_voices: BTreeSet<String>,
    pub games: u32,
    /// Games played to their end, by game
    pub games_by: BTreeMap<String, u32>,
}

/// A game's best result, and the day it was made
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameRecord {
    pub best: u32,
    pub day: String,
}

/// What a trophy of the day needs: kept in the file, so a restart in the middle of the day loses nothing
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Today {
    day: String,
    voices: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Stats {
    /// By `YYYY-MM`
    pub months: BTreeMap<String, Month>,
    pub lifetime: Lifetime,
    /// By trophy, the day it was won
    pub trophies: BTreeMap<String, String>,
    /// Voicemod's log was read once for the plays from before the app counted
    pub log_imported: bool,
    /// The game room's records, by game
    pub games: BTreeMap<String, GameRecord>,
    today: Today,
    /// The latest sounds, for the trophy of the same sound again and again
    #[serde(skip)]
    recent: VecDeque<(NaiveDateTime, String)>,
}

/// Every trophy, in the order the window shows them
pub const TROPHIES: [&str; 63] = [
    "firstSound",
    "sounds1k",
    "sounds10k",
    "sounds50k",
    "sounds100k",
    "day100",
    "day500",
    "month1k",
    "month5k",
    "streak7",
    "streak30",
    "streak100",
    "streak365",
    "days30",
    "days100",
    "days365",
    "days1000",
    "year1",
    "year2",
    "year5",
    "nightOwl",
    "earlyBird",
    "midnight",
    "newYear",
    "christmas",
    "halloween",
    "ferragosto",
    "friday17",
    "rapidFire",
    "collector100",
    "collector500",
    "collector1k",
    "allPads",
    "onePad500",
    "voices10Day",
    "voices50",
    "voiceLoads1k",
    "macros50",
    "macros1k",
    "recorded1",
    "recorded25",
    "recorded100",
    "replay1",
    "replay50",
    "knob10k",
    "knob1m",
    "tasks100",
    "roulette100",
    "random100",
    "wrapped6",
    "wrapped12",
    "wrapped24",
    "comeback",
    "firstGame",
    "allGames",
    "games100",
    "moles40",
    "simon12",
    "simon20",
    "memory18",
    "reflex220",
    "snake25",
    "snake60",
];

pub fn month_key(date: NaiveDate) -> String {
    format!("{:04}-{:02}", date.year(), date.month())
}

pub fn day_key(date: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

fn date_of(key: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(key, "%Y-%m-%d").ok()
}

/// The month before, as `YYYY-MM`
pub fn previous_month(date: NaiveDate) -> String {
    let first = date.with_day(1).unwrap_or(date);
    month_key(first - Duration::days(1))
}

fn clipped(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

fn add(tallies: &mut BTreeMap<String, Tally>, id: &str, name: &str) {
    let tally = tallies.entry(clipped(id, MAX_ID)).or_default();
    tally.count += 1;
    // The latest name: a sound renamed in Voicemod shows as it is now
    if !name.trim().is_empty() {
        tally.name = clipped(name, MAX_NAME);
    }
}

fn grow(values: &mut Vec<u32>, at: usize, len: usize) {
    if values.len() < len {
        values.resize(len, 0);
    }
    if let Some(value) = values.get_mut(at) {
        *value += 1;
    }
}

impl Stats {
    /// Counts from a file anyone could have edited (a backup), with what cannot be right left out
    pub fn sanitised(mut self) -> Self {
        self.months
            .retain(|key, _| key.len() == 7 && date_of(&format!("{key}-01")).is_some());
        for month in self.months.values_mut() {
            month.pads.truncate(PADS);
            month.days.truncate(31);
            month.hours.truncate(24);
            month.used.retain(|day| (1..=31).contains(day));
        }
        self.trophies
            .retain(|id, day| TROPHIES.contains(&id.as_str()) && date_of(day).is_some());
        // A record no game can make would never be beaten
        self.games.retain(|id, record| {
            crate::controller::Game::from_id(id).is_some_and(|game| game.counts(record.best))
                && date_of(&record.day).is_some()
        });
        self.lifetime
            .games_by
            .retain(|id, _| crate::controller::Game::from_id(id).is_some());
        self.log_imported = true;
        self
    }

    /// Counts what happened at `at`, local time; returns the trophies it won.
    pub fn record(&mut self, event: Event, at: NaiveDateTime) -> Vec<&'static str> {
        let date = at.date();
        let fresh_day = self.touch_day(date);
        let month = self.months.entry(month_key(date)).or_default();
        month.used.insert(date.day() as u8);
        let lifetime = &mut self.lifetime;
        match &event {
            Event::Sound { id, name } => {
                add(&mut month.sounds, id, name);
                grow(&mut month.days, date.day0() as usize, 31);
                grow(&mut month.hours, at.hour() as usize, 24);
                lifetime.sounds += 1;
                if lifetime.distinct_sounds.len() < MAX_DISTINCT {
                    lifetime.distinct_sounds.insert(clipped(id, MAX_ID));
                }
                self.recent.push_back((at, id.clone()));
                while self.recent.len() > RAPID_COUNT {
                    self.recent.pop_front();
                }
            }
            Event::Pad(pad) => grow(&mut month.pads, usize::from(*pad).min(PADS), PADS),
            Event::Voice { id, name } => {
                add(&mut month.voices, id, name);
                lifetime.voices += 1;
                if lifetime.distinct_voices.len() < MAX_DISTINCT {
                    lifetime.distinct_voices.insert(clipped(id, MAX_ID));
                }
                self.today.voices.insert(clipped(id, MAX_ID));
            }
            Event::Macro { id, name } => {
                add(&mut month.macros, id, name);
                lifetime.macros += 1;
            }
            Event::KnobStep => {
                month.knob_steps += 1;
                lifetime.knob_steps += 1;
            }
            Event::Task(kind) => {
                *month.tasks.entry((*kind).to_string()).or_default() += 1;
                match *kind {
                    "roulette" => lifetime.roulettes += 1,
                    "randomSound" => lifetime.randoms += 1,
                    _ => lifetime.tasks += 1,
                }
            }
            Event::Recorded => {
                month.recorded += 1;
                lifetime.recorded += 1;
            }
            Event::Replay => {
                month.replays += 1;
                lifetime.replays += 1;
            }
            Event::Game { game, value } => {
                month.games += 1;
                lifetime.games += 1;
                *lifetime.games_by.entry((*game).to_string()).or_default() += 1;
                let known = crate::controller::Game::from_id(game);
                let better = |best: u32| known.is_some_and(|game| game.beats(*value, best));
                let counts = known.is_some_and(|game| game.counts(*value));
                let record = counts && self.games.get(*game).is_none_or(|record| better(record.best));
                if record {
                    let record = GameRecord {
                        best: *value,
                        day: day_key(date),
                    };
                    self.games.insert((*game).to_string(), record);
                }
            }
        }
        self.earn(&event, at, fresh_day)
    }

    /// The day's bookkeeping; `Some(days away)` on the first event of a day after another day of use.
    fn touch_day(&mut self, date: NaiveDate) -> Option<i64> {
        let key = day_key(date);
        let lifetime = &mut self.lifetime;
        if lifetime.first_day.is_empty() {
            lifetime.first_day = key.clone();
        }
        if self.today.day != key {
            self.today = Today {
                day: key.clone(),
                voices: BTreeSet::new(),
            };
        }
        let last = date_of(&lifetime.last_day);
        // A clock set back a little counts the use but leaves the days alone; far back, it was a clock set too far
        // forward and put right: the days go on from today
        // A day before the first one counted is a clock gone wrong, not one put right
        let first = date_of(&lifetime.first_day);
        let corrected = last.is_some_and(|last| (last - date).num_days() > CLOCK_PUT_RIGHT)
            && first.is_none_or(|first| date >= first);
        if last.is_some_and(|last| last >= date) && !corrected {
            return None;
        }
        let away = last.filter(|_| !corrected).map(|last| (date - last).num_days());
        lifetime.streak = if away == Some(1) { lifetime.streak + 1 } else { 1 };
        lifetime.best_streak = lifetime.best_streak.max(lifetime.streak);
        lifetime.days_used += 1;
        lifetime.last_day = key;
        Some(away.unwrap_or(0))
    }

    fn earn(&mut self, event: &Event, at: NaiveDateTime, fresh_day: Option<i64>) -> Vec<&'static str> {
        let date = at.date();
        let month = self.months.get(&month_key(date)).cloned().unwrap_or_default();
        let lifetime = &self.lifetime;
        let sound = matches!(event, Event::Sound { .. });
        let day_sounds = month.days.get(date.day0() as usize).copied().unwrap_or(0);
        let years = date_of(&lifetime.first_day).map_or(0, |first| (date - first).num_days() / 365);
        let wrapped = self
            .months
            .iter()
            .filter(|(key, month)| **key < month_key(date) && month.sound_count() >= MIN_SOUNDS)
            .count();
        let rapid = sound && self.recent.len() >= RAPID_COUNT && {
            let (first_at, first_id) = &self.recent[self.recent.len() - RAPID_COUNT];
            at - *first_at <= Duration::seconds(60) && self.recent.iter().all(|(_, id)| id == first_id)
        };
        let task = |kind: &str| matches!(event, Event::Task(done) if *done == kind);
        let game = |name: &str, done: fn(u32) -> bool| matches!(event, Event::Game { game, value } if *game == name && done(*value));
        let won = |trophy: &str| -> bool {
            match trophy {
                "firstSound" => lifetime.sounds >= 1,
                "sounds1k" => lifetime.sounds >= 1_000,
                "sounds10k" => lifetime.sounds >= 10_000,
                "sounds50k" => lifetime.sounds >= 50_000,
                "sounds100k" => lifetime.sounds >= 100_000,
                "day100" => day_sounds >= 100,
                "day500" => day_sounds >= 500,
                "month1k" => month.sound_count() >= 1_000,
                "month5k" => month.sound_count() >= 5_000,
                "streak7" => lifetime.streak >= 7,
                "streak30" => lifetime.streak >= 30,
                "streak100" => lifetime.streak >= 100,
                "streak365" => lifetime.streak >= 365,
                "days30" => lifetime.days_used >= 30,
                "days100" => lifetime.days_used >= 100,
                "days365" => lifetime.days_used >= 365,
                "days1000" => lifetime.days_used >= 1_000,
                "year1" => years >= 1,
                "year2" => years >= 2,
                "year5" => years >= 5,
                "nightOwl" => sound && (3..5).contains(&at.hour()),
                "earlyBird" => sound && (5..7).contains(&at.hour()),
                "midnight" => sound && at.hour() == 0 && at.minute() == 0,
                "newYear" => sound && date.month() == 1 && date.day() == 1 && at.hour() == 0,
                "christmas" => sound && date.month() == 12 && date.day() == 25,
                "halloween" => sound && date.month() == 10 && date.day() == 31,
                "ferragosto" => sound && date.month() == 8 && date.day() == 15,
                "friday17" => sound && date.day() == 17 && date.weekday() == chrono::Weekday::Fri,
                "rapidFire" => rapid,
                "collector100" => lifetime.distinct_sounds.len() >= 100,
                "collector500" => lifetime.distinct_sounds.len() >= 500,
                "collector1k" => lifetime.distinct_sounds.len() >= 1_000,
                "allPads" => month.pads.len() >= PADS && month.pads.iter().all(|&presses| presses > 0),
                "onePad500" => month.pads.iter().any(|&presses| presses >= 500),
                "voices10Day" => self.today.voices.len() >= 10,
                "voices50" => lifetime.distinct_voices.len() >= 50,
                "voiceLoads1k" => lifetime.voices >= 1_000,
                "macros50" => month.macros.values().map(|tally| tally.count).sum::<u32>() >= 50,
                "macros1k" => lifetime.macros >= 1_000,
                "recorded1" => lifetime.recorded >= 1,
                "recorded25" => lifetime.recorded >= 25,
                "recorded100" => lifetime.recorded >= 100,
                "replay1" => lifetime.replays >= 1,
                "replay50" => lifetime.replays >= 50,
                "knob10k" => month.knob_steps >= 10_000,
                "knob1m" => lifetime.knob_steps >= 1_000_000,
                "tasks100" => lifetime.tasks >= 100,
                "roulette100" => task("roulette") && lifetime.roulettes >= 100,
                "random100" => task("randomSound") && lifetime.randoms >= 100,
                "wrapped6" => wrapped >= 6,
                "wrapped12" => wrapped >= 12,
                "wrapped24" => wrapped >= 24,
                "comeback" => fresh_day.is_some_and(|away| away > 30),
                "firstGame" => lifetime.games >= 1,
                "allGames" => lifetime.games_by.len() >= crate::controller::Game::ALL.len(),
                "games100" => lifetime.games >= 100,
                "moles40" => game("moles", |points| points >= 40),
                "simon12" => game("simon", |level| level >= 12),
                "simon20" => game("simon", |level| level >= 20),
                "memory18" => game("memory", |moves| moves <= 18),
                "reflex220" => game("reflex", |millis| millis < 220),
                "snake25" => game("snake", |points| points >= 25),
                "snake60" => game("snake", |points| points >= 60),
                _ => false,
            }
        };
        let earned: Vec<&'static str> = TROPHIES
            .iter()
            .copied()
            .filter(|trophy| !self.trophies.contains_key(*trophy) && won(trophy))
            .collect();
        for trophy in &earned {
            self.trophies.insert((*trophy).to_string(), day_key(date));
        }
        earned
    }

    /// The months that make a Wrapped, before the one of `today`, the latest first
    pub fn months_done(&self, today: NaiveDate) -> Vec<String> {
        let current = month_key(today);
        self.months
            .iter()
            .rev()
            .filter(|(key, month)| **key < current && month.sound_count() >= MIN_SOUNDS)
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// The month just ended, if it makes a Wrapped
    pub fn due(&self, today: NaiveDate) -> Option<String> {
        let previous = previous_month(today);
        self.months_done(today).into_iter().find(|month| *month == previous)
    }

    /// What the window shows of a month
    pub fn wrapped(&self, key: &str) -> Option<Wrapped> {
        let month = self.months.get(key)?;
        let first = NaiveDate::parse_from_str(&format!("{key}-01"), "%Y-%m-%d").ok()?;
        let length = (first + Duration::days(32))
            .with_day(1)
            .map_or(31, |next| (next - first).num_days()) as usize;
        let mut days = month.days.clone();
        days.resize(length, 0);
        let mut hours = month.hours.clone();
        hours.resize(24, 0);
        let mut pads = month.pads.clone();
        pads.resize(PADS, 0);
        let previous = self
            .months
            .get(&previous_month(first))
            .map(Month::sound_count)
            .filter(|&count| count >= MIN_SOUNDS);
        let new_trophies = TROPHIES
            .iter()
            .filter(|trophy| self.trophies.get(**trophy).is_some_and(|day| day.starts_with(key)))
            .map(|trophy| (*trophy).to_string())
            .collect();
        let won_by_then = self
            .trophies
            .values()
            .filter(|day| day.get(..7).is_some_and(|month| month <= key))
            .count();
        Some(Wrapped {
            month: key.to_string(),
            sounds: month.sound_count(),
            previous,
            active_days: month.used.len() as u32,
            best_streak: longest_run(&month.used),
            top_sounds: ranked(&month.sounds, TOP_SPARE),
            top_voices: ranked(&month.voices, TOP),
            top_macros: ranked(&month.macros, TOP),
            voices: month.voices.values().map(|tally| tally.count).sum(),
            macros: month.macros.values().map(|tally| tally.count).sum(),
            // On the computer only: the random sounds and the roulette's spins are sounds
            tasks: month
                .tasks
                .iter()
                .filter(|(kind, _)| !COUNTED_AS_SOUNDS.contains(&kind.as_str()))
                .map(|(_, count)| count)
                .sum(),
            knob_steps: month.knob_steps,
            recorded: month.recorded,
            replays: month.replays,
            games: month.games,
            pads,
            days,
            hours,
            imported: month.imported,
            new_trophies,
            trophies: won_by_then as u32,
        })
    }

    /// Sounds played before the app counted, read once from Voicemod's log: only what the log tells, with no
    /// trophy of the moment (no rapid fire, no hour of the night) since the plays are not the user's own presses.
    pub fn import(&mut self, plays: &[(NaiveDateTime, String, String)]) {
        if self.log_imported {
            return;
        }
        self.log_imported = true;
        let since = self
            .months
            .keys()
            .next()
            .cloned()
            .unwrap_or_else(|| "9999-99".to_string());
        for (at, id, name) in plays {
            let date = at.date();
            if month_key(date) >= since {
                continue;
            }
            let month = self.months.entry(month_key(date)).or_default();
            month.imported = true;
            month.used.insert(date.day() as u8);
            add(&mut month.sounds, id, name);
            grow(&mut month.days, date.day0() as usize, 31);
            grow(&mut month.hours, at.hour() as usize, 24);
            self.lifetime.sounds += 1;
            if self.lifetime.distinct_sounds.len() < MAX_DISTINCT {
                self.lifetime.distinct_sounds.insert(clipped(id, MAX_ID));
            }
            if self.lifetime.first_day.is_empty() || day_key(date) < self.lifetime.first_day {
                self.lifetime.first_day = day_key(date);
            }
        }
    }
}

/// The longest run of days in a row within a month
fn longest_run(days: &BTreeSet<u8>) -> u32 {
    let (mut best, mut run, mut last) = (0, 0, None);
    for &day in days {
        run = if last == Some(day.wrapping_sub(1)) { run + 1 } else { 1 };
        best = best.max(run);
        last = Some(day);
    }
    best
}

fn ranked(tallies: &BTreeMap<String, Tally>, keep: usize) -> Vec<Ranked> {
    let mut all: Vec<Ranked> = tallies
        .iter()
        .map(|(id, tally)| Ranked {
            id: id.clone(),
            name: tally.name.clone(),
            count: tally.count,
        })
        .collect();
    all.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    all.truncate(keep);
    all
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ranked {
    pub id: String,
    pub name: String,
    pub count: u32,
}

/// A month as the Wrapped tells it
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wrapped {
    pub month: String,
    pub sounds: u32,
    /// The month before's sounds, when it had a Wrapped of its own
    pub previous: Option<u32>,
    pub active_days: u32,
    pub best_streak: u32,
    pub top_sounds: Vec<Ranked>,
    pub top_voices: Vec<Ranked>,
    pub top_macros: Vec<Ranked>,
    pub voices: u32,
    pub macros: u32,
    pub tasks: u32,
    pub knob_steps: u32,
    pub recorded: u32,
    pub replays: u32,
    pub games: u32,
    pub pads: Vec<u32>,
    pub days: Vec<u32>,
    pub hours: Vec<u32>,
    pub imported: bool,
    pub new_trophies: Vec<String>,
    /// All the trophies won up to the end of that month
    pub trophies: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
    }

    fn sound(id: &str) -> Event {
        Event::Sound {
            id: id.into(),
            name: format!("Sound {id}"),
        }
    }

    #[test]
    fn counts_a_month_and_makes_its_wrapped() {
        let mut stats = Stats::default();
        for minute in 0..30 {
            stats.record(
                sound(if minute < 20 { "a" } else { "b" }),
                at(&format!("2026-12-05 21:{minute:02}")),
            );
        }
        stats.record(Event::Pad(1), at("2026-12-06 10:00"));
        stats.record(
            Event::Voice {
                id: "v".into(),
                name: "Robot".into(),
            },
            at("2026-12-06 10:01"),
        );
        let wrapped = stats.wrapped("2026-12").unwrap();
        assert_eq!(wrapped.sounds, 30);
        assert_eq!(wrapped.days.len(), 31);
        assert_eq!(wrapped.days[4], 30);
        assert_eq!(wrapped.hours[21], 30);
        assert_eq!(wrapped.pads[1], 1);
        assert_eq!(wrapped.active_days, 2);
        assert_eq!(wrapped.best_streak, 2);
        assert_eq!(wrapped.top_sounds[0].name, "Sound a");
        assert_eq!(wrapped.top_voices[0].name, "Robot");
        assert_eq!(wrapped.previous, None, "no month before");
        assert!(wrapped.new_trophies.contains(&"firstSound".to_string()));

        let january = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(stats.due(january).as_deref(), Some("2026-12"), "across the new year");
        assert_eq!(
            stats.due(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()),
            None,
            "not before it ends"
        );
        assert_eq!(
            stats.due(NaiveDate::from_ymd_opt(2027, 2, 1).unwrap()),
            None,
            "only the month just ended"
        );
    }

    #[test]
    fn a_quiet_month_makes_no_wrapped() {
        let mut stats = Stats::default();
        for minute in 0..MIN_SOUNDS - 1 {
            stats.record(sound("a"), at(&format!("2026-12-05 21:{minute:02}")));
        }
        assert_eq!(stats.due(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()), None);
    }

    #[test]
    fn keeps_streaks_over_the_years() {
        let mut stats = Stats::default();
        let start = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        for day in 0..400 {
            let date = start + Duration::days(day);
            stats.record(sound("a"), date.and_hms_opt(20, 0, 0).unwrap());
        }
        assert_eq!(stats.lifetime.streak, 400);
        assert_eq!(stats.lifetime.days_used, 400);
        for trophy in [
            "streak7",
            "streak30",
            "streak100",
            "streak365",
            "days365",
            "year1",
            "christmas",
        ] {
            assert!(stats.trophies.contains_key(trophy), "{trophy}");
        }
        assert_eq!(stats.trophies["streak7"], "2026-12-07");
        assert!(!stats.trophies.contains_key("year2"));
        // Each full month of 2027 makes a Wrapped (30 sounds a month at least)
        assert!(stats.trophies.contains_key("wrapped12"));

        // Two months away, then back
        let back = start + Duration::days(460);
        assert!(
            stats
                .record(sound("a"), back.and_hms_opt(20, 0, 0).unwrap())
                .contains(&"comeback")
        );
        assert_eq!(stats.lifetime.streak, 1);
        assert_eq!(stats.lifetime.best_streak, 400);
    }

    #[test]
    fn a_clock_set_back_counts_but_keeps_the_days() {
        let mut stats = Stats::default();
        stats.record(sound("a"), at("2026-12-10 20:00"));
        stats.record(sound("a"), at("2026-12-11 20:00"));
        stats.record(sound("a"), at("2026-12-09 20:00"));
        assert_eq!(stats.lifetime.days_used, 2);
        assert_eq!(stats.lifetime.streak, 2);
        assert_eq!(stats.lifetime.sounds, 3);
        assert_eq!(stats.months["2026-12"].used.len(), 3);

        // A clock a year ahead, put right: the days count again from today
        stats.record(sound("a"), at("2027-12-11 20:00"));
        stats.record(sound("a"), at("2026-12-12 20:00"));
        stats.record(sound("a"), at("2026-12-13 20:00"));
        assert_eq!(stats.lifetime.streak, 2);
        assert_eq!(stats.lifetime.last_day, "2026-12-13");

        // A dead clock battery, back to years before: counted, the days left alone
        let days = stats.lifetime.days_used;
        stats.record(sound("a"), at("2001-01-01 00:00"));
        assert_eq!(
            (stats.lifetime.days_used, stats.lifetime.last_day.as_str()),
            (days, "2026-12-13")
        );
    }

    #[test]
    fn wins_the_trophies_of_the_moment() {
        let mut stats = Stats::default();
        let mut won = Vec::new();
        for second in 0..10 {
            let when = at("2026-12-17 03:30") + Duration::seconds(second * 5);
            won.extend(stats.record(sound("bruh"), when));
        }
        assert!(won.contains(&"rapidFire"), "{won:?}");
        assert!(won.contains(&"nightOwl"));
        // The 17th of December 2027 is a Friday; 2026's is a Thursday
        assert!(!won.contains(&"friday17"));
        assert!(stats.record(sound("x"), at("2027-12-17 15:00")).contains(&"friday17"));

        let mut slow = Stats::default();
        for minute in 0..10 {
            slow.record(sound("bruh"), at("2026-12-05 21:00") + Duration::minutes(minute * 7));
        }
        assert!(!slow.trophies.contains_key("rapidFire"), "not within a minute");
    }

    #[test]
    fn all_pads_and_ten_voices_in_a_day() {
        let mut stats = Stats::default();
        for pad in 0..36 {
            stats.record(Event::Pad(pad), at("2026-12-05 10:00"));
        }
        assert!(stats.trophies.contains_key("allPads"));
        for voice in 0..10 {
            stats.record(
                Event::Voice {
                    id: format!("v{voice}"),
                    name: String::new(),
                },
                at("2026-12-06 10:00"),
            );
        }
        assert!(stats.trophies.contains_key("voices10Day"));
    }

    #[test]
    fn imports_the_plays_from_before() {
        let mut stats = Stats::default();
        stats.record(sound("now"), at("2026-12-01 09:00"));
        let plays: Vec<(NaiveDateTime, String, String)> = (0..25)
            .map(|minute| {
                (
                    at(&format!("2026-11-20 22:{minute:02}")),
                    "old".to_string(),
                    "Name of old".to_string(),
                )
            })
            .chain([(at("2026-12-01 08:00"), "counted".to_string(), String::new())])
            .collect();
        stats.import(&plays);
        let november = stats.wrapped("2026-11").unwrap();
        assert_eq!(november.sounds, 25);
        assert!(november.imported);
        assert_eq!(november.top_sounds[0].name, "Name of old");
        assert_eq!(
            stats.months["2026-12"].sound_count(),
            1,
            "a counted month is left alone"
        );
        assert_eq!(stats.lifetime.first_day, "2026-11-20");
        assert_eq!(
            stats.due(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()).as_deref(),
            Some("2026-11")
        );

        stats.import(&plays);
        assert_eq!(stats.wrapped("2026-11").unwrap().sounds, 25, "only once");
    }

    #[test]
    fn reads_an_older_file() {
        let stats: Stats =
            serde_json::from_str(r#"{"months":{"2026-12":{"sounds":{"a":{"name":"A","count":3}}}}}"#).unwrap();
        assert_eq!(stats.months["2026-12"].sound_count(), 3);
        let wrapped = stats.wrapped("2026-12").unwrap();
        assert_eq!(wrapped.pads.len(), 36);
        assert_eq!(wrapped.hours.len(), 24);
    }

    #[test]
    fn counts_from_a_backup_are_made_safe_to_go_on_with() {
        let hours = vec![9; 40];
        let file = serde_json::json!({
            "months": {
                "2026-11": {"pads": [1, 2], "days": [], "hours": hours, "used": [0, 5, 200]},
                "not a month": {"pads": [1]},
                "2026-13": {}
            },
            "trophies": {"firstSound": "2026-11-02", "madeUp": "2026-11-02", "nightOwl": "yesterday"}
        });
        let mut stats = serde_json::from_value::<Stats>(file).unwrap().sanitised();
        assert_eq!(stats.months.keys().collect::<Vec<_>>(), ["2026-11"]);
        assert_eq!(stats.trophies.keys().collect::<Vec<_>>(), ["firstSound"]);
        assert!(stats.log_imported, "Voicemod's log is not read on top of it");
        // A short list grows as it is counted on
        stats.record(Event::Pad(35), at("2026-11-30 23:00"));
        stats.record(sound("a"), at("2026-11-30 23:00"));
        let wrapped = stats.wrapped("2026-11").unwrap();
        assert_eq!(
            (wrapped.pads.len(), wrapped.days.len(), wrapped.hours.len()),
            (36, 30, 24)
        );
        assert_eq!(wrapped.pads[35], 1);
    }

    #[test]
    fn games_keep_their_records_and_win_trophies() {
        let mut stats = Stats::default();
        let game = |game: &'static str, value: u32| Event::Game { game, value };
        assert_eq!(stats.record(game("memory", 24), at("2026-12-01 20:00")), ["firstGame"]);
        stats.record(game("memory", 30), at("2026-12-02 20:00"));
        assert_eq!(stats.games["memory"].best, 24, "fewer moves win");
        assert_eq!(stats.record(game("memory", 18), at("2026-12-03 20:00")), ["memory18"]);
        assert_eq!(stats.games["memory"].day, "2026-12-03");
        stats.record(game("snake", 10), at("2026-12-03 20:01"));
        stats.record(game("snake", 4), at("2026-12-03 20:02"));
        assert_eq!(stats.games["snake"].best, 10, "more points win");
        stats.record(game("moles", 0), at("2026-12-03 20:03"));
        assert!(!stats.games.contains_key("moles"), "no points, no record");
        stats.record(game("moles", 12), at("2026-12-03 20:03"));
        stats.record(game("simon", 3), at("2026-12-03 20:04"));
        assert_eq!(
            stats.record(game("reflex", 219), at("2026-12-03 20:05")),
            ["allGames", "reflex220"]
        );
        assert_eq!(stats.months["2026-12"].games, 9);
        assert_eq!(stats.wrapped("2026-12").unwrap().games, 9);
        let impossible = GameRecord {
            best: 0,
            day: "2026-12-03".into(),
        };
        stats.games.insert("memory".into(), impossible);
        assert!(
            !stats.sanitised().games.contains_key("memory"),
            "no game makes it, none beats it"
        );
    }
}
