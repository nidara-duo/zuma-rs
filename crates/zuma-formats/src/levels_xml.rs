//! Парсер `levels.xml` (docs/01, раздел 3). Один и тот же формат используют
//! классический набор карт и новогодний набор из `zuma-levelgen`.

use std::collections::HashMap;

use glam::Vec2;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum XmlError {
    #[error("ошибка XML: {0}")]
    Syntax(String),
    #[error("<{tag}>: не хватает атрибута {attr}")]
    Missing { tag: &'static str, attr: &'static str },
    #[error("<{tag}>: некорректное значение {attr}=\"{value}\"")]
    BadValue { tag: &'static str, attr: String, value: String },
    #[error("ссылка на неизвестный объект: {0}")]
    UnknownRef(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TreasurePoint {
    pub pos: Vec2,
    /// Минимальный процент прохождения для каждой кривой.
    pub dist: [Option<f32>; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevelGraphics {
    pub id: String,
    pub name: String,
    pub curves: Vec<String>,
    /// Фон; у космического уровня его нет.
    pub image: Option<String>,
    /// Слой туннелей поверх шаров с приоритетом 0.
    pub image_top: Option<String>,
    pub frog: Vec2,
    /// Принудительный угол черепа в градусах.
    pub skull_rot: Option<f32>,
    pub space: bool,
    pub treasures: Vec<TreasurePoint>,
}

/// Профиль сложности. Скорости — в пикселях за тик 100 Гц.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub speed: f32,
    pub max_speed: f32,
    pub acc_rate: f32,
    pub start: u32,
    pub merge_speed: f32,
    pub fire_speed: f32,
    pub reload_delay: u32,
    pub danger: f32,
    pub slow_distance: f32,
    pub slow_factor: f32,
    pub zuma_back: u32,
    pub zuma_slow: u32,
    pub score: u32,
    pub colors: u32,
    pub balls: u32,
    pub repeat: u32,
    pub single: u32,
    /// Ace Time в секундах; 0 — вычислить автоматически.
    pub par_time: u32,
    pub treasure_freq: u32,
    /// Частоты бонусов: бомба, замедление, точность, откат.
    pub power_freq: [u32; 4],
    /// Задано ли число цветов в самом файле (иначе его выбирает режим игры).
    pub colors_explicit: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            speed: 0.5,
            max_speed: 100.0,
            acc_rate: 0.0,
            start: 40,
            merge_speed: 0.05,
            fire_speed: 6.0,
            reload_delay: 0,
            danger: 600.0,
            slow_distance: 500.0,
            slow_factor: 4.0,
            zuma_back: 300,
            zuma_slow: 1100,
            score: 1000,
            colors: 4,
            balls: 0,
            repeat: 40,
            single: 10,
            par_time: 0,
            treasure_freq: 300,
            power_freq: [3000; 4],
            colors_explicit: false,
        }
    }
}

impl Settings {
    /// Ace Time с автоматическим расчётом при `partime = 0`.
    pub fn ace_time(&self, curves: usize) -> u32 {
        if self.par_time > 0 {
            return self.par_time;
        }
        let factor = if curves > 1 { 1.2 } else { 1.0 };
        ((self.score as f32 * 35.0 / 1000.0 * factor) as u32).div_ceil(5) * 5
    }
}

#[derive(Debug, Clone, Default)]
pub struct LevelsFile {
    pub graphics: Vec<LevelGraphics>,
    pub settings: HashMap<String, Settings>,
    /// Кривые сложности Gauntlet: `standard`, `dual`.
    pub progressions: HashMap<String, Vec<String>>,
    /// Карта -> имя её кривой сложности, в порядке файла.
    pub level_progression: Vec<(String, String)>,
    /// Стадии приключения: пары (карта, настройки).
    pub stages: Vec<Vec<(String, String)>>,
}

/// Атрибуты тега. При дубликатах побеждает последнее значение: в `levels.xml`
/// у `level1`, `lvl11` и `lvl12` атрибут `repeat` встречается дважды.
struct Attrs {
    tag: &'static str,
    map: HashMap<String, String>,
}

impl Attrs {
    fn read(tag: &'static str, e: &BytesStart) -> Result<Self, XmlError> {
        let mut map = HashMap::new();
        for a in e.attributes().with_checks(false) {
            let a = a.map_err(|e| XmlError::Syntax(e.to_string()))?;
            let value = quick_xml::escape::unescape(&a.value)
                .map_err(|e| XmlError::Syntax(e.to_string()))?
                .into_owned();
            map.insert(a.key.as_ref().to_lowercase(), value);
        }
        Ok(Self { tag, map })
    }

    fn text(&self, attr: &str) -> Option<String> {
        self.map.get(attr).filter(|v| !v.is_empty()).cloned()
    }

    fn require(&self, attr: &'static str) -> Result<String, XmlError> {
        self.text(attr).ok_or(XmlError::Missing { tag: self.tag, attr })
    }

    fn parse<T: std::str::FromStr>(&self, attr: &str) -> Result<Option<T>, XmlError> {
        let Some(value) = self.map.get(attr) else { return Ok(None) };
        value.trim().parse().map(Some).map_err(|_| XmlError::BadValue {
            tag: self.tag,
            attr: attr.to_owned(),
            value: value.clone(),
        })
    }

    fn set<T: std::str::FromStr>(&self, attr: &str, target: &mut T) -> Result<(), XmlError> {
        if let Some(v) = self.parse(attr)? {
            *target = v;
        }
        Ok(())
    }

    fn list(&self, attr: &str) -> Option<Vec<String>> {
        let list = self.text(attr)?;
        Some(list.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect())
    }
}

fn parse_settings(a: &Attrs) -> Result<Settings, XmlError> {
    let mut s = Settings::default();
    a.set("speed", &mut s.speed)?;
    a.set("maxspeed", &mut s.max_speed)?;
    a.set("accrate", &mut s.acc_rate)?;
    a.set("start", &mut s.start)?;
    a.set("mergespeed", &mut s.merge_speed)?;
    a.set("firespeed", &mut s.fire_speed)?;
    a.set("reloaddelay", &mut s.reload_delay)?;
    a.set("danger", &mut s.danger)?;
    a.set("slowdistance", &mut s.slow_distance)?;
    a.set("slowfactor", &mut s.slow_factor)?;
    a.set("zumaback", &mut s.zuma_back)?;
    a.set("zumaslow", &mut s.zuma_slow)?;
    a.set("score", &mut s.score)?;
    a.set("balls", &mut s.balls)?;
    a.set("repeat", &mut s.repeat)?;
    a.set("single", &mut s.single)?;
    a.set("partime", &mut s.par_time)?;
    a.set("treasurefreq", &mut s.treasure_freq)?;
    if let Some(colors) = a.parse::<u32>("colors")? {
        s.colors = colors.clamp(1, 6);
        s.colors_explicit = true;
    }
    if let Some(freq) = a.parse("powerfreq")? {
        s.power_freq = [freq; 4];
    }
    for (attr, slot) in ["bombfreq", "slowfreq", "accfreq", "backfreq"].iter().zip(0..) {
        a.set(attr, &mut s.power_freq[slot])?;
    }
    if s.merge_speed <= 0.0 || s.slow_factor <= 0.0 || s.score == 0 {
        return Err(XmlError::BadValue {
            tag: a.tag,
            attr: "mergespeed/slowfactor/score".into(),
            value: "0".into(),
        });
    }
    Ok(s)
}

fn parse_graphics(a: &Attrs) -> Result<LevelGraphics, XmlError> {
    let id = a.require("id")?;
    let curves: Vec<String> = ["curve", "curve1", "curve2", "curve3"]
        .iter()
        .filter_map(|c| a.text(c))
        .collect();
    if curves.is_empty() {
        return Err(XmlError::Missing { tag: a.tag, attr: "curve" });
    }
    Ok(LevelGraphics {
        name: a.text("dispname").unwrap_or_else(|| id.clone()),
        curves,
        image: a.text("image"),
        image_top: a.text("image-top"),
        frog: Vec2::new(a.parse("gx")?.unwrap_or(320.0), a.parse("gy")?.unwrap_or(240.0)),
        skull_rot: a.parse::<f32>("skullrot")?.filter(|r| *r >= 0.0),
        space: a.text("space").as_deref() == Some("true"),
        treasures: Vec::new(),
        id,
    })
}

impl LevelsFile {
    pub fn parse(xml: &str) -> Result<Self, XmlError> {
        let mut out = Self::default();
        let mut reader = Reader::from_str(xml);
        loop {
            let event = reader.read_event().map_err(|e| XmlError::Syntax(e.to_string()))?;
            let e = match &event {
                Event::Eof => break,
                Event::Start(e) | Event::Empty(e) => e,
                _ => continue,
            };
            match e.name().as_ref() {
                "Graphics" => {
                    out.graphics.push(parse_graphics(&Attrs::read("Graphics", e)?)?);
                }
                "TreasurePoint" => {
                    let a = Attrs::read("TreasurePoint", e)?;
                    let point = TreasurePoint {
                        pos: Vec2::new(
                            a.parse("x")?.ok_or(XmlError::Missing { tag: a.tag, attr: "x" })?,
                            a.parse("y")?.ok_or(XmlError::Missing { tag: a.tag, attr: "y" })?,
                        ),
                        dist: [a.parse("dist1")?, a.parse("dist2")?, a.parse("dist3")?],
                    };
                    if let Some(g) = out.graphics.last_mut() {
                        g.treasures.push(point);
                    }
                }
                "Settings" => {
                    let a = Attrs::read("Settings", e)?;
                    out.settings.insert(a.require("id")?, parse_settings(&a)?);
                }
                "LevelProgression" => {
                    let a = Attrs::read("LevelProgression", e)?;
                    let list = a
                        .list("settings")
                        .ok_or(XmlError::Missing { tag: a.tag, attr: "settings" })?;
                    out.progressions.insert(a.require("id")?, list);
                }
                "Level" => {
                    let a = Attrs::read("Level", e)?;
                    out.level_progression.push((a.require("graphics")?, a.require("progression")?));
                }
                "StageProgression" => {
                    let a = Attrs::read("StageProgression", e)?;
                    for n in 1.. {
                        let (Some(maps), Some(diffs)) =
                            (a.list(&format!("stage{n}")), a.list(&format!("diffi{n}")))
                        else {
                            break;
                        };
                        out.stages.push(maps.into_iter().zip(diffs).collect());
                    }
                }
                _ => {}
            }
        }
        out.validate()?;
        Ok(out)
    }

    fn validate(&self) -> Result<(), XmlError> {
        for (map, settings) in self.stages.iter().flatten() {
            if self.graphics(map).is_none() {
                return Err(XmlError::UnknownRef(map.clone()));
            }
            if !self.settings.contains_key(settings) {
                return Err(XmlError::UnknownRef(settings.clone()));
            }
        }
        for id in self.progressions.values().flatten() {
            if !self.settings.contains_key(id) {
                return Err(XmlError::UnknownRef(id.clone()));
            }
        }
        for (map, progression) in &self.level_progression {
            if self.graphics(map).is_none() || !self.progressions.contains_key(progression) {
                return Err(XmlError::UnknownRef(format!("{map}/{progression}")));
            }
        }
        Ok(())
    }

    pub fn graphics(&self, id: &str) -> Option<&LevelGraphics> {
        self.graphics.iter().find(|g| g.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_attribute_takes_last_value() {
        let f = LevelsFile::parse(r#"<L><Settings id="a" repeat="40" speed=".5" repeat="50"/></L>"#)
            .unwrap();
        assert_eq!(f.settings["a"].repeat, 50);
    }

    #[test]
    fn defaults_match_the_spec() {
        let f = LevelsFile::parse(r#"<L><Settings id="a"/></L>"#).unwrap();
        assert_eq!(f.settings["a"], Settings::default());
        assert_eq!(f.settings["a"].ace_time(1), 35);
    }

    #[test]
    fn bad_values_and_refs_are_reported() {
        assert!(LevelsFile::parse(r#"<L><Settings id="a" speed="fast"/></L>"#).is_err());
        assert!(LevelsFile::parse(r#"<L><Graphics id="a"/></L>"#).is_err());
        assert!(LevelsFile::parse(r#"<L><StageProgression stage1="x" diffi1="y"/></L>"#).is_err());
    }
}
