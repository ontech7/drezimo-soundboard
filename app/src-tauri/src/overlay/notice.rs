//! A notice for a moment in the overlay's corner, as a replay saved: an icon, a title and a line under it, as the
//! approved mockup draws it.

use super::draw::{BACKGROUND, BACKGROUND_ALPHA, Image, MUTED, PANEL_RADIUS, Rect, TEXT};
use super::text::{Face, TextStyle};

// Sizes in points, multiplied by the screen's scale
const WIDTH: f32 = 330.0;
const HEIGHT: f32 = 62.0;
const PADDING: f32 = 14.0;
const ICON: f32 = 34.0;
const ICON_RADIUS: f32 = 9.0;
const GAP: f32 = 12.0;
const TITLE_SIZE: f32 = 14.0;
const TEXT_SIZE: f32 = 12.5;
const LINE: f32 = 18.0;

const RED: [u8; 3] = [255, 95, 109];
const RED_FILL: [u8; 3] = [42, 20, 22];
const GREY_FILL: [u8; 3] = [31, 31, 37];
const BORDER: [u8; 3] = [58, 58, 66];

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub icon: NoticeIcon,
    pub title: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeIcon {
    Replay,
    /// Nothing was saved
    ReplayOff,
}

/// The notice's size in pixels, on a screen of `scale`.
pub fn size(scale: f32) -> (usize, usize) {
    ((WIDTH * scale).round() as usize, (HEIGHT * scale).round() as usize)
}

pub struct NoticePainter {
    medium: Face,
    semibold: Face,
}

impl NoticePainter {
    pub fn new() -> Self {
        Self {
            medium: Face::medium(),
            semibold: Face::semibold(),
        }
    }

    pub fn draw(&mut self, notice: &Notice, scale: f32) -> Image {
        let (width, height) = size(scale);
        let mut image = Image::new(width, height);
        let panel = Rect {
            x: 0.0,
            y: 0.0,
            width: width as f32,
            height: height as f32,
        };
        image.fill_rounded_rect(panel, PANEL_RADIUS * scale, BACKGROUND, BACKGROUND_ALPHA);
        image.stroke_rounded_rect(panel, PANEL_RADIUS * scale, scale.round(), BORDER, 1.0);

        let saved = notice.icon == NoticeIcon::Replay;
        let icon = Rect {
            x: (PADDING * scale).round(),
            y: ((HEIGHT - ICON) / 2.0 * scale).round(),
            width: (ICON * scale).round(),
            height: (ICON * scale).round(),
        };
        image.fill_rounded_rect(icon, ICON_RADIUS * scale, if saved { RED_FILL } else { GREY_FILL }, 1.0);
        // A recording's dot, or an empty ring when nothing was saved
        let dot = 12.0 * scale;
        let centre = Rect {
            x: icon.x + (icon.width - dot) / 2.0,
            y: icon.y + (icon.height - dot) / 2.0,
            width: dot,
            height: dot,
        };
        if saved {
            image.fill_rounded_rect(centre, dot / 2.0, RED, 1.0);
        } else {
            image.stroke_rounded_rect(centre, dot / 2.0, (2.0 * scale).round(), MUTED, 1.0);
        }

        let left = icon.x + icon.width + GAP * scale;
        let room = width as f32 - left - PADDING * scale;
        let top = (height as f32 - 2.0 * LINE * scale) / 2.0;
        let title_size = TITLE_SIZE * scale;
        let title = self
            .semibold
            .fit(&self.semibold.printable(&notice.title), title_size, room);
        let baseline = self.semibold.baseline(title_size, LINE * scale);
        let style = TextStyle {
            px: title_size,
            color: TEXT,
            alpha: 1.0,
        };
        self.semibold.draw(&mut image, &title, left, top + baseline, style);

        let text_size = TEXT_SIZE * scale;
        let text = self.medium.fit(&self.medium.printable(&notice.text), text_size, room);
        let baseline = self.medium.baseline(text_size, LINE * scale);
        let style = TextStyle {
            px: text_size,
            color: MUTED,
            alpha: 1.0,
        };
        self.medium
            .draw(&mut image, &text, left, top + LINE * scale + baseline, style);
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_a_panel_with_a_red_dot() {
        let notice = Notice {
            icon: NoticeIcon::Replay,
            title: "Replay saved · 24.6s".into(),
            text: "In Sounds, ready to cut".into(),
        };
        let image = NoticePainter::new().draw(&notice, 1.0);
        assert_eq!((image.width, image.height), size(1.0));
        let centre = (PADDING + ICON / 2.0) as usize;
        let pixel = image.pixel(centre, (HEIGHT / 2.0) as usize);
        assert!(pixel[0] > 200 && pixel[1] < 140, "{pixel:?}");
    }
}
