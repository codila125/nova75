//! What was last applied to the keyboard through this library, including what can't be read back
//! (macros, the Fn layer, the screen).
//!
//! Stored as JSON at `$NOVA75_STATE`, or `~/.config/nova75/state.json` by default. Each section
//! records when it was updated. The format is the same as the earlier Python version's.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use jiff::ZonedDateTime;
use jiff::civil::DateTime;
use serde::{Deserialize, Serialize};

use crate::{EffectConfig, Level, Result, Rgb, Settings};

/// A value and when it was applied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stamped<T> {
    /// The applied value.
    pub value: T,
    /// Local time it was applied.
    pub updated_at: DateTime,
}

impl<T> Stamped<T> {
    /// Pair a value with the time it was applied.
    pub const fn new(value: T, updated_at: DateTime) -> Self {
        Self { value, updated_at }
    }
}

/// The current backlight setup.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Lighting {
    /// A built-in effect.
    Effect(EffectConfig),
    /// Per-key colours.
    #[serde(rename = "perkey")]
    PerKey {
        /// Brightness 0–5.
        brightness: Level,
        /// Colour per light index.
        colors: BTreeMap<u8, Rgb>,
    },
}

/// The screen's last upload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    /// Number of frames.
    pub frames: usize,
    /// Where the image came from.
    pub source: String,
}

/// Everything recorded so far. Missing sections were never applied through this library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Snapshot {
    /// Backlight.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lighting: Option<Stamped<Lighting>>,
    /// Normal-layer remaps: key name → action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remap: Option<Stamped<BTreeMap<String, String>>>,
    /// Fn-layer remaps: key name → action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remap_fn: Option<Stamped<BTreeMap<String, String>>>,
    /// Stored macros, as step strings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub macros: Option<Stamped<Vec<Vec<String>>>>,
    /// Function settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Stamped<Settings>>,
    /// Screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<Stamped<Screen>>,
}

/// A [`Snapshot`] plus where it's saved.
#[derive(Clone, Debug, Default)]
pub struct State {
    path: Option<PathBuf>,
    snapshot: Snapshot,
}

impl State {
    /// The default file: `$NOVA75_STATE`, else `~/.config/nova75/state.json`.
    #[must_use]
    pub fn default_path() -> Option<PathBuf> {
        std::env::var_os("NOVA75_STATE")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|h| h.join(".config/nova75/state.json")))
    }

    /// Keep state in memory only.
    #[must_use]
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// Load from `path`. A missing or unreadable file starts empty (it's only a record).
    #[must_use]
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let snapshot =
            fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Self { path: Some(path), snapshot }
    }

    /// Load from [`default_path`](Self::default_path), or in memory if there's no home directory.
    #[must_use]
    pub fn load_default() -> Self {
        Self::default_path().map_or_else(Self::in_memory, Self::load)
    }

    /// Where this state is saved, if anywhere.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The recorded settings.
    #[must_use]
    pub const fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Record a change and save.
    ///
    /// # Errors
    /// The file couldn't be written.
    pub fn update(&mut self, f: impl FnOnce(&mut Snapshot, DateTime)) -> Result<()> {
        let now = ZonedDateTime::now().datetime();
        let now = now.with().subsec_nanosecond(0).build().unwrap_or(now);
        f(&mut self.snapshot, now);
        self.save()
    }

    fn save(&self) -> Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&self.snapshot)?)?;
        fs::rename(tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_python_era_file() {
        let json = r#"{
         "settings": {"value": {"sleep": "5m", "response": 2, "fn_switch": false, "block_win": false,
                      "block_alt_f4": false, "block_alt_tab": false}, "updated_at": "2026-12-13T01:50:49"},
         "lighting": {"value": {"type": "effect", "mode": "rolling", "color": [255, 255, 255], "rainbow": true,
                      "brightness": 5, "speed": 3, "direction": 0}, "updated_at": "2026-12-13T01:50:52"}
        }"#;
        let snap: Snapshot = serde_json::from_str(json).unwrap();
        assert_eq!(snap.settings.unwrap().value, Settings::default());
        assert_eq!(snap.lighting.unwrap().value, Lighting::Effect(EffectConfig::default()));
    }

    #[test]
    fn saves_and_reloads() {
        let dir = std::env::temp_dir().join(format!("nova75-state-test-{}", std::process::id()));
        let path = dir.join("state.json");
        let mut st = State::load(&path);
        st.update(|s, at| s.settings = Some(Stamped::new(Settings::default(), at))).unwrap();
        assert_eq!(State::load(&path).snapshot().settings.as_ref().unwrap().value, Settings::default());
        fs::remove_dir_all(dir).unwrap();
    }
}
