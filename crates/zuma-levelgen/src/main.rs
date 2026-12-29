//! Генератор новогоднего набора: кривые, фоны, `levels.xml` и мелкая графика.
//!
//! ```text
//! cargo run --release -p zuma-levelgen            — собрать всё в assets/newyear
//! cargo run --release -p zuma-levelgen -- ny05    — пересобрать один уровень
//! cargo run --release -p zuma-levelgen -- music   — собрать «Ёлочку» (wav в указанную папку)
//! cargo run --release -p zuma-levelgen -- check   — прогнать автоигрока по уровням
//! ```
#![forbid(unsafe_code)]

mod canvas;
mod check;
mod geom;
mod levels;
mod music;
mod scenes;

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::RgbImage;

use levels::Level;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

fn out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/newyear")
}

fn save_jpeg(img: &RgbImage, path: &Path, quality: u8) -> Result<()> {
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, quality).encode_image(img)?;
    fs::write(path, data)?;
    Ok(())
}

fn build(level: &Level, dir: &Path) -> Result<()> {
    let folder = dir.join("levels").join(level.id);
    fs::create_dir_all(&folder)?;
    for (n, track) in level.tracks.iter().enumerate() {
        println!(
            "{} «{}» кривая {}: длина {}, мин. радиус {:.0}, туннелей {}",
            level.id,
            level.name,
            n + 1,
            track.pts.len(),
            track.min_radius(),
            track.tunnels.len()
        );
        fs::write(folder.join(curve_name(level, n) + ".dat"), track.to_curve().encode_v2()?)?;
    }

    let mut canvas = canvas::Canvas::new(&level.tracks);
    (level.paint)(&mut canvas, level);
    let bg = canvas.render(level.light, level.ambient, 0.35);
    save_jpeg(&bg, &folder.join(format!("{}.jpg", level.id)), 91)?;
    if has_top(level) {
        let cover = level.cover.as_ref().map(|c| c.as_ref() as &dyn Fn(_) -> f32);
        canvas::top_layer(&bg, &level.tracks, cover)
            .save(folder.join(format!("{}.png", level.id)))?;
    }
    // Превью без кромки, которую в игре закрывает рамка.
    let crop = imageops::crop_imm(&bg, 60, 80, 1800, 960).to_image();
    let thumb = imageops::resize(&crop, 480, 256, FilterType::Lanczos3);
    save_jpeg(&thumb, &folder.join("thumb.jpg"), 90)
}

fn has_top(level: &Level) -> bool {
    level.tracks.iter().any(|t| !t.tunnels.is_empty())
}

fn curve_name(level: &Level, n: usize) -> String {
    if level.tracks.len() == 1 { level.id.into() } else { format!("{}-{}", level.id, n + 1) }
}

fn levels_xml(levels: &[Level]) -> Result<String> {
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    x.push_str("<!-- Создано программой zuma-levelgen, вручную не править. -->\n<Levels>\n");
    for l in levels {
        write!(x, "\n<Graphics id=\"{0}\" image=\"{0}\" dispname=\"{1}\"", l.id, l.name)?;
        for n in 0..l.tracks.len() {
            let attr = if n == 0 { "curve".into() } else { format!("curve{}", n + 1) };
            write!(x, " {attr}=\"{}\"", curve_name(l, n))?;
        }
        if has_top(l) {
            write!(x, " image-top=\"{}\"", l.id)?;
        }
        writeln!(x, " gx=\"{}\" gy=\"{}\">", l.frog.x, l.frog.y)?;
        for (p, dist) in &l.coins {
            write!(x, "\t<TreasurePoint x=\"{}\" y=\"{}\"", p.x, p.y)?;
            for (n, d) in dist.iter().enumerate() {
                if let Some(d) = d {
                    write!(x, " dist{}=\"{d}\"", n + 1)?;
                }
            }
            x.push_str(" />\n");
        }
        x.push_str("</Graphics>\n");
        writeln!(x, "<Settings id=\"{}\" {} />", l.id, l.settings)?;
    }
    let ids: Vec<&str> = levels.iter().map(|l| l.id).collect();
    let ids = ids.join(",");
    writeln!(x, "\n<StageProgression stage1=\"{ids}\" diffi1=\"{ids}\" />\n</Levels>")?;
    Ok(x)
}

/// Выполняет задания параллельно и возвращает первую ошибку.
fn run_parallel(jobs: Vec<Box<dyn FnOnce() -> Result<()> + Send + '_>>) -> Result<()> {
    std::thread::scope(|s| {
        let handles: Vec<_> = jobs.into_iter().map(|j| s.spawn(j)).collect();
        handles.into_iter().try_for_each(|h| h.join().map_err(|_| "поток аварийно завершился")?)
    })
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = out_dir();
    if args.first().is_some_and(|a| a == "check") {
        return check::run(&dir);
    }
    if args.first().is_some_and(|a| a == "music") {
        let to = args.get(1).map_or_else(|| dir.join("music"), PathBuf::from);
        return music::build(&to);
    }
    let levels = levels::all();
    fs::create_dir_all(dir.join("levels"))?;
    fs::write(dir.join("levels/levels.xml"), levels_xml(&levels)?)?;

    let wanted = |id: &str| args.is_empty() || args.iter().any(|a| a == id);
    let mut jobs: Vec<Box<dyn FnOnce() -> Result<()> + Send + '_>> = Vec::new();
    for level in levels.iter().filter(|l| wanted(l.id)) {
        jobs.push(Box::new(|| build(level, &dir)));
    }
    if wanted("scenes") {
        jobs.push(Box::new(|| scenes::build(&dir)));
    }
    run_parallel(jobs)
}
