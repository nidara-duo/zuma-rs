//! Настройки, рекорды, прогресс и незаконченная партия.
//! Всё лежит в папке пользователя (`%APPDATA%`), а не рядом с игрой.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use zuma_sim::{Board, Session};

pub const TABLE_SIZE: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub music: f32,
    pub sound: f32,
    pub fullscreen: bool,
    pub snow: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { music: 0.6, sound: 0.8, fullscreen: true, snow: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub score: u32,
    pub date: String,
    /// Докуда дошли: «уровень 7», «ранг 3» и т. п.
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub player: String,
    pub options: Options,
    pub greeted: bool,
    /// Таблицы рекордов; ключи см. в `Play::table_key`.
    pub tables: BTreeMap<String, Vec<Entry>>,
    /// Лучшее время прохождения в секундах.
    pub times: BTreeMap<String, u32>,
    /// Лучший счёт за отдельный уровень кампании.
    pub level_best: BTreeMap<String, u32>,
    /// Сколько уровней открыто в каждой кампании.
    pub unlocked: BTreeMap<String, usize>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            player: "Мама".into(),
            options: Options::default(),
            greeted: false,
            tables: BTreeMap::new(),
            times: BTreeMap::new(),
            level_best: BTreeMap::new(),
            unlocked: BTreeMap::new(),
        }
    }
}

impl Profile {
    pub fn best(&self, table: &str) -> u32 {
        self.tables.get(table).and_then(|t| t.first()).map_or(0, |e| e.score)
    }

    /// Вносит результат в таблицу. Возвращает место (с нуля), если попал.
    pub fn add_score(&mut self, table: &str, score: u32, date: String, note: String) -> Option<usize> {
        if score == 0 {
            return None;
        }
        let list = self.tables.entry(table.to_owned()).or_default();
        let place = list.partition_point(|e| e.score >= score);
        if place >= TABLE_SIZE {
            return None;
        }
        list.insert(place, Entry { name: self.player.clone(), score, date, note });
        list.truncate(TABLE_SIZE);
        Some(place)
    }

    /// Возвращает `true`, если время стало лучшим.
    pub fn add_time(&mut self, key: &str, seconds: u32) -> bool {
        let best = self.times.entry(key.to_owned()).or_insert(u32::MAX);
        let better = seconds < *best;
        *best = seconds.min(*best);
        better
    }

    pub fn add_level_score(&mut self, map: &str, score: u32) {
        let best = self.level_best.entry(map.to_owned()).or_default();
        *best = score.max(*best);
    }

    pub fn unlocked(&self, campaign: &str) -> usize {
        self.unlocked.get(campaign).copied().unwrap_or(1).max(1)
    }

    pub fn unlock(&mut self, campaign: &str, count: usize) {
        let slot = self.unlocked.entry(campaign.to_owned()).or_insert(1);
        *slot = count.max(*slot);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CampaignId {
    NewYear,
    Classic,
}

impl CampaignId {
    pub fn key(self) -> &'static str {
        match self {
            Self::NewYear => "newyear",
            Self::Classic => "classic",
        }
    }
}

/// Во что сейчас играем.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Play {
    Campaign { id: CampaignId, index: usize },
    Practice { map: String, rank: usize },
    Survival { map: String, rank: usize },
}

impl Play {
    /// Ключ таблицы рекордов.
    pub fn table_key(&self) -> String {
        match self {
            Self::Campaign { id, .. } => id.key().into(),
            Self::Practice { map, rank } => format!("practice/{map}/{rank}"),
            Self::Survival { map, .. } => format!("survival/{map}"),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SavedGame {
    pub play: Play,
    pub session: Session,
    pub board: Board,
}

pub struct Storage {
    dir: Option<PathBuf>,
}

impl Storage {
    pub fn open(custom: Option<PathBuf>) -> Self {
        let dir = custom.or_else(|| {
            directories::ProjectDirs::from("", "", "NewYearZuma").map(|d| d.data_dir().to_owned())
        });
        if let Some(dir) = &dir
            && let Err(e) = fs::create_dir_all(dir)
        {
            eprintln!("не удалось создать {}: {e}", dir.display());
        }
        Self { dir }
    }

    pub fn path(&self, name: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(name))
    }

    fn load<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let path = self.path(name)?;
        let text = fs::read_to_string(&path).ok()?;
        match serde_json::from_str(&text) {
            Ok(v) => Some(v),
            Err(e) => {
                // Повреждённый файл не затираем: рекорды можно будет спасти.
                eprintln!("{}: {e}", path.display());
                let _ = fs::rename(&path, path.with_extension("broken.json"));
                None
            }
        }
    }

    fn store<T: Serialize>(&self, name: &str, value: &T) {
        let Some(path) = self.path(name) else { return };
        if let Err(e) = write_atomically(&path, value) {
            eprintln!("{}: {e}", path.display());
        }
    }

    pub fn load_profile(&self) -> Profile {
        self.load("profile.json").unwrap_or_default()
    }

    pub fn store_profile(&self, profile: &Profile) {
        self.store("profile.json", profile);
    }

    pub fn load_game(&self) -> Option<SavedGame> {
        self.load("game.json")
    }

    pub fn store_game(&self, game: &SavedGame) {
        self.store("game.json", game);
    }

    pub fn forget_game(&self) {
        if let Some(path) = self.path("game.json") {
            let _ = fs::remove_file(path);
        }
    }
}

/// Пишет во временный файл и переименовывает: при сбое питания
/// останется либо старая версия, либо новая.
fn write_atomically<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(value)?)?;
    fs::rename(&tmp, path)
}

pub fn today() -> String {
    chrono::Local::now().format("%d.%m.%Y").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_keeps_ten_best_in_order() {
        let mut p = Profile::default();
        assert_eq!(p.add_score("t", 0, String::new(), String::new()), None);
        for s in [50, 10, 90, 30, 70, 20, 80, 40, 60, 100] {
            assert!(p.add_score("t", s, String::new(), String::new()).is_some());
        }
        assert_eq!(p.best("t"), 100);
        assert_eq!(p.add_score("t", 5, String::new(), String::new()), None);
        assert_eq!(p.add_score("t", 95, String::new(), String::new()), Some(1));
        let scores: Vec<u32> = p.tables["t"].iter().map(|e| e.score).collect();
        assert_eq!(scores, [100, 95, 90, 80, 70, 60, 50, 40, 30, 20]);
        assert_eq!(p.tables["t"][0].name, "Мама");
    }

    #[test]
    fn equal_score_goes_below_the_earlier_one() {
        let mut p = Profile::default();
        p.add_score("t", 100, "раньше".into(), String::new());
        assert_eq!(p.add_score("t", 100, "позже".into(), String::new()), Some(1));
    }

    #[test]
    fn times_and_unlocks_only_improve() {
        let mut p = Profile::default();
        assert!(p.add_time("m", 60));
        assert!(!p.add_time("m", 70));
        assert!(p.add_time("m", 50));
        assert_eq!(p.unlocked("newyear"), 1);
        p.unlock("newyear", 5);
        p.unlock("newyear", 3);
        assert_eq!(p.unlocked("newyear"), 5);
    }

    #[test]
    fn storage_roundtrip_and_broken_file_is_kept() {
        let dir = std::env::temp_dir().join(format!("zuma-save-test-{}", std::process::id()));
        let storage = Storage::open(Some(dir.clone()));
        let mut p = Profile::default();
        p.add_score("newyear", 777, "31.12.2026".into(), "уровень 3".into());
        storage.store_profile(&p);
        assert_eq!(storage.load_profile().best("newyear"), 777);

        fs::write(dir.join("profile.json"), "{сломано").unwrap();
        assert_eq!(storage.load_profile().best("newyear"), 0);
        assert!(dir.join("profile.broken.json").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
