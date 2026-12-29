//! «Новогодняя Зума»: окно, запуск и главный цикл.
//!
//! Параметры командной строки:
//! ```text
//! --assets-dir ПАПКА   где лежит content/ (или переменная ZUMA_ASSETS_DIR)
//! --data-dir ПАПКА     где хранить рекорды и настройки
//! --window             запустить в окне
//! --shots ПАПКА [ИМЯ…] проверочные снимки экранов
//! ```
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod app;
mod assets;
mod audio;
mod demo;
mod fx;
mod game;
mod save;
mod text;
mod ui;

use std::fmt::Write as _;
use std::path::PathBuf;

use macroquad::miniquad::conf::Icon;
use macroquad::prelude::*;

use app::App;
use assets::{Dirs, Library, Loader};
use audio::Audio;
use save::Storage;
use ui::{Align, CREAM, Face, GOLD, H, Ui, W};

#[derive(Default)]
struct Args {
    assets_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    window: bool,
    shots: Option<PathBuf>,
    only: Vec<String>,
}

fn parse_args() -> Args {
    let mut args = Args::default();
    let mut it = std::env::args_os().skip(1);
    while let Some(arg) = it.next() {
        match arg.to_string_lossy().as_ref() {
            "--assets-dir" => args.assets_dir = it.next().map(PathBuf::from),
            "--data-dir" => args.data_dir = it.next().map(PathBuf::from),
            "--window" => args.window = true,
            "--shots" => args.shots = it.next().map(PathBuf::from),
            other if args.shots.is_some() => args.only.push(other.to_owned()),
            other => eprintln!("неизвестный параметр: {other}"),
        }
    }
    args
}

fn window_icon() -> Option<Icon> {
    let png = include_bytes!("../../../assets/newyear/images/icon.png");
    let img = image::load_from_memory(png).ok()?;
    let scaled = |n: u32| img.resize_exact(n, n, image::imageops::FilterType::Lanczos3).into_rgba8().into_raw();
    Some(Icon {
        small: scaled(16).try_into().ok()?,
        medium: scaled(32).try_into().ok()?,
        big: scaled(64).try_into().ok()?,
    })
}

fn main() {
    let args = parse_args();
    let storage = Storage::open(args.data_dir.clone());
    log_panics(storage.path("crash.log"));
    let fullscreen = storage.load_profile().options.fullscreen && !args.window && args.shots.is_none();
    let conf = Conf {
        window_title: "Новогодняя Зума".into(),
        window_width: 1280,
        window_height: 720,
        high_dpi: true,
        fullscreen,
        icon: window_icon(),
        ..Default::default()
    };
    let conf = macroquad::conf::Conf {
        miniquad_conf: conf,
        // Буфер заводится на каждый вызов отрисовки, а рисуем мы мелкими порциями:
        // против размеров по умолчанию это экономит около 25 МБ.
        draw_call_vertex_capacity: 2048,
        draw_call_index_capacity: 3072,
        ..Default::default()
    };
    macroquad::Window::from_config(conf, run(args, storage));
}

/// Консоли у игры нет, поэтому причину сбоя пишем в файл.
fn log_panics(path: Option<PathBuf>) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(path) = &path {
            let mut text = std::fs::read_to_string(path).unwrap_or_default();
            let _ = writeln!(text, "{} {info}", chrono::Local::now().format("%F %T"));
            let _ = std::fs::write(path, text);
        }
        default(info);
    }));
}

async fn run(args: Args, storage: Storage) {
    prevent_quit();
    macroquad::rand::srand(miniquad::date::now() as u64);
    let mut ui = Ui::new();
    let lib = match Dirs::find(args.assets_dir.clone()).and_then(Library::load) {
        Ok(lib) => lib,
        Err(e) => return show_error(ui, &e).await,
    };
    let mut loader = Loader::start(&lib.dirs);
    loop {
        let part = loader.poll();
        ui.begin();
        draw_rectangle(0.0, 0.0, W, H, Color::from_hex(0x0a1230));
        ui.banner("Новогодняя Зума", vec2(W / 2.0, 330.0), 90.0, GOLD);
        draw_rectangle(W / 2.0 - 220.0, 400.0, 440.0, 14.0, Color::from_hex(0x1c2a58));
        draw_rectangle(W / 2.0 - 220.0, 400.0, 440.0 * part, 14.0, GOLD);
        if is_quit_requested() {
            return;
        }
        next_frame().await;
        if part >= 1.0 {
            break;
        }
    }
    let textures = match loader.textures() {
        Ok(t) => t,
        Err(e) => return show_error(ui, &e).await,
    };
    let profile = storage.load_profile();
    let sounds = std::mem::take(&mut loader.sounds);
    // Картинки уже в видеопамяти, копии в обычной больше не нужны.
    drop(loader);
    let audio = if args.shots.is_some() {
        Audio::silent()
    } else {
        Audio::new(sounds, lib.dirs.music.clone(), &profile.options)
    };
    let mut app = App::new(lib, textures, ui, audio, storage, profile);
    if let Some(dir) = &args.shots {
        demo::run(&mut app, dir, &args.only).await;
        return;
    }
    while app.frame(get_frame_time()) {
        next_frame().await;
    }
}

async fn show_error(mut ui: Ui, message: &str) {
    while !is_quit_requested() && !is_key_pressed(KeyCode::Escape) {
        ui.begin();
        draw_rectangle(0.0, 0.0, W, H, Color::from_hex(0x0a1230));
        ui.banner("Не получилось запустить игру", vec2(W / 2.0, 260.0), 56.0, GOLD);
        for (i, line) in message.lines().enumerate() {
            let at = vec2(W / 2.0, 340.0 + 40.0 * i as f32);
            ui.text(line, at, 28.0, Face::Body, CREAM, Align::Center);
        }
        next_frame().await;
    }
}
