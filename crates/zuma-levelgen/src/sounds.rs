//! Звуковые эффекты игры. Имена файлов — те, по которым их ищет `zuma-app`.

use std::f32::consts::TAU;
use std::path::Path;

use crate::synth::*;
use crate::{Result, run_parallel};

/// Партитура эффекта: слои, сдвинутые по времени.
struct Fx {
    mix: Stereo,
}

impl Fx {
    fn new(secs: f32) -> Self {
        Self { mix: Stereo::new(secs, false) }
    }

    fn at(mut self, secs: f32, sound: Vec<f32>) -> Self {
        self.mix.add(secs, &sound, 0.0);
        self
    }

    /// Ноты одна за другой через `step` секунд.
    fn run(mut self, from: f32, step: f32, notes: &[f32], voice: impl Fn(f32) -> Vec<f32>) -> Self {
        for (i, n) in notes.iter().enumerate() {
            let pan = (i as f32 / notes.len().max(2) as f32 - 0.4) * 0.35;
            self.mix.add(from + step * i as f32, &voice(*n), pan);
        }
        self
    }

    fn hall(mut self, amount: f32) -> Stereo {
        self.mix.echo(amount);
        self.mix
    }

    fn dry(self) -> Stereo {
        self.mix
    }
}

/// Стук камня о камень.
fn clack(freq: f32, volume: f32, seed: u32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut filter = Band::default();
    tone(0.12, |t| {
        let grit = filter.run(noise.next(), freq * 1.7, 2.5).1 * (-t * 160.0).exp() * 1.6;
        let ping = (TAU * freq * t).sin() * (-t * 85.0).exp() + 0.5 * (TAU * freq * 2.31 * t).sin() * (-t * 130.0).exp();
        (grit + ping * 0.8) * volume * (t / 0.0008).min(1.0)
    })
}

/// Шум, окрашенный фильтром: `freq` и `loud` зависят от времени.
fn wind(secs: f32, seed: u32, q: f32, freq: impl Fn(f32) -> f32, loud: impl Fn(f32) -> f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut filter = Band::default();
    tone(secs, |t| filter.run(noise.next(), freq(t), q).1 * loud(t) * ease(t, secs, 0.003, 0.03))
}

/// Осыпающиеся осколки.
fn rubble(secs: f32, count: usize, volume: f32, seed: u32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut out = vec![0.0; (secs * RATE as f32) as usize];
    for i in 0..count {
        let t = secs * 0.75 * (i as f32 / count as f32).powf(1.6);
        let chip = clack(noise.range(900.0, 3400.0), volume * noise.range(0.25, 1.0) * (1.0 - t / secs), seed + i as u32);
        let from = (t * RATE as f32) as usize;
        for (o, v) in out[from..].iter_mut().zip(chip) {
            *o += v;
        }
    }
    out
}

/// Голос лягушки: частые толчки сквозь две форманты.
fn croak(secs: f32, pitch: (f32, f32), volume: f32) -> Vec<f32> {
    let (mut a, mut b) = (Band::default(), Band::default());
    let mut phase = 0.0f32;
    tone(secs, |t| {
        let k = t / secs;
        phase += (pitch.0 + (pitch.1 - pitch.0) * k) / RATE as f32;
        let pulse = if phase.fract() < 0.12 { 1.0 } else { -0.13 };
        let rattle = 0.55 + 0.45 * (TAU * 31.0 * t).sin();
        let voice = a.run(pulse, 620.0 + 380.0 * k, 5.0).1 + 0.7 * b.run(pulse, 1500.0 + 500.0 * k, 6.0).1;
        voice * rattle * volume * ease(t, secs, 0.01, 0.06)
    })
}

/// Тон, скользящий от одной ноты к другой.
fn slide(secs: f32, from: f32, to: f32, volume: f32) -> Vec<f32> {
    let mut phase = 0.0;
    tone(secs, |t| {
        phase += TAU * hz(from + (to - from) * (t / secs)) / RATE as f32;
        (phase.sin() + 0.25 * (phase * 2.0).sin()) * volume * ease(t, secs, 0.02, secs * 0.4)
    })
}

fn gong(volume: f32) -> Vec<f32> {
    let mut out = bell(38.0, 2.4, volume);
    for (o, v) in out.iter_mut().zip(bell(45.3, 1.7, volume * 0.5)) {
        *o += v;
    }
    out
}

/// Катящиеся шары: сплошной рокот со стуком, начало сшито с концом.
fn rolling() -> Stereo {
    const SECS: f32 = 2.4;
    let mut mix = Stereo::new(SECS, true);
    let overlap = 0.3;
    let rumble = wind(SECS + overlap, 71, 0.9, |t| 210.0 + 40.0 * (TAU * t / SECS * 3.0).sin(), |_| 0.55);
    let n = (overlap * RATE as f32) as usize;
    let total = rumble.len();
    let faded: Vec<f32> = rumble
        .iter()
        .enumerate()
        .map(|(i, v)| v * (i as f32 / n as f32).min(1.0).sqrt() * ((total - i) as f32 / n as f32).min(1.0).sqrt())
        .collect();
    mix.add(0.0, &faded, 0.0);
    let mut noise = Noise::new(73);
    for i in 0..46 {
        let at = SECS * (i as f32 + noise.range(0.0, 0.8)) / 46.0;
        mix.add(at, &clack(noise.range(480.0, 900.0), noise.range(0.04, 0.13), 200 + i), noise.range(-0.4, 0.4));
    }
    mix
}

fn destroyed(level: usize) -> Stereo {
    // Чем длиннее комбо, тем выше и длиннее перебор.
    let scale = [62.0, 65.0, 67.0, 69.0, 72.0, 74.0, 77.0, 79.0, 81.0, 84.0];
    let notes = &scale[level..level + 3 + level.min(2)];
    Fx::new(0.95 + 0.1 * level as f32)
        .at(0.0, rubble(0.45, 16 + 4 * level, 0.55, 11 + level as u32))
        .at(0.0, drum(150.0, 0.10, 0.8, 0.45))
        .run(0.01, 0.055, notes, |n| marimba(n, 0.75))
        .hall(0.7)
}

type Maker = fn() -> Stereo;

/// Имя, звук и громкость.
const LIST: [(&str, Maker, f32); 35] = [
    ("ballclick1", || Fx::new(0.14).at(0.0, clack(820.0, 1.0, 1)).dry(), 0.90),
    ("ballclick2", || Fx::new(0.14).at(0.0, clack(1240.0, 1.0, 2)).dry(), 0.80),
    ("ballsdestroyed1", || destroyed(0), 0.80),
    ("ballsdestroyed2", || destroyed(1), 0.82),
    ("ballsdestroyed3", || destroyed(2), 0.84),
    ("ballsdestroyed4", || destroyed(3), 0.86),
    ("ballsdestroyed5", || destroyed(4), 0.88),
    ("chime1", || Fx::new(0.9).at(0.0, bell(72.0, 0.6, 0.8)).at(0.0, marimba(72.0, 0.5)).hall(0.6), 0.80),
    ("chain1", || Fx::new(0.8).run(0.0, 0.07, &[69.0, 76.0], |n| marimba(n, 0.9)).at(0.07, bell(88.0, 0.4, 0.25)).hall(0.6), 0.65),
    ("gapbonus1", || {
        Fx::new(1.3)
            .at(0.0, wind(0.35, 21, 1.5, |t| 700.0 + 5200.0 * t, |t| 1.2 * t))
            .run(0.05, 0.05, &[69.0, 72.0, 74.0, 76.0, 79.0, 81.0, 84.0], |n| marimba(n, 0.6))
            .at(0.40, bell(93.0, 0.7, 0.35))
            .hall(0.9)
    }, 0.75),
    ("fireball1", || {
        Fx::new(0.32)
            .at(0.0, wind(0.24, 31, 1.4, |t| 2300.0 * (-t * 9.0).exp() + 320.0, |t| 2.2 * (-t * 13.0).exp()))
            .at(0.0, drum(120.0, 0.07, 1.0, 0.8))
            .dry()
    }, 0.85),
    ("frogland2", || {
        Fx::new(0.6).at(0.0, croak(0.16, (92.0, 128.0), 1.4)).at(0.19, croak(0.20, (104.0, 84.0), 1.2)).hall(0.4)
    }, 0.90),
    ("jewelappear", || Fx::new(1.0).run(0.0, 0.06, &[84.0, 88.0, 91.0, 96.0], |n| bell(n, 0.45, 0.4)).hall(0.9), 0.55),
    ("gemvanishes", || Fx::new(1.0).run(0.0, 0.07, &[91.0, 88.0, 84.0, 79.0], |n| bell(n, 0.35, 0.4)).hall(0.8), 0.45),
    ("coingrab", || {
        Fx::new(1.0)
            .at(0.0, bell(83.0, 0.25, 0.7))
            .at(0.08, bell(88.0, 0.65, 0.8))
            .at(0.08, bell(95.0, 0.4, 0.3))
            .hall(0.5)
    }, 0.72),
    ("bombexplode", || {
        Fx::new(1.7)
            .at(0.0, wind(1.3, 41, 0.7, |t| 1700.0 * (-t * 5.0).exp() + 90.0, |t| 3.0 * (-t * 3.6).exp()))
            .at(0.0, drum(52.0, 0.55, 1.4, 1.6))
            .at(0.10, rubble(0.9, 34, 0.5, 43))
            .hall(0.8)
    }, 0.95),
    ("slowdown1", || {
        Fx::new(1.5)
            .at(0.0, slide(1.0, 76.0, 57.0, 0.5))
            .run(0.0, 0.17, &[76.0, 72.0, 69.0, 64.0, 57.0], |n| marimba(n, 0.6))
            .hall(1.0)
    }, 0.70),
    ("accuracy3", || {
        Fx::new(0.95).run(0.0, 0.08, &[81.0, 88.0], |n| bell(n, 0.5, 0.6)).at(0.0, slide(0.22, 69.0, 93.0, 0.3)).hall(0.6)
    }, 0.62),
    ("reverse1", || {
        // Удар, проигранный задом наперёд.
        let mut swell = gong(0.9);
        swell.truncate(RATE * 9 / 10);
        swell.reverse();
        Fx::new(1.6)
            .at(0.0, swell)
            .at(0.88, drum(75.0, 0.25, 0.8, 0.9))
            .run(0.45, 0.09, &[72.0, 69.0, 67.0, 64.0, 60.0], |n| marimba(n, 0.45))
            .hall(0.8)
    }, 0.75),
    ("extralife", || Fx::new(0.7).run(0.0, 0.055, &[76.0, 81.0, 88.0], |n| marimba(n, 0.9)).hall(0.5), 0.85),
    ("choral1", || {
        Fx::new(2.8)
            .at(0.0, choir(&[62.0, 69.0, 74.0, 78.0], 2.2, O, A, 1.0))
            .run(0.1, 0.09, &[74.0, 78.0, 81.0, 86.0, 90.0], |n| bell(n, 0.8, 0.14))
            .hall(1.1)
    }, 0.80),
    ("lighttrail2", || Fx::new(0.4).at(0.0, bell(91.0, 0.22, 0.5)).hall(0.6), 0.40),
    ("endoflevelpop1", || Fx::new(0.45).at(0.0, clack(640.0, 0.7, 51)).at(0.0, marimba(79.0, 0.7)).hall(0.4), 0.55),
    ("warning1", || {
        Fx::new(0.5).at(0.0, drum(98.0, 0.12, 0.9, 1.0)).at(0.13, drum(82.0, 0.14, 0.9, 0.9)).hall(0.6)
    }, 0.95),
    ("earthquake", || {
        Fx::new(3.4)
            .at(0.0, wind(3.1, 61, 0.8, |t| 85.0 + 30.0 * (TAU * 1.7 * t).sin(), |t| {
                3.2 * (t * 5.0).min(1.0) * (0.65 + 0.35 * (TAU * 9.0 * t).sin()) * (3.1 - t).clamp(0.0, 1.0)
            }))
            .at(0.05, rubble(2.6, 70, 0.35, 63))
            .at(0.0, drum(44.0, 0.9, 0.6, 1.2))
            .hall(0.8)
    }, 0.95),
    ("button1", || Fx::new(0.25).at(0.0, clack(520.0, 0.9, 3)).at(0.0, marimba(67.0, 0.35)).dry(), 0.45),
    ("button2", || Fx::new(0.12).at(0.0, clack(1500.0, 0.6, 4)).dry(), 0.40),
    ("rolling", rolling, 0.90),
    // Выкат шаров: барабаны и низкий возглас.
    ("chant1", || {
        Fx::new(2.0)
            .run(0.0, 0.16, &[96.0, 96.0, 72.0], |f| drum(f, 0.22, 0.9, 1.0))
            .at(0.46, choir(&[45.0, 52.0], 0.95, O, O, 1.1))
            .hall(0.9)
    }, 0.85),
    // Уровень очищен.
    ("chant2", || {
        Fx::new(2.4)
            .at(0.0, choir(&[50.0, 57.0], 0.42, O, A, 0.9))
            .at(0.40, choir(&[53.0, 60.0, 65.0], 1.3, O, A, 1.1))
            .run(0.0, 0.20, &[90.0, 90.0, 120.0, 90.0], |f| drum(f, 0.18, 0.9, 0.7))
            .hall(1.0)
    }, 0.85),
    // Победа.
    ("chant3", || {
        Fx::new(2.8)
            .at(0.0, choir(&[50.0, 57.0], 0.34, A, A, 0.9))
            .at(0.32, choir(&[53.0, 60.0], 0.34, A, A, 0.9))
            .at(0.64, choir(&[57.0, 62.0, 69.0], 1.5, O, A, 1.2))
            .at(0.64, gong(0.35))
            .hall(1.0)
    }, 0.85),
    // Шкала заполнена.
    ("chant4", || {
        Fx::new(2.6)
            .at(0.0, choir(&[45.0, 52.0], 0.50, U, U, 1.1))
            .at(0.46, choir(&[50.0, 57.0, 62.0], 1.3, U, A, 1.3))
            .at(0.46, gong(0.55))
            .at(0.46, drum(60.0, 0.4, 1.0, 1.0))
            .hall(1.0)
    }, 0.92),
    // Новая ступень.
    ("chant5", || {
        Fx::new(2.0)
            .run(0.0, 0.11, &[110.0, 110.0, 150.0], |f| drum(f, 0.14, 0.9, 0.8))
            .at(0.30, choir(&[57.0, 64.0], 0.95, O, A, 1.1))
            .hall(0.9)
    }, 0.82),
    // Игра окончена.
    ("chant8", || {
        Fx::new(4.0)
            .at(0.0, choir(&[50.0, 57.0], 0.9, A, O, 1.0))
            .at(0.75, choir(&[48.0, 55.0], 0.9, A, O, 1.0))
            .at(1.50, choir(&[41.0, 48.0, 53.0], 2.0, O, U, 1.2))
            .at(1.50, gong(0.45))
            .hall(1.1)
    }, 0.88),
    // Потеряна жизнь.
    ("chant14", || {
        Fx::new(2.4)
            .at(0.0, choir(&[53.0, 60.0], 0.6, A, O, 1.0))
            .at(0.52, choir(&[48.0, 51.0], 1.3, O, U, 1.1))
            .at(0.52, drum(58.0, 0.4, 0.8, 1.0))
            .hall(1.0)
    }, 0.65),
];

pub fn build(dir: &Path) -> Result<()> {
    run_parallel(
        LIST.iter()
            .map(|(name, make, peak)| {
                let path = dir.join(format!("{name}.wav"));
                Box::new(move || make().save(&path, *peak)) as Box<dyn FnOnce() -> Result<()> + Send>
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_audible_and_finite() {
        std::thread::scope(|s| {
            for (name, make, _) in &LIST {
                s.spawn(move || {
                    let mix = make();
                    let top = mix.left.iter().chain(&mix.right).fold(0f32, |m, v| m.max(v.abs()));
                    assert!(top.is_finite() && top > 0.05, "{name}: пик {top}");
                    // Щелчок в конце слышен как брак.
                    let end = mix.left.last().unwrap().abs() / top;
                    assert!(*name == "rolling" || end < 0.05, "{name}: обрывается на {end}");
                });
            }
        });
    }

    #[test]
    fn rolling_loops_without_a_click() {
        let mix = rolling();
        let top = mix.left.iter().fold(0f32, |m, v| m.max(v.abs()));
        let jump = (mix.left[0] - mix.left[mix.left.len() - 1]).abs() / top;
        assert!(jump < 0.15, "скачок на стыке {jump}");
    }
}
