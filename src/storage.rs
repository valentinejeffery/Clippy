use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PersonalityMode {
    #[default]
    Classic,
    Helpful,
    Sassy,
}

impl PersonalityMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic '97",
            Self::Helpful => "Helpful",
            Self::Sassy => "Sassy",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: u64,
    pub text: String,
    pub done: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReminderItem {
    pub id: u64,
    pub label: String,
    pub fire_at_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub notes: Vec<NoteItem>,
    pub scratchpad: String,
    pub reminders: Vec<ReminderItem>,
    pub personality: PersonalityMode,
    pub watch_windows: bool,
    pub watch_clipboard: bool,
    pub sound_enabled: bool,
    pub break_nudges_enabled: bool,
    pub next_id: u64,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
            scratchpad: String::new(),
            reminders: Vec::new(),
            personality: PersonalityMode::Classic,
            watch_windows: true,
            watch_clipboard: true,
            sound_enabled: true,
            break_nudges_enabled: true,
            next_id: 1,
        }
    }
}

impl AppState {
    pub fn state_path() -> Option<PathBuf> {
        ProjectDirs::from("", "personal", "personal-clippy")
            .map(|dirs| dirs.config_dir().join("state.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::state_path() else {
            return Self::default();
        };
        let Ok(contents) = fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&contents).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::state_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        id
    }
}
