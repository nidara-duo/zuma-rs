//! Небольшой синтезатор: ударные, маримба, колокола, флейта и хор.
//! Ни одного готового сэмпла, всё считается по формулам.

use std::f32::consts::TAU;
use std::fs;
use std::path::Path;

use crate::Result;

pub const RATE: usize = 44_100;

pub fn hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9) | 1)
    }

    /// Белый шум −1..1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (self.next() * 0.5 + 0.5) * (hi - lo)
    }
}

/// Полосовой фильтр с меняющейся частотой (state variable).
#[derive(Default)]
pub struct Band {
    low: f32,
    band: f32,
}

impl Band {
    /// Возвращает (низкие, полоса, высокие).
    pub fn run(&mut self, x: f32, freq: f32, q: f32) -> (f32, f32, f32) {
        let f = 2.0 * (std::f32::consts::PI * (freq / RATE as f32).min(0.16)).sin();
        self.low += f * self.band;
        let high = x - self.low - self.band / q;
        self.band += f * high;
        (self.low, self.band / q, high)
    }
}

/// Заполняет звук заданной длины функцией от времени в секундах.
pub fn tone(secs: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    (0..(secs * RATE as f32) as usize).map(|n| f(n as f32 / RATE as f32)).collect()
}

/// Плавное начало и конец, чтобы не было щелчков.
pub fn ease(t: f32, secs: f32, attack: f32, release: f32) -> f32 {
    (t / attack).min(1.0) * ((secs - t) / release).clamp(0.0, 1.0)
}

/// Дерево: основной тон и быстро гаснущий обертон.
pub fn marimba(note: f32, volume: f32) -> Vec<f32> {
    let f = hz(note);
    let ring = 0.55 * (72.0 - note).clamp(-24.0, 30.0).mul_add(0.02, 1.0);
    let mut noise = Noise::new(note as u32 + 7);
    tone(ring * 2.6, |t| {
        let body = (TAU * f * t).sin() * (-t / ring * 3.2).exp();
        let bar = (TAU * f * 3.93 * t).sin() * (-t * 22.0).exp() * 0.32;
        let tick = noise.next() * (-t * 420.0).exp() * 0.25;
        (body + bar + tick) * (t / 0.002).min(1.0) * volume * ease(t, ring * 2.6, 0.001, 0.05)
    })
}

/// Металл: негармоничные обертоны, `ring` — время звучания.
pub fn bell(note: f32, ring: f32, volume: f32) -> Vec<f32> {
    let f = hz(note);
    const PARTIALS: [(f32, f32, f32); 5] =
        [(1.0, 1.0, 1.0), (2.0, 0.45, 1.5), (2.76, 0.30, 2.2), (5.40, 0.20, 3.8), (8.93, 0.10, 6.0)];
    tone(ring * 1.4, |t| {
        let sum: f32 = PARTIALS
            .iter()
            .filter(|(k, ..)| f * k < 17_000.0)
            .map(|(k, a, d)| a * (TAU * f * k * t).sin() * (-t * d * 4.0 / ring).exp())
            .sum();
        sum * volume * ease(t, ring * 1.4, 0.0015, 0.05)
    })
}

/// Барабан: тон падает от удара, шкура шлёпает.
pub fn drum(freq: f32, ring: f32, slap: f32, volume: f32) -> Vec<f32> {
    let mut noise = Noise::new(freq as u32 * 31 + 3);
    let mut filter = Band::default();
    let mut phase = 0.0;
    tone(ring * 3.0, |t| {
        phase += TAU * freq * (1.0 + 1.6 * (-t * 38.0).exp()) / RATE as f32;
        let skin = filter.run(noise.next(), freq * 9.0, 0.8).1 * (-t * 60.0).exp() * slap;
        (phase.sin() * (-t / ring * 3.0).exp() + skin) * volume * ease(t, ring * 3.0, 0.001, 0.03)
    })
}

/// Погремушка из семян.
pub fn shaker(volume: f32, seed: u32) -> Vec<f32> {
    let mut noise = Noise::new(seed + 90);
    let mut filter = Band::default();
    tone(0.09, |t| {
        filter.run(noise.next(), 6800.0, 1.2).1 * (t / 0.012).min(1.0) * (-t * 48.0).exp() * volume
    })
}

/// Глиняная флейта с дыханием и вибрато.
pub fn flute(note: f32, secs: f32, volume: f32) -> Vec<f32> {
    let f = hz(note);
    let mut noise = Noise::new((note * 13.0) as u32 + 5);
    let mut filter = Band::default();
    let mut phase = 0.0;
    let total = secs + 0.12;
    tone(total, |t| {
        let vibrato = 1.0 + 0.006 * (TAU * 5.1 * t).sin() * ((t - 0.18) * 4.0).clamp(0.0, 1.0);
        let scoop = 1.0 - 0.025 * (-t * 32.0).exp();
        phase += TAU * f * vibrato * scoop / RATE as f32;
        let body = phase.sin() + 0.18 * (phase * 2.0).sin() + 0.10 * (phase * 3.0).sin();
        let breath = filter.run(noise.next(), f * 2.0, 2.0).1 * 0.22;
        (body + breath * (1.0 + 3.0 * (-t * 25.0).exp())) * volume * ease(t, total, 0.045, 0.12)
    })
}

/// Форманты гласных: частоты и силы трёх пиков.
type Vowel = [(f32, f32); 3];
pub const U: Vowel = [(320.0, 1.0), (800.0, 0.22), (2400.0, 0.03)];
pub const O: Vowel = [(480.0, 1.0), (860.0, 0.45), (2500.0, 0.05)];
pub const A: Vowel = [(760.0, 1.0), (1180.0, 0.60), (2650.0, 0.12)];

fn formant(v: &Vowel, f: f32) -> f32 {
    v.iter().map(|(c, a)| a * (-((f - c) / (90.0 + c * 0.12)).powi(2)).exp()).sum::<f32>() + 0.012
}

/// Хор: на каждую ноту по три чуть расстроенных голоса; гласная меняется от первой ко второй.
pub fn choir(notes: &[f32], secs: f32, from: Vowel, to: Vowel, volume: f32) -> Vec<f32> {
    let mut out = vec![0.0; (secs * RATE as f32) as usize];
    for (i, note) in notes.iter().enumerate() {
        for voice in 0..3 {
            let f = hz(note + (voice as f32 - 1.0) * 0.11);
            let late = 0.018 * voice as f32 + 0.007 * i as f32;
            let start = voice as f32 * 2.1 + i as f32;
            for k in 1..=(4200.0 / f) as usize {
                let h = f * k as f32;
                let (a, b) = (formant(&from, h), formant(&to, h));
                if a.max(b) < 0.02 {
                    continue;
                }
                for (n, s) in out.iter_mut().enumerate() {
                    let t = n as f32 / RATE as f32 - late;
                    if t <= 0.0 {
                        continue;
                    }
                    let morph = (t / (secs * 0.45)).min(1.0);
                    let sway = 0.05 * (TAU * (4.6 + 0.4 * voice as f32) * t + start).sin();
                    let wave = (TAU * h * t + sway * k as f32 + start * k as f32).sin();
                    *s += wave * (a + (b - a) * morph) / (k as f32).sqrt() * ease(t, secs - late, 0.07, secs * 0.35);
                }
            }
        }
    }
    let scale = volume / (notes.len() as f32).sqrt() * 0.4;
    out.iter_mut().for_each(|s| *s *= scale);
    out
}

/// Стереодорожка. В кольцевом режиме хвосты заворачиваются в начало,
/// и петля получается бесшовной.
pub struct Stereo {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub ring: bool,
}

impl Stereo {
    pub fn new(secs: f32, ring: bool) -> Self {
        let n = (secs * RATE as f32) as usize;
        Self { left: vec![0.0; n], right: vec![0.0; n], ring }
    }

    pub fn add(&mut self, at: f32, sound: &[f32], pan: f32) {
        let (len, from) = (self.left.len(), (at.max(0.0) * RATE as f32) as usize);
        for (i, v) in sound.iter().enumerate() {
            let mut k = from + i;
            if k >= len {
                if !self.ring {
                    return;
                }
                k %= len;
            }
            self.left[k] += v * (1.0 - pan).min(1.0);
            self.right[k] += v * (1.0 + pan).min(1.0);
        }
    }

    /// Отзвук каменного зала.
    pub fn echo(&mut self, amount: f32) {
        let len = self.left.len();
        let (dry_l, dry_r) = (self.left.clone(), self.right.clone());
        for (ms, gain) in [(61, 0.24), (97, 0.21), (149, 0.18), (223, 0.14), (331, 0.11), (479, 0.08), (683, 0.05)] {
            let shift = RATE * ms / 1000;
            for i in 0..len {
                let from = if i >= shift {
                    i - shift
                } else if self.ring {
                    (i + len - shift % len) % len
                } else {
                    continue;
                };
                self.left[i] += dry_r[from] * gain * amount;
                self.right[i] += dry_l[from] * gain * amount;
            }
        }
    }

    /// Записывает WAV; `peak` — громкость самого громкого места.
    pub fn save(&self, path: &Path, peak: f32) -> Result<()> {
        let top = self.left.iter().chain(&self.right).fold(1e-6f32, |m, v| m.max(v.abs()));
        let mut pcm = Vec::with_capacity(self.left.len() * 4);
        for (l, r) in self.left.iter().zip(&self.right) {
            for v in [l, r] {
                pcm.extend(((v / top * peak * 32_767.0) as i16).to_le_bytes());
            }
        }
        let mut wav = Vec::with_capacity(pcm.len() + 44);
        wav.extend(b"RIFF");
        wav.extend((36 + pcm.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend((RATE as u32).to_le_bytes());
        wav.extend((RATE as u32 * 4).to_le_bytes());
        wav.extend(4u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((pcm.len() as u32).to_le_bytes());
        wav.extend(pcm);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, wav)?;
        Ok(())
    }
}
