//! The style meter, a hidden extra: sounds played one after another, each a different one, earn points and fill a
//! gauge that climbs the ranks from D to SSS. The same sound again is worth less each time, down to nothing; a pause
//! drains the gauge, faster at the top, and once it is out the points start again from zero.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const RANKS: usize = 7;
/// How much filling each rank's gauge takes, from D
const COST: [f32; RANKS] = [1.0, 1.2, 1.4, 1.7, 2.0, 2.4, 2.8];
/// How fast each rank's gauge empties, in gauges a second, once the grace is over
const DRAIN: [f32; RANKS] = [0.07, 0.09, 0.12, 0.16, 0.2, 0.26, 0.32];
/// Nothing drains this long after a play
const GRACE: Duration = Duration::from_millis(1500);
/// A play this soon after the one before keeps the chain going
const CHAIN: Duration = Duration::from_secs(3);
const CHAIN_BONUS: f32 = 1.3;
/// What the latest plays are compared with
const REMEMBERED: usize = 8;
/// A play worth its full value, then less each time it is among the latest
const REPEATED: [f32; 5] = [1.0, 0.4, 0.15, 0.05, 0.0];
/// The same one twice in a row, on top of that
const RIGHT_AGAIN: f32 = 0.5;
/// A sound's points at D, the others' in proportion; each rank up adds a quarter
const POINTS: f32 = 200.0;
const RANK_POINTS: f32 = 0.25;
/// A rank lost leaves the one below this full
const DROP_TO: f32 = 0.7;

/// What was played: a sound, a voice loaded, or a macro started, each by its id
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Move {
    Sound(String),
    Voice(String),
    Macro(String),
}

impl Move {
    fn worth(&self) -> f32 {
        match self {
            Move::Sound(_) => 0.5,
            Move::Voice(_) => 0.3,
            Move::Macro(_) => 0.7,
        }
    }
}

/// What the overlay draws
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// 0 for D, 6 for SSS
    pub rank: usize,
    /// How full the rank's gauge is, 0 to 1, at `at`
    pub gauge: f32,
    pub at: Instant,
    /// How fast it empties from `drains_from` on, in gauges a second
    pub drain: f32,
    pub drains_from: Instant,
    /// When the rank last changed, and whether up
    pub changed: Instant,
    pub up: bool,
    /// The points since the meter came, and those of the latest move
    pub score: u32,
    pub gain: Gain,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    pub points: u32,
    pub at: Instant,
    /// Not among the latest moves
    pub fresh: bool,
}

#[derive(Default)]
pub struct StyleMeter {
    state: Option<State>,
    latest: VecDeque<Move>,
}

struct State {
    rank: usize,
    gauge: f32,
    /// When the gauge was last worked out
    at: Instant,
    last_move: Instant,
    changed: Instant,
    up: bool,
    score: u32,
    gain: Gain,
}

impl State {
    fn drains_from(&self) -> Instant {
        self.last_move + GRACE
    }

    /// The gauge now, the time since `at` past the grace drained
    fn drained(&mut self, now: Instant) {
        let from = self.at.max(self.drains_from());
        if now > from {
            self.gauge -= DRAIN[self.rank] * (now - from).as_secs_f32();
        }
        self.at = self.at.max(now);
    }
}

impl StyleMeter {
    /// A move made: the meter shows from its first one
    pub fn add(&mut self, played: Move, now: Instant) {
        let repeats = self.latest.iter().filter(|other| **other == played).count();
        let mut worth = played.worth() * REPEATED[repeats.min(REPEATED.len() - 1)];
        if self.latest.back() == Some(&played) {
            worth *= RIGHT_AGAIN;
        }
        self.latest.push_back(played);
        if self.latest.len() > REMEMBERED {
            self.latest.pop_front();
        }
        let chained = self.state.as_ref().is_some_and(|state| now < state.last_move + CHAIN);
        let state = self.state.get_or_insert(State {
            rank: 0,
            gauge: 0.0,
            at: now,
            last_move: now,
            changed: now,
            up: true,
            score: 0,
            gain: Gain {
                points: 0,
                at: now,
                fresh: true,
            },
        });
        state.drained(now);
        if chained {
            worth *= CHAIN_BONUS;
        }
        let points = (worth * POINTS * (1.0 + RANK_POINTS * state.rank as f32)).round() as u32;
        state.score = state.score.saturating_add(points);
        state.gain = Gain {
            points,
            at: now,
            fresh: repeats == 0,
        };
        state.last_move = now;
        state.gauge = state.gauge.max(0.0) + worth / COST[state.rank];
        while state.gauge >= 1.0 && state.rank < RANKS - 1 {
            state.gauge -= 1.0;
            state.rank += 1;
            state.changed = now;
            state.up = true;
        }
        state.gauge = state.gauge.min(1.0);
    }

    /// Drains the gauge; true when the rank changed or the meter went out
    pub fn update(&mut self, now: Instant) -> bool {
        let Some(state) = &mut self.state else {
            return false;
        };
        state.drained(now);
        if state.gauge > 0.0 {
            return false;
        }
        if state.rank == 0 {
            self.state = None;
            self.latest.clear();
        } else {
            state.rank -= 1;
            state.gauge += DROP_TO;
            state.changed = now;
            state.up = false;
        }
        true
    }

    /// When the gauge runs out at this rank
    pub fn next_change(&self) -> Option<Instant> {
        let state = self.state.as_ref()?;
        let from = state.at.max(state.drains_from());
        let left = state.gauge.max(0.0) / DRAIN[state.rank];
        Some(from + Duration::from_secs_f32(left))
    }

    pub fn shown(&self) -> Option<Shown> {
        let state = self.state.as_ref()?;
        Some(Shown {
            rank: state.rank,
            gauge: state.gauge.clamp(0.0, 1.0),
            at: state.at,
            drain: DRAIN[state.rank],
            drains_from: state.drains_from(),
            changed: state.changed,
            up: state.up,
            score: state.score,
            gain: state.gain,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(number: u32) -> Move {
        Move::Sound(format!("sound-{number}"))
    }

    fn rank(meter: &StyleMeter) -> Option<usize> {
        meter.shown().map(|shown| shown.rank)
    }

    #[test]
    fn varied_sounds_in_a_chain_climb_to_sss() {
        let start = Instant::now();
        let mut meter = StyleMeter::default();
        for step in 0..40 {
            let now = start + Duration::from_millis(1200 * step);
            meter.update(now);
            meter.add(sound(step as u32), now);
        }
        assert_eq!(rank(&meter), Some(RANKS - 1));
    }

    #[test]
    fn the_same_sound_over_and_over_stays_low() {
        let start = Instant::now();
        let mut meter = StyleMeter::default();
        for step in 0..40 {
            let now = start + Duration::from_millis(1200 * step);
            meter.update(now);
            meter.add(sound(1), now);
        }
        assert!(rank(&meter).unwrap() <= 1, "{:?}", rank(&meter));
    }

    #[test]
    fn a_pause_drops_the_ranks_one_by_one_then_hides_the_meter() {
        let start = Instant::now();
        let mut meter = StyleMeter::default();
        for step in 0..12 {
            meter.add(sound(step), start + Duration::from_millis(1000 * u64::from(step)));
        }
        let top = rank(&meter).unwrap();
        assert!(top >= 2);
        let mut now = start + Duration::from_secs(12);
        let mut seen = vec![top];
        while let Some(at) = meter.next_change() {
            now = at.max(now);
            assert!(meter.update(now));
            if let Some(rank) = rank(&meter) {
                seen.push(rank);
            }
        }
        let expected: Vec<usize> = (0..=top).rev().collect();
        assert_eq!(seen, expected);
        assert_eq!(meter.shown(), None);
    }

    #[test]
    fn the_same_sound_again_earns_less_each_time_down_to_nothing() {
        let start = Instant::now();
        let mut meter = StyleMeter::default();
        let gains: Vec<u32> = (0..6)
            .map(|step| {
                meter.add(sound(1), start + Duration::from_secs(5 * step));
                meter.shown().unwrap().gain.points
            })
            .collect();
        assert!(
            gains.windows(2).all(|pair| pair[1] < pair[0] || pair[1] == 0),
            "{gains:?}"
        );
        assert_eq!(*gains.last().unwrap(), 0);
        meter.add(sound(2), start + Duration::from_secs(31));
        let fresh = meter.shown().unwrap().gain;
        assert!(fresh.fresh && fresh.points >= gains[0], "{fresh:?}");
    }

    #[test]
    fn nothing_drains_during_the_grace() {
        let start = Instant::now();
        let mut meter = StyleMeter::default();
        meter.add(sound(1), start);
        let before = meter.shown().unwrap().gauge;
        assert!(!meter.update(start + GRACE));
        assert_eq!(meter.shown().unwrap().gauge, before);
        meter.update(start + GRACE + Duration::from_secs(1));
        assert!(meter.shown().unwrap().gauge < before);
    }
}
