//! Звук. Без звукового устройства или файлов игра просто молчит.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::sound::streaming::{StreamingSoundData, StreamingSoundHandle};
use kira::sound::FromFileError;
use kira::track::{TrackBuilder, TrackHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Panning, Tween};

use crate::save::Options;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Music {
    /// «Ёлочка» — меню и новогодние экраны.
    NewYear,
    Menu,
    Adventure,
    Gauntlet,
    Game,
    Danger,
    Win,
    GameOver,
}

impl Music {
    fn file(self) -> &'static str {
        match self {
            Self::NewYear => "yolochka.ogg",
            Self::Menu => "menu.ogg",
            Self::Adventure => "adventure.ogg",
            Self::Gauntlet => "gauntlet.ogg",
            Self::Game => "game.ogg",
            Self::Danger => "danger.ogg",
            Self::Win => "win.ogg",
            Self::GameOver => "gameover.ogg",
        }
    }

    fn loops(self) -> bool {
        !matches!(self, Self::Win | Self::GameOver)
    }
}

struct Output {
    /// Держит аудиопоток живым.
    _manager: AudioManager,
    sound: TrackHandle,
    music: TrackHandle,
}

pub struct Audio {
    output: Option<Output>,
    sounds: HashMap<String, StaticSoundData>,
    music_dirs: Vec<PathBuf>,
    playing: Option<(Music, Option<StreamingSoundHandle<FromFileError>>)>,
    rolling: Option<StaticSoundHandle>,
}

fn decibels(linear: f32) -> Decibels {
    if linear <= 0.001 { Decibels::SILENCE } else { Decibels(20.0 * linear.log10()) }
}

fn fade(ms: u64) -> Tween {
    Tween { duration: Duration::from_millis(ms), ..Tween::default() }
}

fn open_output() -> Result<Output, String> {
    let mut manager = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
        .map_err(|e| e.to_string())?;
    let sound = manager.add_sub_track(TrackBuilder::new()).map_err(|e| e.to_string())?;
    let music = manager.add_sub_track(TrackBuilder::new()).map_err(|e| e.to_string())?;
    Ok(Output { _manager: manager, sound, music })
}

impl Audio {
    pub fn new(sounds: HashMap<String, StaticSoundData>, music_dirs: Vec<PathBuf>, o: &Options) -> Self {
        let output = open_output().inspect_err(|e| eprintln!("звук недоступен: {e}")).ok();
        let mut audio = Self { output, sounds, music_dirs, playing: None, rolling: None };
        audio.apply(o);
        audio
    }

    /// Звук выключен совсем — для проверочного режима.
    pub fn silent() -> Self {
        Self { output: None, sounds: HashMap::new(), music_dirs: Vec::new(), playing: None, rolling: None }
    }

    pub fn apply(&mut self, options: &Options) {
        if let Some(out) = &mut self.output {
            out.sound.set_volume(decibels(options.sound), fade(50));
            out.music.set_volume(decibels(options.music * 0.8), fade(50));
        }
    }

    pub fn play(&mut self, name: &str) {
        self.play_ex(name, 1.0, 0.0, 0.0);
    }

    /// `pitch` — в полутонах, `pan` — от −1 до 1.
    pub fn play_ex(&mut self, name: &str, volume: f32, pitch: f32, pan: f32) -> Option<StaticSoundHandle> {
        let out = self.output.as_mut()?;
        let data = self.sounds.get(name)?;
        let data = data
            .volume(decibels(volume))
            .playback_rate(2f64.powf(f64::from(pitch) / 12.0))
            .panning(Panning(pan.clamp(-0.8, 0.8)));
        out.sound.play(data).ok()
    }

    pub fn start_rolling(&mut self) {
        self.stop_rolling();
        let Some(out) = self.output.as_mut() else { return };
        if let Some(data) = self.sounds.get("rolling") {
            self.rolling = out.sound.play(data.loop_region(..)).ok();
        }
    }

    pub fn stop_rolling(&mut self) {
        if let Some(mut handle) = self.rolling.take() {
            handle.stop(fade(250));
        }
    }

    /// Плавно переключает музыку; если нужная уже играет, ничего не делает.
    pub fn music(&mut self, track: Music) {
        if self.playing.as_ref().is_some_and(|(m, _)| *m == track) {
            return;
        }
        self.stop_music();
        let handle = self.start(track);
        self.playing = Some((track, handle));
    }

    pub fn stop_music(&mut self) {
        if let Some((_, Some(mut old))) = self.playing.take() {
            old.stop(fade(700));
        }
    }

    fn start(&mut self, track: Music) -> Option<StreamingSoundHandle<FromFileError>> {
        let out = self.output.as_mut()?;
        let path = self.music_dirs.iter().map(|d| d.join(track.file())).find(|p| p.is_file())?;
        let data = StreamingSoundData::from_file(&path)
            .inspect_err(|e| eprintln!("{}: {e}", path.display()))
            .ok()?;
        let data = if track.loops() { data.loop_region(..) } else { data };
        out.music.play(data.fade_in_tween(fade(400))).ok()
    }
}
