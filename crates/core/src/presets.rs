//! Built-in and user presets (portable JSON files).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::fsutil::atomic_write_default;
use crate::options::{DownloadOptions, FormatMode, SubtitleOptions};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub builtin: bool,
    pub options: DownloadOptions,
}

impl Preset {
    pub fn builtin(
        id: &str,
        name: &str,
        description: &str,
        mut configure: impl FnMut(&mut DownloadOptions),
    ) -> Self {
        let mut options = DownloadOptions::default();
        configure(&mut options);
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            builtin: true,
            options,
        }
    }
}

pub fn builtin_presets() -> Vec<Preset> {
    vec![
        Preset::builtin(
            "best-video",
            "Best video",
            "Highest-quality video plus audio, merged to MKV.",
            |o| {
                o.format.mode = FormatMode::Simple;
                o.format.simple_selector = "bestvideo*+bestaudio/best".into();
                o.format.merge_output_format = "mkv".into();
                o.subtitles.embed_metadata = true;
                o.subtitles.embed_chapters = true;
            },
        ),
        Preset::builtin(
            "1080p-mp4",
            "1080p MP4",
            "Up to 1080p, merged to a broadly compatible MP4.",
            |o| {
                o.format.mode = FormatMode::Simple;
                o.format.simple_selector =
                    "bestvideo[height<=1080]+bestaudio/best[height<=1080]".into();
                o.format.merge_output_format = "mp4".into();
            },
        ),
        Preset::builtin(
            "audio-mp3",
            "Audio MP3",
            "Extract audio as high-quality MP3.",
            |o| {
                o.postprocess.extract_audio = true;
                o.postprocess.audio_format = "mp3".into();
                o.postprocess.audio_quality = "0".into();
            },
        ),
        Preset::builtin(
            "audio-m4a",
            "Audio M4A with cover art",
            "Extract M4A audio, embed cover art and metadata.",
            |o| {
                o.postprocess.extract_audio = true;
                o.postprocess.audio_format = "m4a".into();
                o.postprocess.audio_quality = "0".into();
                o.subtitles.write_thumbnail = true;
                o.subtitles.convert_thumbnails = "jpg".into();
                o.subtitles.embed_thumbnail = true;
                o.subtitles.embed_metadata = true;
            },
        ),
        Preset::builtin(
            "archive-metadata",
            "Archive with metadata",
            "Organised folder per uploader, metadata, chapters and thumbnails.",
            |o| {
                o.output.template =
                    "%(uploader)s/%(upload_date>%Y-%m-%d)s - %(title)s [%(id)s].%(ext)s".into();
                o.output.write_info_json = true;
                o.output.write_description = true;
                o.subtitles.write_thumbnail = true;
                o.subtitles.embed_metadata = true;
                o.subtitles.embed_chapters = true;
                o.subtitles.embed_thumbnail = true;
            },
        ),
        Preset::builtin(
            "subtitles-only",
            "Subtitles only",
            "Download manual and automatic subtitles without media.",
            |o| {
                o.skip_download = true;
                o.subtitles = SubtitleOptions {
                    write_subs: true,
                    write_auto_subs: true,
                    languages: "en".into(),
                    convert_to: "srt".into(),
                    ..SubtitleOptions::default()
                };
            },
        ),
    ]
}

/// Persistent store for user presets. Built-ins are compiled in; user presets
/// live as individual JSON files so they can be copied or version-controlled.
#[derive(Debug, Clone)]
pub struct PresetStore {
    dir: PathBuf,
}

impl PresetStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn list(&self) -> Vec<Preset> {
        let mut presets = builtin_presets();
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Ok(mut preset) = serde_json::from_slice::<Preset>(&bytes) {
                        preset.builtin = false;
                        if preset.id.is_empty() {
                            preset.id = path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("preset")
                                .to_string();
                        }
                        // User presets override built-ins with the same id.
                        presets.retain(|p| p.id != preset.id);
                        presets.push(preset);
                    }
                }
            }
        }
        presets
    }

    pub fn get(&self, id: &str) -> Option<Preset> {
        self.list().into_iter().find(|p| p.id == id)
    }

    pub fn save(&self, mut preset: Preset) -> Result<Preset> {
        if preset.id.trim().is_empty() {
            preset.id = uuid::Uuid::new_v4().to_string();
        }
        if preset.name.trim().is_empty() {
            preset.name = "Untitled preset".into();
        }
        preset.builtin = false;
        crate::paths::ensure_private_dir(&self.dir)?;
        let path = self.dir.join(format!("{}.json", safe_file_id(&preset.id)));
        let bytes = serde_json::to_vec_pretty(&preset)?;
        atomic_write_default(&path, &bytes)?;
        Ok(preset)
    }

    pub fn delete(&self, id: &str) -> Result<bool> {
        let path = self.dir.join(format!("{}.json", safe_file_id(id)));
        if path.exists() {
            std::fs::remove_file(path)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Export all user presets (built-ins excluded) to one JSON document.
    pub fn export(&self, path: &Path) -> Result<()> {
        let user: Vec<Preset> = self.list().into_iter().filter(|p| !p.builtin).collect();
        let bytes = serde_json::to_vec_pretty(&user)?;
        atomic_write_default(path, &bytes)?;
        Ok(())
    }

    /// Import presets from a JSON document produced by [`PresetStore::export`].
    /// Also accepts a single preset object.
    pub fn import(&self, path: &Path) -> Result<Vec<Preset>> {
        let bytes = std::fs::read(path)?;
        let mut presets: Vec<Preset> = match serde_json::from_slice::<Vec<Preset>>(&bytes) {
            Ok(list) => list,
            Err(_) => vec![serde_json::from_slice::<Preset>(&bytes)?],
        };
        let mut saved = Vec::new();
        for mut preset in presets.drain(..) {
            preset.builtin = false;
            if preset.id.trim().is_empty() {
                preset.id = uuid::Uuid::new_v4().to_string();
            }
            saved.push(self.save(preset)?);
        }
        Ok(saved)
    }
}

fn safe_file_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_are_present_and_unique() {
        let builtins = builtin_presets();
        assert_eq!(builtins.len(), 6);
        let mut ids: Vec<&str> = builtins.iter().map(|p| p.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 6);
        assert!(builtins.iter().any(|p| p.id == "subtitles-only"));
    }

    #[test]
    fn save_list_delete_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::new(dir.path());
        let mut preset = builtin_presets().remove(0);
        preset.id = "custom".into();
        preset.name = "Custom".into();
        preset.builtin = false;
        store.save(preset).unwrap();
        let listed = store.list();
        assert!(listed.iter().any(|p| p.id == "custom"));
        assert_eq!(store.get("custom").unwrap().name, "Custom");
        assert!(store.delete("custom").unwrap());
        assert!(store.get("custom").is_none());
    }

    #[test]
    fn export_import_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::new(dir.path());
        let mut preset = builtin_presets().remove(1);
        preset.id = "exported".into();
        preset.name = "Exported".into();
        store.save(preset).unwrap();
        let export_path = dir.path().join("presets.json");
        store.export(&export_path).unwrap();
        let store2 = PresetStore::new(dir.path().join("other"));
        let imported = store2.import(&export_path).unwrap();
        assert_eq!(imported.len(), 1);
        assert!(store2.get("exported").is_some());
    }
}
