//! The style meter on the PC screen (src/style.rs): the rank's letters, drawn by the app in Pirata One (SIL Open Font
//! License, `OFL-PirataOne.txt` in this folder) or a picture the user chose for that rank, with the gauge below, in a
//! window like the overlay's.

use super::draw::Image;
use super::native::NativeWindow;
use super::{Rect, anchored, free_area, run_on};
use crate::settings::{Anchor, OverlayScreen};
use crate::style::{Gain, RANKS, Shown};
use fontdue::{Font, FontSettings};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};
use tauri::AppHandle;

// Sizes in points at 100 %, multiplied by the screen's scale and the size set. The margin leaves room for the letters
// coming in big, their glow and the sparks, so none of them is cut at the window's edge.
const WIDTH: f32 = 340.0;
const MARGIN: f32 = 34.0;
const LETTERS: f32 = 118.0;
const BAR_GAP: f32 = 10.0;
const BAR_WIDTH: f32 = 236.0;
const BAR_HEIGHT: f32 = 12.0;
/// How far the bar's top leans right of its bottom
const BAR_LEAN: f32 = 9.0;
const BAR_GLOW: f32 = 9.0;
const SCORE_GAP: f32 = 7.0;
const SCORE: f32 = 30.0;
const GAIN: f32 = 22.0;
/// How far a gain rises as it fades
const GAIN_RISE: f32 = 18.0;
const SPARK_TRAVEL: f32 = 92.0;
const SPARK_SIZE: f32 = 3.2;
const SPARKS: usize = 18;

const FRAME: Duration = Duration::from_millis(16);
const FADE_IN: Duration = Duration::from_millis(150);
const FADE_OUT: Duration = Duration::from_millis(450);
/// With no move for this long it fades away; the meter goes on unseen, and shows again at the next move
const IDLE: Duration = Duration::from_secs(4);
const IDLE_FADE: Duration = Duration::from_millis(800);
/// A new rank comes in big, overshoots a little and settles
const POP: Duration = Duration::from_millis(320);
const POP_FROM: f32 = 1.3;
const FLASH: Duration = Duration::from_millis(320);
const SPARK_TIME: Duration = Duration::from_millis(700);
/// A rank lost shakes for a moment
const SHAKE: Duration = Duration::from_millis(320);
/// The score counts up to its new value, the gain shows above it
const COUNT_UP: Duration = Duration::from_millis(380);
const GAIN_TIME: Duration = Duration::from_millis(1100);
/// From S up, the glow breathes
const BREATHE: f32 = 1.6;
/// The demo's ranks, one after another, and how long the last stays
const DEMO_STEP: Duration = Duration::from_millis(650);
const DEMO_HOLD: Duration = Duration::from_millis(1600);
/// While shown, how often it looks for its screen again
const REPLACE_EVERY: Duration = Duration::from_secs(3);

const TEXTS: [&str; RANKS] = ["D", "C", "B", "A", "S", "SS", "SSS"];
/// The letters' own size, smaller as they get more
const TEXT_SIZE: [f32; RANKS] = [1.0, 1.0, 1.0, 1.0, 1.0, 0.86, 0.74];
/// Each rank's metal, top to bottom: light, middle, the dark band across, and its glow
const METAL: [[[u8; 3]; 4]; RANKS] = [
    [[235, 238, 245], [120, 126, 140], [40, 44, 54], [170, 180, 200]],
    [[240, 246, 255], [150, 175, 215], [60, 75, 110], [160, 190, 240]],
    [[200, 230, 255], [40, 130, 240], [10, 40, 110], [40, 140, 255]],
    [[170, 215, 255], [20, 95, 215], [5, 25, 80], [30, 110, 255]],
    [[255, 250, 215], [255, 190, 40], [150, 60, 0], [255, 170, 30]],
    [[255, 252, 225], [255, 205, 45], [165, 75, 0], [255, 190, 40]],
    [[255, 255, 240], [255, 220, 60], [180, 90, 0], [255, 215, 60]],
];
/// A gain for a move repeated: dull steel
const DULL: [[u8; 3]; 4] = [[170, 172, 180], [96, 98, 108], [50, 52, 60], [90, 92, 100]];
const OUTLINE: [u8; 3] = [8, 8, 12];
const TRACK: [u8; 3] = [14, 14, 19];
const TRACK_LINE: [u8; 3] = [70, 70, 82];
const SHADOW: [u8; 3] = [0, 0, 0];

/// A picture the user chose for a rank: RGBA, not multiplied by its alpha
#[derive(Clone)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StyleLook {
    pub anchor: Anchor,
    /// 1 for the full size
    pub size: f32,
    pub screen: OverlayScreen,
}

pub enum StyleUpdate {
    Shown(Option<Shown>),
    Look(StyleLook),
    /// The pictures chosen, by rank
    Pictures(Vec<Option<Picture>>),
    /// The Overlay page's preview: every rank in turn
    Demo,
}

thread_local! {
    static WINDOW: RefCell<Option<NativeWindow>> = const { RefCell::new(None) };
}

pub fn start(app: &AppHandle, look: StyleLook) -> Sender<StyleUpdate> {
    let (sender, updates) = mpsc::channel();
    let app = app.clone();
    thread::Builder::new()
        .name("style overlay".into())
        .spawn(move || run(&app, &updates, look))
        .expect("the style overlay's thread starts");
    sender
}

/// What is drawn: the meter, the demo, or the meter going away
#[derive(Clone, Copy)]
enum Showing {
    Meter(Shown),
    /// Faded away after a while without moves, the meter still going
    Asleep(Shown),
    Demo(Instant),
    Leaving {
        last: Shown,
        since: Instant,
    },
}

fn run(app: &AppHandle, updates: &Receiver<StyleUpdate>, mut look: StyleLook) {
    let mut painter = Painter::new();
    let mut showing: Option<Showing> = None;
    // The meter as last sent, to go back to after the demo
    let mut meter: Option<Shown> = None;
    let mut since = Instant::now();
    let mut area: Option<(Rect, f64)> = None;
    let mut area_found: Option<Instant> = None;
    let mut window_shown = false;
    loop {
        let received = if showing.is_some() && !matches!(showing, Some(Showing::Asleep(_))) {
            updates.recv_timeout(FRAME)
        } else {
            updates.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let mut received = match received {
            Ok(update) => vec![update],
            Err(RecvTimeoutError::Timeout) => Vec::new(),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        received.extend(updates.try_iter());
        let now = Instant::now();
        for update in received {
            match update {
                StyleUpdate::Shown(Some(shown)) => {
                    meter = Some(shown);
                    match showing {
                        Some(Showing::Demo(_)) => continue,
                        // Back before it faded out: at once, as it still showed
                        Some(Showing::Leaving { .. }) => since = now.checked_sub(FADE_IN).unwrap_or(now),
                        Some(Showing::Meter(_)) => {}
                        // Only a move brings it back, not a rank lost meanwhile
                        Some(Showing::Asleep(last)) if last.gain.at == shown.gain.at => {
                            showing = Some(Showing::Asleep(shown));
                            continue;
                        }
                        Some(Showing::Asleep(_)) | None => since = now,
                    }
                    showing = Some(Showing::Meter(shown));
                }
                StyleUpdate::Shown(None) => {
                    meter = None;
                    match showing {
                        Some(Showing::Meter(last)) => showing = Some(Showing::Leaving { last, since: now }),
                        Some(Showing::Asleep(_)) => showing = None,
                        _ => {}
                    }
                }
                StyleUpdate::Look(newer) => {
                    if newer.screen != look.screen {
                        area = None;
                        area_found = None;
                    }
                    look = newer;
                }
                StyleUpdate::Pictures(pictures) => painter.set_pictures(pictures),
                StyleUpdate::Demo => {
                    since = now;
                    showing = Some(Showing::Demo(now));
                }
            }
        }

        let (shown, alpha) = match showing {
            None | Some(Showing::Asleep(_)) => (None, 0.0),
            Some(Showing::Meter(shown)) => {
                let idle = now.saturating_duration_since(shown.gain.at + IDLE);
                let left = 1.0 - idle.as_secs_f32() / IDLE_FADE.as_secs_f32();
                if left <= 0.0 {
                    showing = Some(Showing::Asleep(shown));
                    if window_shown {
                        run_on(app, &WINDOW, NativeWindow::hide);
                        window_shown = false;
                    }
                    continue;
                }
                (Some(shown), fade_in(now, since).min(left))
            }
            Some(Showing::Leaving { last, since: leaving }) => {
                let left = 1.0 - (now - leaving).as_secs_f32() / FADE_OUT.as_secs_f32();
                (Some(last).filter(|_| left > 0.0), left.min(fade_in(now, since)))
            }
            Some(Showing::Demo(started)) => match demo(started, now) {
                Some(shown) => (Some(shown), fade_in(now, since)),
                None => {
                    let left = 1.0 - (now - started - demo_length()).as_secs_f32() / FADE_OUT.as_secs_f32();
                    let last = demo(started, started + demo_length() - FRAME);
                    (last.filter(|_| left > 0.0), left)
                }
            },
        };
        let Some(shown) = shown else {
            if let (Some(Showing::Demo(_)), Some(last)) = (showing, meter) {
                showing = Some(Showing::Meter(last));
                since = now;
                continue;
            }
            if matches!(showing, Some(Showing::Asleep(_))) {
                continue;
            }
            showing = None;
            if window_shown {
                run_on(app, &WINDOW, NativeWindow::hide);
                window_shown = false;
            }
            continue;
        };
        // Not found, looked for again a little later; found, now and then, as screens come and go
        let again = if area.is_none() {
            super::PLACE_RETRY
        } else {
            REPLACE_EVERY
        };
        if area_found.is_none_or(|found| now >= found + again) {
            area = free_area(app, &look.screen);
            area_found = Some(now);
        }
        let Some((free, scale)) = area else {
            continue;
        };
        let image = painter.draw(&shown, scale as f32 * look.size, now);
        let (x, y) = anchored(free, (image.width, image.height), scale, look.anchor);
        run_on(app, &WINDOW, move |window| {
            window.show(&image, x, y, scale, alpha.clamp(0.0, 1.0));
        });
        window_shown = true;
    }
}

fn fade_in(now: Instant, since: Instant) -> f32 {
    ((now - since).as_secs_f32() / FADE_IN.as_secs_f32()).min(1.0)
}

fn demo_length() -> Duration {
    DEMO_STEP * RANKS as u32 + DEMO_HOLD
}

/// The demo at `now`: each rank's gauge filling in turn with a move's points, the last one held full
fn demo(started: Instant, now: Instant) -> Option<Shown> {
    let elapsed = now.checked_duration_since(started)?;
    if elapsed >= demo_length() {
        return None;
    }
    let step = (elapsed.as_millis() / DEMO_STEP.as_millis()).min(RANKS as u128 - 1) as usize;
    let into = elapsed - DEMO_STEP * step as u32;
    let points = |rank: usize| 100 * (4 + rank as u32);
    Some(Shown {
        rank: step,
        gauge: (into.as_secs_f32() / DEMO_STEP.as_secs_f32()).min(1.0),
        at: now,
        drain: 0.0,
        drains_from: now,
        changed: started + DEMO_STEP * step as u32,
        up: true,
        score: (0..=step).map(points).sum(),
        gain: Gain {
            points: points(step),
            at: started + DEMO_STEP * step as u32,
            // One repeated, to show it too
            fresh: step != 2,
        },
    })
}

/// Something drawn once and placed many times: its glow apart, so it can breathe
struct Art {
    glow: Image,
    body: Image,
    /// The room around the shape, for its outline and glow, in pixels
    pad: f32,
}

/// What is drawn in metal, and how high in pixels
#[derive(Clone, PartialEq, Eq, Hash)]
struct ArtKey {
    text: String,
    height: u32,
    metal: Metal,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Metal {
    Rank(usize),
    Dull,
}

impl Metal {
    fn colours(self) -> [[u8; 3]; 4] {
        match self {
            Metal::Rank(rank) => METAL[rank],
            Metal::Dull => DULL,
        }
    }
}

struct Painter {
    font: Font,
    /// The ranks' letters, the scores and the gains as drawn
    arts: HashMap<ArtKey, Art>,
    /// The user's pictures as drawn, by rank and height in pixels
    pictures_drawn: HashMap<(usize, u32), Art>,
    pictures: Vec<Option<Picture>>,
    /// The shadow behind it all, the same at each frame for a size
    backdrop: Option<Image>,
}

impl Painter {
    fn new() -> Self {
        let font = Font::from_bytes(
            include_bytes!("PirataOne-Regular.ttf") as &[u8],
            FontSettings::default(),
        )
        .expect("the style meter's font is valid");
        Self {
            font,
            arts: HashMap::new(),
            pictures_drawn: HashMap::new(),
            pictures: vec![None; RANKS],
            backdrop: None,
        }
    }

    /// A line of characters in metal, each drawn once and kept, ending at `right` or starting at `left`
    #[allow(clippy::too_many_arguments)]
    fn line(
        &mut self,
        image: &mut Image,
        text: &str,
        height: f32,
        metal: Metal,
        (x, y): (f32, f32),
        from_right: bool,
        zoom: f32,
        alpha: f32,
    ) {
        let tracking = height * 0.07;
        let widths: Vec<f32> = text
            .chars()
            .map(|ch| {
                let art = self.metal(&ch.to_string(), height, metal);
                art.body.width as f32 - 2.0 * art.pad
            })
            .collect();
        let total = (widths.iter().sum::<f32>() + tracking * widths.len().saturating_sub(1) as f32) * zoom;
        let mut pen = if from_right { x - total } else { x };
        for (ch, width) in text.chars().zip(widths) {
            let art = self.metal(&ch.to_string(), height, metal);
            let centre = (pen + width * zoom / 2.0, y);
            place(image, &art.glow, centre, zoom, 0.0, alpha * 0.6);
            place(image, &art.body, centre, zoom, 0.0, alpha);
            pen += (width + tracking) * zoom;
        }
    }

    fn set_pictures(&mut self, pictures: Vec<Option<Picture>>) {
        self.pictures = pictures;
        self.pictures_drawn.clear();
    }

    /// Text in metal, `height` pixels for a capital
    fn metal(&mut self, text: &str, height: f32, metal: Metal) -> &Art {
        if self.arts.len() > 160 {
            self.arts.clear();
        }
        let key = ArtKey {
            text: text.to_string(),
            height: height.round() as u32,
            metal,
        };
        let font = &self.font;
        self.arts
            .entry(key)
            .or_insert_with(|| metal_text(font, text, height, metal.colours()))
    }

    fn rank_art(&mut self, rank: usize, height: f32) -> &Art {
        let picture = self.pictures.get(rank).cloned().flatten();
        match picture {
            Some(picture) => {
                let glow = METAL[rank][3];
                self.pictures_drawn
                    .entry((rank, height.round() as u32))
                    .or_insert_with(|| fitted(&picture, height, glow))
            }
            None => {
                let size = height * TEXT_SIZE[rank];
                self.metal(TEXTS[rank], size, Metal::Rank(rank))
            }
        }
    }

    fn draw(&mut self, shown: &Shown, scale: f32, now: Instant) -> Image {
        let points = |value: f32| value * scale;
        let margin = points(MARGIN);
        let letters_bottom = margin + points(LETTERS);
        let bar_top = letters_bottom + points(BAR_GAP);
        let score_top = bar_top + points(BAR_HEIGHT + SCORE_GAP);
        let width = points(WIDTH).round() as usize;
        let height = (score_top + points(SCORE) + margin).round() as usize;
        let backdrop = self
            .backdrop
            .take()
            .filter(|kept| kept.width == width && kept.height == height)
            .unwrap_or_else(|| {
                let mut shadow = Image::new(width, height);
                let middle = (width as f32 / 2.0, height as f32 / 2.0);
                paint_backdrop(&mut shadow, middle, (width as f32 * 0.47, height as f32 * 0.47));
                shadow
            });
        let mut image = backdrop.clone();
        self.backdrop = Some(backdrop);
        let rank = shown.rank.min(RANKS - 1);
        let metal = METAL[rank];
        let centre = (width as f32 / 2.0, margin + points(LETTERS) / 2.0);

        // A new rank comes in big and settles with a flash and sparks; a lost one shakes
        let changed = now.saturating_duration_since(shown.changed);
        let (zoom, flash, shake) = if shown.up {
            let t = (changed.as_secs_f32() / POP.as_secs_f32()).min(1.0);
            let flash = 1.0 - (changed.as_secs_f32() / FLASH.as_secs_f32()).min(1.0);
            (POP_FROM + (1.0 - POP_FROM) * ease_out_back(t), flash * 0.85, 0.0)
        } else {
            let left = 1.0 - (changed.as_secs_f32() / SHAKE.as_secs_f32()).min(1.0);
            (1.0, 0.0, (changed.as_secs_f32() * 55.0).sin() * points(7.0) * left)
        };
        if shown.up && changed < SPARK_TIME {
            sparks(&mut image, centre, changed, rank, scale);
        }

        // From S up the glow breathes; below it stays
        let elapsed = now.saturating_duration_since(shown.changed).as_secs_f32();
        let glow = if rank >= 4 {
            0.75 + 0.25 * (elapsed * std::f32::consts::TAU / BREATHE).sin()
        } else {
            0.8
        };
        let room = (points(LETTERS), width as f32 - 2.0 * margin);
        let art = self.rank_art(rank, points(LETTERS));
        // Their glow included, within their room; coming in big, still inside the margin
        let fit = (room.0 / art.body.height as f32)
            .min(room.1 / POP_FROM / art.body.width as f32)
            .min(1.0);
        let at = (centre.0 + shake, centre.1);
        place(&mut image, &art.glow, at, zoom * fit, 0.0, glow);
        place(&mut image, &art.body, at, zoom * fit, flash, 1.0);

        let bar_left = (width as f32 - points(BAR_WIDTH)) / 2.0;
        let bar = Bar {
            left: bar_left,
            top: bar_top,
            width: points(BAR_WIDTH),
            height: points(BAR_HEIGHT),
            lean: points(BAR_LEAN),
        };
        bar.draw(&mut image, gauge_now(shown, now), metal, points(BAR_GLOW));

        // The score counts up to its new value; the move's points rise and fade beside it
        let since_gain = now.saturating_duration_since(shown.gain.at);
        let counted = ease_out((since_gain.as_secs_f32() / COUNT_UP.as_secs_f32()).min(1.0));
        let from = shown.score.saturating_sub(shown.gain.points) as f32;
        let score = (from + (shown.score as f32 - from) * counted).round() as u32;
        let score_height = points(SCORE) * 0.8;
        let right = bar_left + points(BAR_WIDTH);
        let middle = score_top + points(SCORE) / 2.0;
        let digits = score.to_string();
        self.line(
            &mut image,
            &digits,
            score_height,
            Metal::Rank(rank),
            (right, middle),
            true,
            1.0,
            1.0,
        );

        if since_gain < GAIN_TIME {
            let t = since_gain.as_secs_f32() / GAIN_TIME.as_secs_f32();
            let alpha = (1.0 - t).powf(1.6);
            let pop = 1.0 + 0.35 * (1.0 - (t * 5.0).min(1.0));
            let gain_metal = if shown.gain.fresh { Metal::Rank(4) } else { Metal::Dull };
            let text = format!("+{}", shown.gain.points);
            let at = (bar_left + points(BAR_LEAN), middle - points(GAIN_RISE) * ease_out(t));
            self.line(&mut image, &text, points(GAIN) * 0.8, gain_metal, at, false, pop, alpha);
        }
        image
    }
}

fn gauge_now(shown: &Shown, now: Instant) -> f32 {
    let from = shown.at.max(shown.drains_from);
    let drained = now.saturating_duration_since(from).as_secs_f32() * shown.drain;
    (shown.gauge - drained).clamp(0.0, 1.0)
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Past the end a little, then back
fn ease_out_back(t: f32) -> f32 {
    let (c1, c3) = (1.4, 2.4);
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// A soft shadow behind it all, so it reads over any window
fn paint_backdrop(image: &mut Image, (cx, cy): (f32, f32), (rx, ry): (f32, f32)) {
    for y in 0..image.height {
        for x in 0..image.width {
            let dx = (x as f32 + 0.5 - cx) / rx;
            let dy = (y as f32 + 0.5 - cy) / ry;
            let distance = dx * dx + dy * dy;
            if distance < 1.0 {
                image.blend(x, y, SHADOW, 0.38 * (1.0 - distance).powf(1.8));
            }
        }
    }
}

/// Sparks flying out of the letters when a rank is reached
fn sparks(image: &mut Image, (cx, cy): (f32, f32), since: Duration, rank: usize, scale: f32) {
    let t = since.as_secs_f32() / SPARK_TIME.as_secs_f32();
    let colour = METAL[rank][3];
    for index in 0..SPARKS {
        // Spread round the circle, each at its own speed, the same each time for a rank
        let angle = index as f32 * 2.399_963 + rank as f32;
        let speed = 0.55 + 0.45 * ((index * 7 + rank * 3) % 10) as f32 / 9.0;
        let travel = SPARK_TRAVEL * scale * speed * ease_out(t);
        let (x, y) = (cx + angle.cos() * travel, cy + angle.sin() * travel * 0.8);
        let radius = SPARK_SIZE * scale * (1.0 - t);
        let alpha = (1.0 - t).powf(1.3);
        dot(image, (x, y), radius * 2.4, colour, alpha * 0.5);
        dot(image, (x, y), radius, [255, 255, 245], alpha);
    }
}

fn dot(image: &mut Image, (cx, cy): (f32, f32), radius: f32, colour: [u8; 3], alpha: f32) {
    if radius <= 0.0 {
        return;
    }
    let (left, right) = (
        (cx - radius).floor().max(0.0) as usize,
        (cx + radius).ceil().max(0.0) as usize,
    );
    let (top, bottom) = (
        (cy - radius).floor().max(0.0) as usize,
        (cy + radius).ceil().max(0.0) as usize,
    );
    for y in top..bottom.min(image.height) {
        for x in left..right.min(image.width) {
            let distance = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) / radius;
            if distance < 1.0 {
                image.blend(x, y, colour, alpha * (1.0 - distance * distance));
            }
        }
    }
}

/// The gauge: a leaning bar with tens marked, filled in the rank's metal with a bright edge and a glow
struct Bar {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    lean: f32,
}

impl Bar {
    /// Along the bar, from its left edge at that height
    fn along(&self, x: f32, y: f32) -> f32 {
        let down = ((y - self.top) / self.height).clamp(0.0, 1.0);
        x - self.left - self.lean * (1.0 - down)
    }

    fn draw(&self, image: &mut Image, gauge: f32, metal: [[u8; 3]; 4], glow: f32) {
        let filled = self.width * gauge;
        let line = (self.height / 10.0).max(1.0);
        let (x0, x1) = (
            (self.left - glow).max(0.0) as usize,
            (self.left + self.width + self.lean + glow) as usize,
        );
        let (y0, y1) = (
            (self.top - glow).max(0.0) as usize,
            (self.top + self.height + glow) as usize,
        );
        for y in y0..y1.min(image.height) {
            let py = y as f32 + 0.5;
            let inside_y = py >= self.top && py <= self.top + self.height;
            let off_y = (self.top - py).max(py - self.top - self.height).max(0.0);
            for x in x0..x1.min(image.width) {
                let u = self.along(x as f32 + 0.5, py);
                // The glow around the part filled
                if filled > 0.0 {
                    let off_u = (-u).max(u - filled).max(0.0);
                    let off = off_u.hypot(off_y);
                    if off > 0.0 && off < glow {
                        image.blend(x, y, metal[3], 0.4 * gauge.max(0.3) * (1.0 - off / glow).powi(2));
                    }
                }
                if !inside_y {
                    continue;
                }
                let edge = u.min(self.width - u);
                if edge < -0.5 {
                    continue;
                }
                let cover = (edge + 0.5).clamp(0.0, 1.0);
                let border = edge < line || py < self.top + line || py > self.top + self.height - line;
                image.blend(x, y, if border { TRACK_LINE } else { TRACK }, cover * 0.92);
                if u <= filled {
                    let t = (py - self.top) / self.height;
                    let colour = mix(metal[0], metal[1], t.clamp(0.0, 1.0));
                    let fill = ((filled - u) + 0.5).clamp(0.0, 1.0) * cover;
                    image.blend(x, y, colour, fill);
                    // The tens, cut in
                    let tens = (u / self.width * 10.0).fract();
                    if u > line && !(0.012..=0.988).contains(&tens) {
                        image.blend(x, y, metal[2], fill * 0.6);
                    }
                    // The bright edge where it ends
                    if filled - u < 2.0 * line && gauge < 1.0 {
                        image.blend(x, y, [255, 255, 255], fill * 0.75);
                    }
                }
            }
        }
    }
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

/// Text in metal with its outline, and its glow apart, `height` pixels for a capital
fn metal_text(font: &Font, text: &str, height: f32, metal: [[u8; 3]; 4]) -> Art {
    // Pirata One's capitals are about two thirds of its size
    let px = height * 1.45;
    let glyphs: Vec<_> = text.chars().map(|ch| font.rasterize(ch, px)).collect();
    let pad = (height * 0.18).ceil() as i32;
    let ascent = glyphs
        .iter()
        .map(|(metrics, _)| metrics.height as i32 + metrics.ymin)
        .max()
        .unwrap_or(0);
    let descent = glyphs.iter().map(|(metrics, _)| metrics.ymin).min().unwrap_or(0);
    // A little air between the characters, as the outline takes some of it
    let tracking = height * 0.07;
    let advance: f32 = glyphs
        .iter()
        .map(|(metrics, _)| metrics.advance_width + tracking)
        .sum::<f32>()
        - tracking;
    let width = (advance.ceil() as i32 + 2 * pad).max(1) as usize;
    let height_px = (ascent - descent + 2 * pad).max(1) as usize;

    let mut mask = vec![0u8; width * height_px];
    let mut pen = pad as f32;
    for (metrics, coverage) in &glyphs {
        let left = (pen + metrics.xmin as f32).round() as i32;
        let top = pad + ascent - (metrics.height as i32 + metrics.ymin);
        for (index, value) in coverage.iter().enumerate() {
            let x = left + (index % metrics.width.max(1)) as i32;
            let y = top + (index / metrics.width.max(1)) as i32;
            if (0..width as i32).contains(&x) && (0..height_px as i32).contains(&y) {
                let cell = &mut mask[y as usize * width + x as usize];
                *cell = (*cell).max(*value);
            }
        }
        pen += metrics.advance_width + tracking;
    }

    let stroke = (height * 0.035).round().max(1.0) as usize;
    let outline = spread(&mask, width, height_px, stroke, u8::max);
    let inner = spread(&mask, width, height_px, stroke.div_ceil(2), u8::min);
    let (top, bottom) = rows_of(&mask, width);
    let mut body = Image::new(width, height_px);
    for y in 0..height_px {
        let t = (y as f32 - top as f32) / (bottom.saturating_sub(top).max(1)) as f32;
        let fill = gradient(&metal, t.clamp(0.0, 1.0));
        for x in 0..width {
            let at = y * width + x;
            let share = |value: u8| f32::from(value) / 255.0;
            body.blend(x, y, OUTLINE, share(outline[at]));
            body.blend(x, y, fill, share(mask[at]));
            // A bright rim just inside the edge, brighter at the top
            let rim = share(mask[at]) - share(inner[at]);
            if rim > 0.0 {
                body.blend(x, y, [255, 255, 255], rim * (0.55 - 0.35 * t.clamp(0.0, 1.0)));
            }
        }
    }
    let glow = glow_of(&outline, width, height_px, height, metal[3]);
    Art {
        glow,
        body,
        pad: pad as f32,
    }
}

/// A soft halo of `colour` around a shape
fn glow_of(shape: &[u8], width: usize, height: usize, size: f32, colour: [u8; 3]) -> Image {
    let grown = spread(shape, width, height, (size * 0.04).round().max(1.0) as usize, u8::max);
    let soft = blurred(&grown, width, height, (size * 0.06).round().max(1.0) as usize);
    let mut glow = Image::new(width, height);
    for (index, value) in soft.iter().enumerate() {
        if *value > 0 {
            glow.blend(index % width, index / width, colour, f32::from(*value) / 255.0 * 0.9);
        }
    }
    glow
}

/// Bright at the top, a dark band across the middle, then back to the middle colour
fn gradient(metal: &[[u8; 3]; 4], t: f32) -> [u8; 3] {
    let stops = [(0.0, metal[0]), (0.48, metal[1]), (0.52, metal[2]), (1.0, metal[1])];
    for pair in stops.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        if t <= to {
            return mix(a, b, ((t - from) / (to - from)).clamp(0.0, 1.0));
        }
    }
    metal[1]
}

/// The first and last rows with ink
fn rows_of(mask: &[u8], width: usize) -> (usize, usize) {
    let rows: Vec<usize> = mask
        .chunks(width)
        .enumerate()
        .filter(|(_, row)| row.iter().any(|value| *value > 32))
        .map(|(y, _)| y)
        .collect();
    (rows.first().copied().unwrap_or(0), rows.last().copied().unwrap_or(0))
}

/// The mask grown (`u8::max`) or shrunk (`u8::min`) by `radius` pixels, a square at a time
fn spread(mask: &[u8], width: usize, height: usize, radius: usize, pick: fn(u8, u8) -> u8) -> Vec<u8> {
    let start = if pick(0, 255) == 255 { 0 } else { 255 };
    let mut across = vec![start; mask.len()];
    for y in 0..height {
        for x in 0..width {
            let (from, to) = (x.saturating_sub(radius), (x + radius).min(width - 1));
            across[y * width + x] = mask[y * width + from..=y * width + to]
                .iter()
                .copied()
                .fold(start, pick);
        }
    }
    let mut out = vec![start; mask.len()];
    for y in 0..height {
        let (from, to) = (y.saturating_sub(radius), (y + radius).min(height - 1));
        for x in 0..width {
            out[y * width + x] = (from..=to).map(|row| across[row * width + x]).fold(start, pick);
        }
    }
    out
}

/// Three box blurs, near enough a gaussian
fn blurred(mask: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    let mut values: Vec<f32> = mask.iter().map(|value| f32::from(*value)).collect();
    for _ in 0..3 {
        values = box_blur(&values, width, height, radius, true);
        values = box_blur(&values, width, height, radius, false);
    }
    values
        .iter()
        .map(|value| value.round().clamp(0.0, 255.0) as u8)
        .collect()
}

fn box_blur(values: &[f32], width: usize, height: usize, radius: usize, rows: bool) -> Vec<f32> {
    let mut out = vec![0.0; values.len()];
    let (lines, length) = if rows { (height, width) } else { (width, height) };
    let at = |line: usize, i: usize| if rows { line * width + i } else { i * width + line };
    let span = (2 * radius + 1) as f32;
    for line in 0..lines {
        let mut sum: f32 = (0..=radius.min(length - 1)).map(|i| values[at(line, i)]).sum();
        for i in 0..length {
            out[at(line, i)] = sum / span;
            if i + radius + 1 < length {
                sum += values[at(line, i + radius + 1)];
            }
            if i >= radius {
                sum -= values[at(line, i - radius)];
            }
        }
    }
    out
}

/// The user's picture, `height` pixels high at most, with a glow of the rank's colour from its shape
fn fitted(picture: &Picture, height: f32, glow: [u8; 3]) -> Art {
    let ratio = height * 0.8 / picture.height as f32;
    let pad = (height * 0.1).ceil() as usize;
    let (inner_width, inner_height) = (
        ((picture.width as f32 * ratio).round() as usize).max(1),
        ((picture.height as f32 * ratio).round() as usize).max(1),
    );
    let (width, total_height) = (inner_width + 2 * pad, inner_height + 2 * pad);
    let mut body = Image::new(width, total_height);
    let mut shape = vec![0u8; width * total_height];
    for y in 0..inner_height {
        for x in 0..inner_width {
            let pixel = sample(picture, (x as f32 + 0.5) / ratio - 0.5, (y as f32 + 0.5) / ratio - 0.5);
            let alpha = pixel[3] / 255.0;
            let index = ((y + pad) * width + x + pad) * 4;
            for (out, value) in body.pixels[index..index + 3].iter_mut().zip(pixel) {
                *out = (value * alpha).round() as u8;
            }
            body.pixels[index + 3] = pixel[3].round() as u8;
            shape[(y + pad) * width + x + pad] = pixel[3].round() as u8;
        }
    }
    let glow = glow_of(&shape, width, total_height, height, glow);
    Art {
        glow,
        body,
        pad: pad as f32,
    }
}

/// The picture's colour between its pixels, the alpha weighing the colours
fn sample(picture: &Picture, x: f32, y: f32) -> [f32; 4] {
    let x = x.clamp(0.0, (picture.width - 1) as f32);
    let y = y.clamp(0.0, (picture.height - 1) as f32);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(picture.width - 1), (y0 + 1).min(picture.height - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let mut sum = [0.0f32; 4];
    for (px, py, weight) in [
        (x0, y0, (1.0 - fx) * (1.0 - fy)),
        (x1, y0, fx * (1.0 - fy)),
        (x0, y1, (1.0 - fx) * fy),
        (x1, y1, fx * fy),
    ] {
        let index = (py * picture.width + px) * 4;
        let alpha = f32::from(picture.rgba[index + 3]);
        for (total, value) in sum.iter_mut().zip(&picture.rgba[index..index + 3]) {
            *total += f32::from(*value) * alpha * weight;
        }
        sum[3] += alpha * weight;
    }
    let weight = sum[3];
    if weight > 0.0 {
        for channel in sum.iter_mut().take(3) {
            *channel /= weight;
        }
    }
    sum
}

/// `art` centred on (x, y), `zoom` times its size, lightened by `flash`, at `alpha`
fn place(image: &mut Image, art: &Image, (x, y): (f32, f32), zoom: f32, flash: f32, alpha: f32) {
    if alpha <= 0.0 || zoom <= 0.0 {
        return;
    }
    let (width, height) = (art.width as f32 * zoom, art.height as f32 * zoom);
    let (left, top) = (x - width / 2.0, y - height / 2.0);
    let x_range = (left.floor().max(0.0) as usize)..((left + width).ceil().min(image.width as f32).max(0.0) as usize);
    let y_range = (top.floor().max(0.0) as usize)..((top + height).ceil().min(image.height as f32).max(0.0) as usize);
    for out_y in y_range {
        let src_y = ((out_y as f32 + 0.5 - top) / zoom) as usize;
        if src_y >= art.height {
            continue;
        }
        for out_x in x_range.clone() {
            let src_x = ((out_x as f32 + 0.5 - left) / zoom) as usize;
            if src_x >= art.width {
                continue;
            }
            let from = (src_y * art.width + src_x) * 4;
            let source = &art.pixels[from..from + 4];
            let cover = f32::from(source[3]) / 255.0 * alpha;
            if cover <= 0.0 {
                continue;
            }
            let to = (out_y * image.width + out_x) * 4;
            for channel in 0..3 {
                let own = f32::from(source[channel]);
                let lit = (own + (f32::from(source[3]) - own) * flash) * alpha;
                let behind = f32::from(image.pixels[to + channel]) * (1.0 - cover);
                image.pixels[to + channel] = (lit + behind).round().min(255.0) as u8;
            }
            let behind = f32::from(image.pixels[to + 3]) * (1.0 - cover);
            image.pixels[to + 3] = (f32::from(source[3]) * alpha + behind).round().min(255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(rank: usize, now: Instant, changed: Instant) -> Shown {
        Shown {
            rank,
            gauge: 0.6,
            at: now,
            drain: 0.1,
            drains_from: now,
            changed,
            up: true,
            score: 123_450,
            gain: Gain {
                points: 350,
                at: now,
                fresh: true,
            },
        }
    }

    /// Nothing drawn reaches the window's edge, where it would be cut
    fn clear_edges(image: &Image) -> bool {
        let alpha = |x: usize, y: usize| image.pixels[(y * image.width + x) * 4 + 3];
        let (w, h) = (image.width, image.height);
        let top = (0..w).map(|x| alpha(x, 0)).max().unwrap();
        let bottom = (0..w).map(|x| alpha(x, h - 1)).max().unwrap();
        let left = (0..h).map(|y| alpha(0, y)).max().unwrap();
        let right = (0..h).map(|y| alpha(w - 1, y)).max().unwrap();
        top < 8 && bottom < 8 && left < 8 && right < 8
    }

    #[test]
    fn every_rank_coming_in_stays_inside_the_window() {
        let mut painter = Painter::new();
        let start = Instant::now();
        for rank in 0..RANKS {
            for millis in (0..=800).step_by(40) {
                let now = start + Duration::from_millis(millis);
                for scale in [1.0, 2.0] {
                    let image = painter.draw(&shown(rank, start, start), scale, now);
                    assert!(image.pixels.chunks(4).any(|pixel| pixel[3] == 255), "rank {rank}");
                    assert!(clear_edges(&image), "rank {rank} at {millis} ms, scale {scale}");
                }
            }
        }
    }

    #[test]
    fn the_gauge_empties_after_the_grace() {
        let now = Instant::now();
        let shown = Shown {
            gauge: 0.8,
            drain: 0.2,
            drains_from: now + Duration::from_secs(1),
            ..shown(2, now, now)
        };
        assert_eq!(gauge_now(&shown, now + Duration::from_millis(500)), 0.8);
        assert!((gauge_now(&shown, now + Duration::from_secs(2)) - 0.6).abs() < 1e-4);
    }

    #[test]
    fn the_demo_climbs_every_rank_then_ends() {
        let start = Instant::now();
        let ranks: Vec<usize> = (0..RANKS as u32)
            .map(|step| {
                demo(start, start + DEMO_STEP * step + Duration::from_millis(10))
                    .unwrap()
                    .rank
            })
            .collect();
        assert_eq!(ranks, (0..RANKS).collect::<Vec<_>>());
        assert!(demo(start, start + demo_length()).is_none());
    }
}
