//! Поиск папок с ресурсами, загрузка картинок, звуков и карт.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

use image::RgbaImage;
use kira::sound::static_sound::StaticSoundData;
use macroquad::prelude::{FilterMode, Texture2D, Vec2, vec2};
use zuma_formats::{CurvePath, LevelGraphics, LevelsFile, Settings};
use zuma_sim::{BoardDef, GameMode};

use crate::save::{CampaignId, Play};

/// Порядок миниатюр `thumb (N).jpg` в наборе из Zuma Deluxe. Его можно подключить
/// через `--assets-dir`; сама игра по умолчанию берёт «Храм лягушки».
const THUMBS: [&str; 18] = [
    "spiral", "claw", "riverbed", "targetglyph", "turnaround", "longrange", "tiltspiral",
    "underover", "warshak", "loopy", "groovefest", "spaceinvaders", "triangle", "coaster",
    "squaresville", "tunnellevel", "overunder", "inversespiral",
];

const RUSSIAN_NAMES: [(&str, &str); 22] = [
    ("spiral", "Спираль рока"),
    ("claw", "Коготь скопы"),
    ("riverbed", "Мозаика речного дна"),
    ("targetglyph", "Дыхание Ээкатля"),
    ("blackswirley", "Тёмный вихрь"),
    ("turnaround", "Разворот"),
    ("longrange", "Дальний бой"),
    ("tiltspiral", "Атака спиралей"),
    ("underover", "Оползень"),
    ("warshak", "Пятно Роршаха"),
    ("loopy", "Пасть Сентеотля"),
    ("snakepit", "Змеиная яма"),
    ("groovefest", "Сад песка"),
    ("spaceinvaders", "Логово змеи"),
    ("triangle", "Посадочная площадка"),
    ("coaster", "Алтарь Тлалока"),
    ("squaresville", "Кодекс миштеков"),
    ("tunnellevel", "Храм Кетцалькоатля"),
    ("serpents", "Зеркальный змей"),
    ("overunder", "Камень Солнца"),
    ("inversespiral", "Исход Зумы"),
    ("space", "Космос"),
];

pub const RANKS: [&str; 4] = ["Кролик", "Орёл", "Ягуар", "Бог Солнца"];
/// Сколько ступеней сложности приходится на один ранг.
pub const LEVELS_PER_RANK: usize = 7;

pub struct Dirs {
    pub content: PathBuf,
    pub newyear: PathBuf,
    pub music: Vec<PathBuf>,
    /// Где искать `поздравление.txt`.
    pub roots: Vec<PathBuf>,
}

impl Dirs {
    pub fn find(content: Option<PathBuf>) -> Result<Self, String> {
        let mut roots = Vec::new();
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            roots.push(dir.to_owned());
        }
        if let Ok(cwd) = std::env::current_dir() {
            roots.push(cwd);
        }
        let find = |names: &[&str], probe: &str| {
            roots
                .iter()
                .flat_map(|r| names.iter().map(move |n| r.join(n)))
                .find(|d| d.join(probe).is_file())
        };
        let content = content
            .or_else(|| std::env::var_os("ZUMA_ASSETS_DIR").map(PathBuf::from))
            .or_else(|| find(&["content", "assets/temple"], "images/gameobjects.png"))
            .ok_or("Не найдена папка content с картинками и звуками.\nОна должна лежать рядом с игрой.")?;
        let newyear = find(&["newyear", "assets/newyear"], "levels/levels.xml")
            .ok_or("Не найдена папка newyear с новогодними уровнями.\nОна должна лежать рядом с игрой.")?;
        let mut music = vec![newyear.join("music"), content.join("music")];
        music.extend(roots.iter().flat_map(|r| [r.join("music"), r.join("local/music")]));
        Ok(Self { content, newyear, music, roots })
    }
}

/// Поиск файла без учёта регистра: на Linux `Blackswirley/` и `blackswirley` различаются.
pub fn resolve(base: &Path, relative: &str) -> Option<PathBuf> {
    let direct = base.join(relative);
    if direct.exists() {
        return Some(direct);
    }
    let mut path = base.to_owned();
    for part in relative.split('/') {
        let wanted = part.to_lowercase();
        path = fs::read_dir(&path)
            .ok()?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().to_lowercase() == wanted)?
            .path();
    }
    Some(path)
}

#[derive(Debug, Clone)]
pub struct Map {
    pub graphics: LevelGraphics,
    pub name: String,
    pub newyear: bool,
}

/// Один уровень кампании.
#[derive(Debug, Clone)]
pub struct CampaignLevel {
    pub map: String,
    pub settings: Settings,
    pub stage: usize,
    pub step: usize,
}

/// Все карты и таблицы сложности из обоих наборов.
pub struct Library {
    pub dirs: Dirs,
    pub maps: Vec<Map>,
    pub new_year: Vec<CampaignLevel>,
    pub classic: Vec<CampaignLevel>,
    /// Название второй кампании: зависит от того, чей набор подключён.
    pub classic_title: &'static str,
    /// Ступени Gauntlet для одной и для двух кривых.
    ladders: [Vec<Settings>; 2],
}

fn read_levels(dir: &Path) -> Result<LevelsFile, String> {
    let path = resolve(dir, "levels/levels.xml")
        .ok_or_else(|| format!("Нет файла levels.xml в {}", dir.display()))?;
    let text = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    LevelsFile::parse(&String::from_utf8_lossy(&text)).map_err(|e| format!("{}: {e}", path.display()))
}

fn campaign(file: &LevelsFile) -> Vec<CampaignLevel> {
    let mut out = Vec::new();
    for (stage, levels) in file.stages.iter().enumerate() {
        for (step, (map, id)) in levels.iter().enumerate() {
            let mut settings = file.settings[id].clone();
            if !settings.colors_explicit {
                settings.colors = (stage as u32 / 3 + 4).min(6);
            }
            out.push(CampaignLevel { map: map.clone(), settings, stage, step });
        }
    }
    out
}

impl Library {
    pub fn load(dirs: Dirs) -> Result<Self, String> {
        let classic = read_levels(&dirs.content)?;
        let new_year = read_levels(&dirs.newyear)?;
        let ladder = |name: &str| -> Vec<Settings> {
            let ids = classic.progressions.get(name).cloned().unwrap_or_default();
            ids.iter()
                .enumerate()
                .map(|(i, id)| {
                    let mut s = classic.settings[id].clone();
                    s.colors = [4, 5, 6][(i / LEVELS_PER_RANK).min(2)];
                    s
                })
                .collect()
        };
        let ladders = [ladder("standard"), ladder("dual")];
        if ladders.iter().any(Vec::is_empty) {
            return Err("В levels.xml нет таблиц сложности standard и dual".into());
        }
        let original = classic.graphics.iter().any(|g| g.id == THUMBS[0]);
        let mut maps = Vec::new();
        for (file, newyear) in [(&new_year, true), (&classic, false)] {
            for g in &file.graphics {
                let name = RUSSIAN_NAMES
                    .iter()
                    .find(|(id, _)| *id == g.id && !newyear)
                    .map_or_else(|| g.name.clone(), |(_, ru)| (*ru).to_owned());
                maps.push(Map { graphics: g.clone(), name, newyear });
            }
        }
        Ok(Self {
            dirs,
            maps,
            new_year: campaign(&new_year),
            classic: campaign(&classic),
            classic_title: if original { "Классическая Зума" } else { "Храм лягушки" },
            ladders,
        })
    }

    pub fn map(&self, id: &str) -> Option<&Map> {
        self.maps.iter().find(|m| m.graphics.id == id)
    }

    pub fn campaign(&self, id: CampaignId) -> &[CampaignLevel] {
        match id {
            CampaignId::NewYear => &self.new_year,
            CampaignId::Classic => &self.classic,
        }
    }

    pub fn map_of(&self, play: &Play) -> Option<&Map> {
        match play {
            Play::Campaign { id, index } => self.map(&self.campaign(*id).get(*index)?.map),
            Play::Practice { map, .. } | Play::Survival { map, .. } => self.map(map),
        }
    }

    fn level_dir(&self, map: &Map) -> PathBuf {
        let root = if map.newyear { &self.dirs.newyear } else { &self.dirs.content };
        let relative = format!("levels/{}", map.graphics.id);
        resolve(root, &relative).unwrap_or_else(|| root.join(relative))
    }

    /// Всё, что нужно ядру для старта уровня.
    pub fn board_def(&self, play: &Play) -> Result<BoardDef, String> {
        let map = self.map_of(play).ok_or("Карта не найдена")?;
        let dir = self.level_dir(map);
        let mut curves = Vec::new();
        for name in &map.graphics.curves {
            let path = resolve(&dir, &format!("{name}.dat"))
                .ok_or_else(|| format!("Нет файла кривой {name}.dat"))?;
            let data = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let curve = CurvePath::parse(&data).map_err(|e| format!("{}: {e}", path.display()))?;
            curves.push(Arc::new(curve));
        }
        let ladder = &self.ladders[usize::from(curves.len() > 1)];
        let from = |rank: &usize| (rank * LEVELS_PER_RANK).min(ladder.len() - 1);
        let (mode, levels) = match play {
            Play::Campaign { id, index } => {
                (GameMode::Adventure, vec![self.campaign(*id)[*index].settings.clone()])
            }
            Play::Practice { rank, .. } => (GameMode::Practice, vec![ladder[from(rank)].clone()]),
            Play::Survival { rank, .. } => (GameMode::Survival, ladder[from(rank)..].to_vec()),
        };
        Ok(BoardDef {
            curves,
            frog: map.graphics.frog,
            treasures: map.graphics.treasures.clone(),
            mode,
            levels,
            // Видимая на широком экране область с запасом на радиус шара.
            bounds: (vec2(-124.0, -20.0), vec2(769.0, 500.0)),
            // Окно игрового поля внутри каменной рамки и под верхней панелью HUD.
            play_bounds: (vec2(-92.0, 24.0), vec2(737.0, 467.0)),
        })
    }

    /// Фон и слой туннелей.
    pub fn backdrop(&self, map: &Map) -> (Option<Texture2D>, Option<Texture2D>) {
        let dir = self.level_dir(map);
        let load = |name: &Option<String>, ext: &str| {
            let path = resolve(&dir, &format!("{}.{ext}", name.as_ref()?))?;
            decode(&path).map(|mut img| {
                soften_backdrop(&mut img);
                upload(&img)
            })
        };
        (load(&map.graphics.image, "jpg"), load(&map.graphics.image_top, "png"))
    }

    pub fn thumbnail(&self, map: &Map) -> Option<Texture2D> {
        let path = if let Some(own) = resolve(&self.level_dir(map), "thumb.jpg") {
            own
        } else if let Some(n) = THUMBS.iter().position(|id| *id == map.graphics.id) {
            resolve(&self.dirs.content, &format!("images/thumbnails/thumb ({}).jpg", n + 1))?
        } else {
            resolve(&self.level_dir(map), &format!("{}.jpg", map.graphics.image.as_ref()?))?
        };
        let img = decode(&path)?;
        // У трёх двухкривых карт миниатюр нет: уменьшаем сам фон.
        let mut small = if img.width() > 600 {
            image::imageops::thumbnail(&img, 480, 270)
        } else {
            img
        };
        soften_backdrop(&mut small);
        Some(upload(&small))
    }
}

pub fn decode(path: &Path) -> Option<RgbaImage> {
    image::open(path)
        .inspect_err(|e| eprintln!("{}: {e}", path.display()))
        .ok()
        .map(image::DynamicImage::into_rgba8)
}

pub fn upload(img: &RgbaImage) -> Texture2D {
    let tex = Texture2D::from_rgba8(img.width() as u16, img.height() as u16, img);
    tex.set_filter(FilterMode::Linear);
    tex
}

/// Красит прозрачные пиксели у края спрайта в цвет соседей. Иначе при
/// сглаживании вокруг шаров появляется белая или чёрная кайма.
fn bleed_edges(img: &mut RgbaImage) {
    let (w, h) = img.dimensions();
    let src = img.clone();
    for (x, y, px) in img.enumerate_pixels_mut() {
        if px.0[3] != 0 {
            continue;
        }
        let (mut sum, mut n) = ([0u32; 3], 0);
        for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let q = src.get_pixel(nx, ny).0;
                if q[3] != 0 {
                    for c in 0..3 {
                        sum[c] += u32::from(q[c]);
                    }
                    n += 1;
                }
            }
        }
        let mean = |s: u32| s.checked_div(n).map_or(0, |v| v as u8);
        px.0 = [mean(sum[0]), mean(sum[1]), mean(sum[2]), 0];
    }
}

/// Приглушает яркость, контраст и насыщенность фонов, чтобы они не рябили
/// в глазах и не отвлекали от шаров. Прозрачные пиксели накладок не трогаем.
pub fn soften_backdrop(img: &mut RgbaImage) {
    const SATURATION: f32 = 0.72;
    const CONTRAST_SCALE: f32 = 0.54;
    const LIFT: f32 = 0.025;
    for px in img.pixels_mut() {
        if px.0[3] == 0 {
            continue;
        }
        let r = f32::from(px.0[0]) / 255.0;
        let g = f32::from(px.0[1]) / 255.0;
        let b = f32::from(px.0[2]) / 255.0;
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let tone = |c: f32| {
            let muted = luma + (c - luma) * SATURATION;
            ((muted * CONTRAST_SCALE + LIFT).clamp(0.0, 1.0) * 255.0).round() as u8
        };
        px.0 = [tone(r), tone(g), tone(b), px.0[3]];
    }
}

/// Общие текстуры, которые нужны всегда.
pub struct Textures {
    pub frog: Texture2D,
    pub objects: Texture2D,
    pub hud: Texture2D,
    pub menu: Texture2D,
    pub backdrop: Texture2D,
    pub flake: Texture2D,
    pub glow: Texture2D,
    pub hat: Texture2D,
}

const TEXTURE_FILES: [(&str, bool); 8] = [
    ("images/frog.png", false),
    ("images/gameobjects.png", false),
    ("images/gameinterface.png", false),
    ("images/menu.png", false),
    ("images/menu.jpg", true),
    ("images/flake.png", true),
    ("images/glow.png", true),
    ("images/hat.png", true),
];

enum Loaded {
    Image(usize, Option<RgbaImage>),
    Sound(String, Box<Option<StaticSoundData>>),
}

/// Фоновая загрузка: декодирование идёт в потоках, а окно остаётся живым.
pub struct Loader {
    rx: mpsc::Receiver<Loaded>,
    images: [Option<RgbaImage>; TEXTURE_FILES.len()],
    pub sounds: HashMap<String, StaticSoundData>,
    total: usize,
    done: usize,
}

impl Loader {
    pub fn start(dirs: &Dirs) -> Self {
        let (tx, rx) = mpsc::channel();
        for (i, (file, newyear)) in TEXTURE_FILES.into_iter().enumerate() {
            let base = if newyear { &dirs.newyear } else { &dirs.content };
            let (path, tx) = (resolve(base, file), tx.clone());
            std::thread::spawn(move || {
                let img = path.and_then(|p| decode(&p)).map(|mut img| {
                    bleed_edges(&mut img);
                    if file == "images/menu.jpg" {
                        soften_backdrop(&mut img);
                    }
                    img
                });
                let _ = tx.send(Loaded::Image(i, img));
            });
        }
        let sounds: Vec<PathBuf> = fs::read_dir(dirs.content.join("sounds"))
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        let sounds: Vec<PathBuf> =
            sounds.into_iter().filter(|p| p.extension().is_some_and(|e| e == "ogg")).collect();
        let total = TEXTURE_FILES.len() + sounds.len();
        std::thread::spawn(move || {
            for path in sounds {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
                let data = StaticSoundData::from_file(&path)
                    .inspect_err(|e| eprintln!("{}: {e}", path.display()))
                    .ok();
                let _ = tx.send(Loaded::Sound(name, Box::new(data)));
            }
        });
        Self { rx, images: Default::default(), sounds: HashMap::new(), total, done: 0 }
    }

    /// Забирает готовое; возвращает долю выполненного.
    pub fn poll(&mut self) -> f32 {
        while let Ok(item) = self.rx.try_recv() {
            self.done += 1;
            match item {
                Loaded::Image(i, img) => self.images[i] = img,
                Loaded::Sound(name, data) => {
                    if let Some(data) = *data {
                        self.sounds.insert(name, data);
                    }
                }
            }
        }
        self.done as f32 / self.total as f32
    }

    pub fn textures(&self) -> Result<Textures, String> {
        let get = |i: usize| {
            self.images[i]
                .as_ref()
                .map(upload)
                .ok_or_else(|| format!("Не удалось загрузить картинку {}", TEXTURE_FILES[i].0))
        };
        Ok(Textures {
            frog: get(0)?,
            objects: get(1)?,
            hud: get(2)?,
            menu: get(3)?,
            backdrop: get(4)?,
            flake: get(5)?,
            glow: get(6)?,
            hat: get(7)?,
        })
    }
}

/// Координаты симуляции -> виртуальный экран 1280×720.
pub fn to_screen(p: Vec2) -> Vec2 {
    vec2((p.x + 104.0) * 1.5, p.y * 1.5)
}

pub fn to_sim(p: Vec2) -> Vec2 {
    vec2(p.x / 1.5 - 104.0, p.y / 1.5)
}

/// Текст поздравления: файл рядом с игрой, который можно править в Блокноте.
pub fn greeting(roots: &[PathBuf]) -> String {
    let file = roots
        .iter()
        .flat_map(|r| [r.join("поздравление.txt"), r.join("assets/поздравление.txt")])
        .find_map(|p| fs::read(p).ok());
    let text = file.map_or_else(|| include_str!("../../../assets/поздравление.txt").into(), decode_text);
    text.trim_start_matches('\u{feff}').replace('\r', "").trim().to_owned()
}

/// UTF-8, а если не вышло — Windows-1251 (старый Блокнот, кодировка «ANSI»).
fn decode_text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| {
        e.into_bytes()
            .into_iter()
            .map(|b| match b {
                0xC0..=0xFF => char::from_u32(0x0410 + u32::from(b) - 0xC0).unwrap_or('?'),
                0xA8 => 'Ё',
                0xB8 => 'ё',
                0x96 | 0x97 => '—',
                0xAB => '«',
                0xBB => '»',
                0x85 => '…',
                0xB9 => '№',
                0..=0x7F => b as char,
                _ => ' ',
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notepad_ansi_text_is_readable() {
        let cp1251 = vec![0xCC, 0xE0, 0xEC, 0xE0, 0x21, 0x20, 0xB8, 0xEB, 0xEA, 0xE0];
        assert_eq!(decode_text(cp1251), "Мама! ёлка");
        assert_eq!(decode_text("Мама! ёлка".into()), "Мама! ёлка");
    }

    fn library(content: &str) -> Option<Library> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let content = root.join(content);
        if !content.exists() {
            eprintln!("нет {}, проверка пропущена", content.display());
            return None;
        }
        let dirs = Dirs {
            content,
            newyear: root.join("assets/newyear"),
            music: Vec::new(),
            roots: Vec::new(),
        };
        Some(Library::load(dirs).unwrap())
    }

    /// Любой пункт меню должен запускаться, и сразу после выката шаров
    /// игрок не должен оказаться в опасной зоне.
    #[test]
    fn every_temple_map_starts_in_every_mode() {
        let lib = library("assets/temple").expect("набор лежит в репозитории");
        assert_eq!(lib.maps.len(), 28);
        assert_eq!(lib.classic_title, "Храм лягушки");
        assert!(lib.maps.iter().all(|m| resolve(&lib.level_dir(m), "thumb.jpg").is_some()));
        start_everything(&lib);
    }

    #[test]
    fn every_original_map_starts_in_every_mode() {
        let Some(lib) = library("ethalon/Zuma-Deluxe-HD/content") else { return };
        assert_eq!(lib.maps.len(), 34);
        start_everything(&lib);
    }

    fn start_everything(lib: &Library) {
        assert_eq!(lib.new_year.len(), 12);
        let mut plays = Vec::new();
        for id in [CampaignId::NewYear, CampaignId::Classic] {
            plays.extend((0..lib.campaign(id).len()).map(|index| Play::Campaign { id, index }));
        }
        for m in &lib.maps {
            for rank in 0..RANKS.len() {
                let map = m.graphics.id.clone();
                plays.push(Play::Practice { map: map.clone(), rank });
                plays.push(Play::Survival { map, rank });
            }
        }
        for play in plays {
            let def = lib.board_def(&play).unwrap_or_else(|e| panic!("{play:?}: {e}"));
            let mut board = zuma_sim::Board::new(&def, 0, 7);
            let input = zuma_sim::Input { aim: Vec2::ZERO, fire: true, swap: false };
            let mut events = Vec::new();
            for _ in 0..3000 {
                board.tick(&input, &mut events);
                if matches!(board.phase, zuma_sim::Phase::Playing) {
                    break;
                }
            }
            assert!(matches!(board.phase, zuma_sim::Phase::Playing), "{play:?}: выкат не кончился");
            for curve in &board.curves {
                assert!(curve.lead_wp() < curve.danger_wp(&board.settings), "{play:?}: старт в опасной зоне");
            }
        }
    }

    #[test]
    fn screen_transform_roundtrip() {
        let p = vec2(327.0, 233.0);
        assert!(to_sim(to_screen(p)).distance(p) < 1e-3);
        assert_eq!(to_screen(vec2(-104.0, 0.0)), vec2(0.0, 0.0));
    }

    #[test]
    fn soften_backdrop_dims_softens_and_keeps_alpha() {
        let mut img = RgbaImage::new(4, 1);
        img.put_pixel(0, 0, image::Rgba([255, 255, 255, 255]));
        img.put_pixel(1, 0, image::Rgba([0, 0, 0, 255]));
        img.put_pixel(2, 0, image::Rgba([255, 0, 0, 128]));
        img.put_pixel(3, 0, image::Rgba([200, 100, 50, 0]));
        soften_backdrop(&mut img);
        let white = img.get_pixel(0, 0).0;
        let black = img.get_pixel(1, 0).0;
        let red = img.get_pixel(2, 0).0;
        let clear = img.get_pixel(3, 0).0;
        assert!(white[0] < 160 && white[0] == white[1] && white[1] == white[2]);
        assert!(black[0] < 16 && white[0] - black[0] < 150);
        assert_eq!(white[3], 255);
        assert_eq!(red[3], 128);
        assert!(red[0] < 130 && red[1] > black[1]);
        assert_eq!(clear, [200, 100, 50, 0]);
    }
}
