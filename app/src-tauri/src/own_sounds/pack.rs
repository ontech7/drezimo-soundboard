//! A pack of sounds to share: a zip file, .drezimo-sounds, with each sound's whole recording, so it can be cut again,
//! its picture, and pack.json with their names, cuts and colours. The files go in as they are: WAV and PNG hardly
//! shrink.

use super::audio::{self, Cut};
use super::recorder;
use super::{Origin, OwnSound, OwnSoundsState};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;
use tauri::{AppHandle, Manager};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const EXTENSION: &str = "drezimo-sounds";
const MANIFEST: &str = "pack.json";
const VERSION: u32 = 1;
const MAX_SOUNDS: usize = 500;
/// A recording of five minutes, with room to spare: a file bigger than that is not one of ours
const MAX_FILE: u64 = 120_000_000;

// Why a pack cannot be opened, as the window words them
pub const NOT_A_PACK: &str = "notAPack";
pub const NEWER: &str = "newer";
pub const TOO_BIG: &str = "tooBig";
/// A pack read at once: a hundred long recordings, with room to spare
pub const MAX_PACK: u64 = 1_500_000_000;

#[derive(Debug, Deserialize, Serialize)]
struct Manifest {
    version: u32,
    sounds: Vec<Entry>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    file: String,
    name: String,
    cut: Cut,
    #[serde(default)]
    colour: Option<[u8; 3]>,
    #[serde(default)]
    picture: Option<String>,
}

/// A pack read, until imported
pub struct Pack {
    sounds: Vec<Packed>,
}

struct Packed {
    name: String,
    cut: Cut,
    colour: Option<[u8; 3]>,
    wav: Vec<u8>,
    png: Option<Vec<u8>>,
}

/// What the window shows of a pack before it is imported
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub names: Vec<String>,
    /// Those already among the user's sounds, by name and length: left out
    pub already: Vec<String>,
}

pub fn write(app: &AppHandle, ids: &[String], path: &Path) -> Result<usize, String> {
    let state = app.state::<OwnSoundsState>();
    let sounds: Vec<OwnSound> = ids.iter().filter_map(|id| state.get(id)).collect();
    if sounds.is_empty() {
        return Err("no sounds".into());
    }
    let written = path.with_extension(format!("{EXTENSION}.new"));
    // A pack half written goes
    write_to(app, &sounds, &written)
        .and_then(|()| fs::rename(&written, path).map_err(|error| crate::errors::in_english(&error)))
        .inspect_err(|_| {
            let _ = fs::remove_file(&written);
        })?;
    Ok(sounds.len())
}

fn write_to(app: &AppHandle, sounds: &[OwnSound], written: &Path) -> Result<(), String> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(true);
    let file = fs::File::create(written).map_err(|error| crate::errors::in_english(&error))?;
    let mut zip = ZipWriter::new(file);
    let mut entries = Vec::new();
    for (index, sound) in sounds.iter().enumerate() {
        let wav_path = super::file(app, Some(&sound.id))?;
        let wav = fs::read(&wav_path).map_err(|error| crate::errors::in_english(&error))?;
        let name = format!("{}.wav", index + 1);
        zip.start_file(&name, options).map_err(|error| error.to_string())?;
        zip.write_all(&wav).map_err(|error| crate::errors::in_english(&error))?;
        let picture = match sound
            .picture
            .as_ref()
            .and(fs::read(wav_path.with_extension("png")).ok())
        {
            Some(png) => {
                let picture = format!("{}.png", index + 1);
                zip.start_file(&picture, options).map_err(|error| error.to_string())?;
                zip.write_all(&png).map_err(|error| crate::errors::in_english(&error))?;
                Some(picture)
            }
            None => None,
        };
        entries.push(Entry {
            file: name,
            name: sound.name.clone(),
            cut: sound.cut,
            colour: sound.colour,
            picture,
        });
    }
    let manifest = Manifest {
        version: VERSION,
        sounds: entries,
    };
    zip.start_file(MANIFEST, options).map_err(|error| error.to_string())?;
    let text = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
    zip.write_all(&text)
        .map_err(|error| crate::errors::in_english(&error))?;
    zip.finish().map_err(|error| error.to_string())?;
    Ok(())
}

pub fn read(bytes: Vec<u8>) -> Result<Pack, &'static str> {
    // Nothing read out of it can add up to more than the pack itself: its files go in as they are
    let mut room = bytes.len() as u64;
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| NOT_A_PACK)?;
    let mut used = HashSet::new();
    let manifest = take(&mut zip, MANIFEST, &mut room, &mut used).ok_or(NOT_A_PACK)?;
    let manifest: Manifest = serde_json::from_slice(&manifest).map_err(|_| NOT_A_PACK)?;
    if manifest.version > VERSION {
        return Err(NEWER);
    }
    let longest = recorder::MAX_LENGTH.as_secs_f32() + 1.0;
    let mut sounds = Vec::new();
    for entry in manifest.sounds.into_iter().take(MAX_SOUNDS) {
        // A sound whose recording is missing, damaged or too long is left out, not the pack
        let Some(wav) = take(&mut zip, &entry.file, &mut room, &mut used)
            .filter(|wav| audio::read_wav(wav).is_ok_and(|frames| audio::seconds(&frames) <= longest))
        else {
            continue;
        };
        let png = entry
            .picture
            .as_deref()
            .and_then(|picture| take(&mut zip, picture, &mut room, &mut used))
            .filter(|png| png.starts_with(b"\x89PNG"));
        let name: String = entry.name.trim().chars().take(super::MAX_NAME).collect();
        sounds.push(Packed {
            name: if name.is_empty() { entry.file.clone() } else { name },
            cut: entry.cut,
            colour: entry.colour,
            wav,
            png,
        });
    }
    if sounds.is_empty() {
        return Err(NOT_A_PACK);
    }
    Ok(Pack { sounds })
}

/// A file of the pack, each read once, while there is room
fn take(
    zip: &mut ZipArchive<Cursor<Vec<u8>>>,
    name: &str,
    room: &mut u64,
    used: &mut HashSet<String>,
) -> Option<Vec<u8>> {
    if !used.insert(name.to_string()) {
        return None;
    }
    let file = zip.by_name(name).ok()?;
    let size = file.size();
    if size > MAX_FILE || size > *room {
        return None;
    }
    *room -= size;
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

impl Pack {
    pub fn summary(&self, app: &AppHandle) -> Summary {
        let already = self
            .sounds
            .iter()
            .filter(|sound| already_there(app, sound))
            .map(|sound| sound.name.clone())
            .collect();
        Summary {
            names: self.sounds.iter().map(|sound| sound.name.clone()).collect(),
            already,
        }
    }

    /// Adds the sounds not there yet: their ids, the first one first
    pub fn import(self, app: &AppHandle) -> Vec<String> {
        let mut added = Vec::new();
        for sound in self.sounds.into_iter().rev() {
            if already_there(app, &sound) {
                continue;
            }
            let Ok(frames) = audio::read_wav(&sound.wav) else {
                continue;
            };
            let length = audio::seconds(&frames);
            let cut = Cut {
                start: sound.cut.start.clamp(0.0, length),
                end: sound.cut.end.clamp(0.0, length),
                ..sound.cut
            };
            // A cut that leaves nothing keeps the whole recording, to cut again
            let cut = if cut.end - cut.start < 0.05 {
                Cut {
                    start: 0.0,
                    end: length,
                    ..cut
                }
            } else {
                cut
            };
            match super::add_sound(app, &frames, sound.name, cut, Origin::Recorded) {
                Ok(id) => {
                    if sound.colour.is_some() {
                        let _ = super::set_own_sound_colour(app.clone(), id.clone(), sound.colour);
                    }
                    if let Some(png) = sound.png {
                        let _ = super::keep_picture(app, &id, &png);
                    }
                    added.push(id);
                }
                Err(error) => crate::errors::log(format!("cannot import a sound of a pack: {error}")),
            }
        }
        added.reverse();
        added
    }
}

/// A sound of the same name and length, as when a pack is opened twice
fn already_there(app: &AppHandle, packed: &Packed) -> bool {
    let length = packed.cut.end - packed.cut.start;
    app.state::<OwnSoundsState>()
        .sounds
        .lock()
        .unwrap()
        .iter()
        .any(|sound| sound.name == packed.name && ((sound.cut.end - sound.cut.start) - length).abs() < 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_a_file_is_not_a_pack() {
        assert_eq!(read(b"not a zip".to_vec()).err(), Some(NOT_A_PACK));
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("other.txt", SimpleFileOptions::default()).unwrap();
        zip.write_all(b"hello").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert_eq!(read(bytes).err(), Some(NOT_A_PACK));
    }

    #[test]
    fn reads_its_sounds_and_leaves_out_a_damaged_one() {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let wav = audio::wav(&vec![[0.25, -0.25]; 4800]);
        zip.start_file("1.wav", options).unwrap();
        zip.write_all(&wav).unwrap();
        zip.start_file("2.wav", options).unwrap();
        zip.write_all(b"RIFF broken").unwrap();
        let cut = Cut {
            start: 0.0,
            end: 0.1,
            fade: true,
            even: false,
        };
        let manifest = Manifest {
            version: VERSION,
            sounds: vec![
                Entry {
                    file: "1.wav".into(),
                    name: " Horn ".into(),
                    cut,
                    colour: Some([255, 0, 0]),
                    picture: Some("missing.png".into()),
                },
                Entry {
                    file: "2.wav".into(),
                    name: "Broken".into(),
                    cut,
                    colour: None,
                    picture: None,
                },
            ],
        };
        zip.start_file(MANIFEST, options).unwrap();
        zip.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();
        let pack = read(zip.finish().unwrap().into_inner()).unwrap();
        assert_eq!(pack.sounds.len(), 1);
        assert_eq!(pack.sounds[0].name, "Horn");
        assert_eq!(pack.sounds[0].colour, Some([255, 0, 0]));
        assert!(pack.sounds[0].png.is_none());
    }

    #[test]
    fn a_file_named_again_and_again_is_read_once() {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("1.wav", options).unwrap();
        zip.write_all(&audio::wav(&vec![[0.25, -0.25]; 4800])).unwrap();
        let entry = |name: &str| Entry {
            file: "1.wav".into(),
            name: name.into(),
            cut: Cut {
                start: 0.0,
                end: 0.1,
                fade: false,
                even: false,
            },
            colour: None,
            picture: Some("1.wav".into()),
        };
        let manifest = Manifest {
            version: VERSION,
            sounds: (0..300).map(|index| entry(&index.to_string())).collect(),
        };
        zip.start_file(MANIFEST, options).unwrap();
        zip.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();
        let pack = read(zip.finish().unwrap().into_inner()).unwrap();
        assert_eq!(pack.sounds.len(), 1);
        assert!(pack.sounds[0].png.is_none());
    }

    #[test]
    fn a_newer_pack_says_so() {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(MANIFEST, SimpleFileOptions::default()).unwrap();
        zip.write_all(br#"{"version": 99, "sounds": []}"#).unwrap();
        assert_eq!(read(zip.finish().unwrap().into_inner()).err(), Some(NEWER));
    }
}
