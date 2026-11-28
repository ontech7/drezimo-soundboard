//! The pictures the user chose for the style meter's ranks, in the app's folder: each as raw RGBA for the overlay, and
//! as the PNG the window made of it, for its own preview. The window trims and cleans them before (src/stylePictures.ts).

use crate::overlay::style::Picture;
use crate::style::RANKS;
use base64::prelude::{BASE64_STANDARD, Engine};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// The window makes them no bigger than this
pub const MAX_SIDE: usize = 600;
const PNG_PREFIX: &str = "data:image/png;base64,";

fn folder(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("style"))
}

fn raw_path(app: &AppHandle, rank: usize) -> Option<PathBuf> {
    Some(folder(app)?.join(format!("rank-{rank}.rgba")))
}

fn png_path(app: &AppHandle, rank: usize) -> Option<PathBuf> {
    Some(folder(app)?.join(format!("rank-{rank}.png")))
}

/// A picture as the window sends it: `rgba` and `png` in base64, the PNG as a data URL
pub fn save(app: &AppHandle, rank: usize, width: usize, height: usize, rgba: &str, png: &str) -> Result<(), String> {
    if rank >= RANKS || width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err("not a picture for a rank".into());
    }
    let pixels = BASE64_STANDARD.decode(rgba).map_err(|error| error.to_string())?;
    if pixels.len() != width * height * 4 {
        return Err("the picture's size does not match its pixels".into());
    }
    let png = png
        .strip_prefix(PNG_PREFIX)
        .and_then(|data| BASE64_STANDARD.decode(data).ok())
        .ok_or("not a PNG")?;
    let folder = folder(app).ok_or("no config folder")?;
    fs::create_dir_all(&folder).map_err(|error| crate::errors::in_english(&error))?;
    let mut raw = Vec::with_capacity(8 + pixels.len());
    raw.extend_from_slice(&(width as u32).to_le_bytes());
    raw.extend_from_slice(&(height as u32).to_le_bytes());
    raw.extend_from_slice(&pixels);
    let raw_file = raw_path(app, rank).ok_or("no config folder")?;
    let png_file = png_path(app, rank).ok_or("no config folder")?;
    fs::write(raw_file, raw).map_err(|error| crate::errors::in_english(&error))?;
    fs::write(png_file, png).map_err(|error| crate::errors::in_english(&error))
}

pub fn clear(app: &AppHandle, rank: usize) {
    for path in [raw_path(app, rank), png_path(app, rank)].into_iter().flatten() {
        let _ = fs::remove_file(path);
    }
}

/// Each rank's picture, for the overlay
pub fn load(app: &AppHandle) -> Vec<Option<Picture>> {
    (0..RANKS)
        .map(|rank| {
            let raw = fs::read(raw_path(app, rank)?).ok()?;
            read(&raw)
        })
        .collect()
}

fn read(raw: &[u8]) -> Option<Picture> {
    let width = u32::from_le_bytes(raw.get(0..4)?.try_into().ok()?) as usize;
    let height = u32::from_le_bytes(raw.get(4..8)?.try_into().ok()?) as usize;
    let rgba = raw.get(8..)?.to_vec();
    let fits = width > 0 && height > 0 && width <= MAX_SIDE && height <= MAX_SIDE;
    (fits && rgba.len() == width * height * 4).then_some(Picture { width, height, rgba })
}

/// Each rank's picture as a data URL, for the window
pub fn previews(app: &AppHandle) -> Vec<Option<String>> {
    (0..RANKS)
        .map(|rank| {
            let png = fs::read(png_path(app, rank)?).ok()?;
            Some(format!("{PNG_PREFIX}{}", BASE64_STANDARD.encode(png)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_only_a_whole_picture() {
        let mut raw = Vec::new();
        raw.extend_from_slice(&2u32.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let picture = read(&raw).unwrap();
        assert_eq!((picture.width, picture.height, picture.rgba.len()), (2, 1, 8));
        assert!(read(&raw[..raw.len() - 1]).is_none());
    }
}
