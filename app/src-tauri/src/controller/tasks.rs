//! The actions with options of their own, from a pad, a knob gesture, a wheel slice or a macro step.

use super::{Controller, Output, PADS, WHITE};
use crate::computer::Command;
use crate::protocol::Led;
use crate::soundboard::{Pad, Sound};
use crate::tasks::{Pool, Spin, Task};
use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

/// The light's first steps, and how much slower the last ones get
const FASTEST_STEP: Duration = Duration::from_millis(35);
const SLOWING: f32 = 260.0;
/// Where it stopped blinks this many times before it plays
const BLINKS: u32 = 3;
const BLINK_ON: Duration = Duration::from_millis(140);
const BLINK: Duration = Duration::from_millis(250);
/// The others meanwhile, in their colour
const DIMMED: f32 = 0.2;

/// The light running over the page's pads
pub(super) struct Roulette {
    page: usize,
    targets: Vec<u8>,
    /// When the light reaches each pad: the last is where it stops
    steps: Vec<(Instant, u8)>,
    /// When it starts blinking, and when the blinking ends and the pad plays
    stopped: Instant,
    ends: Instant,
}

impl Roulette {
    fn lit(&self, now: Instant) -> Option<u8> {
        self.steps.iter().rev().find(|(at, _)| *at <= now).map(|(_, pad)| *pad)
    }

    fn stop(&self) -> u8 {
        self.steps.last().map_or(0, |(_, pad)| *pad)
    }
}

impl Controller {
    /// `pad`: the pad that asked, which may hold keys down until it is let go
    pub(super) fn run_task(&mut self, task: &Task, pad: Option<u8>, now: Instant) {
        let command = match task {
            // Not filled in yet
            Task::Shortcut { keys, .. } if keys.is_empty() => return,
            Task::Open { target } if target.is_empty() => return,
            Task::Type { text, enter: false } if text.is_empty() => return,
            Task::Shortcut { keys, hold } => match pad.filter(|_| *hold) {
                Some(pad) => {
                    self.held_keys.insert(pad, keys.clone());
                    Command::Press(keys.clone())
                }
                None => Command::Tap(keys.clone()),
            },
            Task::Open { target } => Command::Open(target.clone()),
            Task::Type { text, enter } => Command::Type {
                text: text.clone(),
                enter: *enter,
            },
            Task::RandomSound { from, no_repeat } => {
                self.count(crate::stats::Event::Task(task.kind()));
                self.random_sound(from, *no_repeat, now);
                return;
            }
            Task::Roulette { voices, spin } => {
                self.count(crate::stats::Event::Task(task.kind()));
                self.spin_roulette(*voices, *spin, now);
                return;
            }
        };
        self.count(crate::stats::Event::Task(task.kind()));
        self.outputs.push(Output::Computer(command));
    }

    /// The keys a pad held down go up with it
    pub(super) fn release_keys(&mut self, pad: u8) {
        if let Some(keys) = self.held_keys.remove(&pad) {
            self.outputs.push(Output::Computer(Command::Release(keys)));
        }
    }

    /// The sounds a random pick takes from, those in the licence only
    fn pool(&self, from: &Pool) -> Vec<Sound> {
        let sounds: Vec<Sound> = match from {
            Pool::Soundboard { id } => self
                .soundboards
                .iter()
                .filter(|soundboard| soundboard.id == *id)
                .flat_map(|soundboard| soundboard.sounds.clone())
                .collect(),
            Pool::Page { id } => self
                .pages
                .iter()
                .filter(|page| page.soundboard_id == *id)
                .flat_map(|page| page.pads.iter().flatten())
                .filter_map(|pad| match pad {
                    Pad::Sound(sound) => Some(sound.clone()),
                    _ => None,
                })
                .collect(),
            Pool::Sounds { sounds } => sounds
                .iter()
                .filter_map(|picked| self.sounds.get(&picked.id).cloned())
                .collect(),
        };
        sounds.into_iter().filter(|sound| sound.enabled).collect()
    }

    fn random_sound(&mut self, from: &Pool, no_repeat: bool, now: Instant) {
        let mut sounds = self.pool(from);
        if no_repeat && sounds.len() > 1 {
            sounds.retain(|sound| self.last_random.as_ref() != Some(&sound.id));
        }
        if sounds.is_empty() {
            self.last = Some((self.texts.no_sound.to_string(), now));
            return;
        }
        let sound = sounds.swap_remove(pick(now, sounds.len()));
        self.last_random = Some(sound.id.clone());
        self.last = Some((sound.name.clone(), now));
        self.press_sound(None, None, sound, now);
        self.sound_started();
    }

    /// Pressed again while it runs, it stops where the light is and plays at once.
    fn spin_roulette(&mut self, voices: bool, spin: Spin, now: Instant) {
        if let Some(roulette) = self.roulette.take() {
            let pad = roulette.lit(now).unwrap_or_else(|| roulette.stop());
            self.roulette_plays(pad, now);
            return;
        }
        let Some(page) = self.pages.get(self.page) else {
            return;
        };
        let targets: Vec<u8> = (0..PADS as u8)
            .filter(|&pad| match page.pads.get(usize::from(pad)) {
                Some(Some(Pad::Sound(sound))) => sound.enabled,
                Some(Some(Pad::Voice(voice))) => voices && voice.enabled,
                _ => false,
            })
            .collect();
        if targets.is_empty() {
            self.last = Some((self.texts.no_sound.to_string(), now));
            return;
        }
        let stop = pick(now, targets.len());
        let steps = steps(&targets, stop, spin.duration(), now);
        let stopped = steps.last().map_or(now, |(at, _)| *at) + BLINK;
        self.last = Some((self.texts.task_name(&Task::Roulette { voices, spin }).to_string(), now));
        self.roulette = Some(Roulette {
            page: self.page,
            targets,
            steps,
            stopped,
            ends: stopped + BLINK * BLINKS,
        });
    }

    pub(super) fn advance_roulette(&mut self, now: Instant) {
        let ends = self.roulette.as_ref().map(|roulette| roulette.ends);
        if ends.is_some_and(|ends| ends <= now)
            && let Some(roulette) = self.roulette.take()
            && roulette.page == self.page
        {
            self.roulette_plays(roulette.stop(), now);
        }
    }

    fn roulette_plays(&mut self, pad: u8, now: Instant) {
        match self.pad_at(pad).cloned() {
            Some(Pad::Sound(sound)) => {
                self.last = Some((sound.name.clone(), now));
                self.flashes.insert(pad, now + super::PRESS_FLASH);
                self.press_sound(Some(pad), None, sound, now);
                self.sound_started();
            }
            Some(Pad::Voice(voice)) => self.load_voice(voice, now),
            _ => {}
        }
    }

    pub(super) fn roulette_wake(&self, now: Instant) -> Option<Instant> {
        let roulette = self.roulette.as_ref()?;
        let next_step = roulette.steps.iter().map(|(at, _)| *at).find(|at| *at > now);
        // While it blinks, at each change of the blink
        let blink = (now >= roulette.stopped).then(|| {
            let since = now - roulette.stopped;
            let slot = since.as_millis() / BLINK.as_millis();
            let slot_start = roulette.stopped + BLINK * slot as u32;
            if since < BLINK * slot as u32 + BLINK_ON {
                slot_start + BLINK_ON
            } else {
                slot_start + BLINK
            }
        });
        // Between the last step and the blinking, the blinking's start
        let waiting = (now < roulette.stopped).then_some(roulette.stopped);
        next_step.or(blink).or(waiting).map(|at| at.min(roulette.ends))
    }

    /// The pad lit, then blinking where it stopped; the other pads it runs over dim, the rest off.
    pub(super) fn roulette_led(&self, pad: u8, now: Instant) -> Option<Led> {
        let roulette = self.roulette.as_ref().filter(|roulette| roulette.page == self.page)?;
        if now >= roulette.stopped {
            let since = now - roulette.stopped;
            let on = since.as_millis() % BLINK.as_millis() < BLINK_ON.as_millis();
            if pad == roulette.stop() && on {
                return Some(Led::solid(WHITE.map(|level| level.saturating_mul(2))));
            }
        } else if roulette.lit(now) == Some(pad) {
            return Some(Led::solid(WHITE.map(|level| level.saturating_mul(2))));
        }
        if !roulette.targets.contains(&pad) {
            return Some(Led::OFF);
        }
        let led = self.content_led(pad, now);
        Some(Led::solid(
            led.color.map(|level| (f32::from(level) * DIMMED).round() as u8),
        ))
    }
}

/// Fast at first, slower towards the end as a wheel would, for `length`, ending on the target at `stop`: the light
/// starts as many pads back as it takes steps.
fn steps(targets: &[u8], stop: usize, length: Duration, now: Instant) -> Vec<(Instant, u8)> {
    let mut times = vec![Duration::ZERO];
    let mut spent = Duration::ZERO;
    while spent < length {
        let progress = (spent.as_secs_f32() / length.as_secs_f32()).min(1.0);
        spent += FASTEST_STEP + Duration::from_millis((SLOWING * progress * progress) as u64);
        times.push(spent);
    }
    let count = targets.len();
    let back = (times.len() - 1) % count;
    let first = (stop % count + count - back) % count;
    times
        .into_iter()
        .enumerate()
        .map(|(step, spent)| (now + spent, targets[(first + step) % count]))
        .collect()
}

/// A number below `count`, different at each call
fn pick(now: Instant, count: usize) -> usize {
    RandomState::new().hash_one(now) as usize % count.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slows_down_and_stops_where_it_was_meant_to() {
        let now = Instant::now();
        let targets = [2, 5, 9, 20];
        let steps = steps(&targets, 2, Duration::from_millis(2000), now);
        assert_eq!(steps.last().map(|(_, pad)| *pad), Some(9));
        let length = steps.last().unwrap().0 - now;
        assert!(
            length >= Duration::from_millis(2000) && length < Duration::from_millis(2400),
            "{length:?}"
        );
        let gaps: Vec<Duration> = steps.windows(2).map(|pair| pair[1].0 - pair[0].0).collect();
        assert!(gaps.first() < gaps.last());
    }

    #[test]
    fn lasts_as_long_on_a_full_page() {
        let now = Instant::now();
        let targets: Vec<u8> = (0..32).collect();
        for stop in [0, 17, 31] {
            let steps = steps(&targets, stop, Duration::from_millis(2000), now);
            assert_eq!(steps.last().map(|(_, pad)| *pad), Some(targets[stop]));
            assert!(steps.last().unwrap().0 - now < Duration::from_millis(2400));
        }
    }
}
