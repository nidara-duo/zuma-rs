//! Музыкальная шкатулка: «В лесу родилась ёлочка» (мелодия Л. К. Бекмана)
//! в собственной аранжировке. Синтез целиком наш, сэмплов нет.

use std::f32::consts::TAU;
use std::fs;
use std::path::Path;

use crate::Result;

const RATE: usize = 44_100;
const BPM: f32 = 104.0;
/// Долей в одном куплете: 8 тактов по 4.
const VERSE: usize = 32;

/// Мелодия: (нота MIDI, длина в долях). Затакт «В ле-» стоит последним:
/// трек зациклен, и он звучит перед началом куплета.
const MELODY: [(u8, f32); 28] = [
    (81, 1.0), (81, 1.0), (79, 1.0), (81, 1.0), (77, 1.0), (72, 1.0), (72, 1.0), (72, 1.0),
    (81, 1.0), (81, 1.0), (82, 1.0), (79, 1.0), (84, 3.0), (72, 1.0),
    (74, 1.0), (74, 1.0), (82, 1.0), (82, 1.0), (81, 1.0), (79, 1.0), (77, 1.0), (72, 1.0),
    (81, 1.0), (81, 1.0), (79, 1.0), (81, 1.0), (77, 3.0), (72, 1.0),
];

/// Аккорд на каждую половину такта.
const CHORDS: [[u8; 3]; 16] = {
    const F: [u8; 3] = [53, 57, 60];
    const C: [u8; 3] = [48, 52, 58];
    const B: [u8; 3] = [46, 50, 53];
    [F, F, F, F, F, C, C, C, B, B, F, F, F, C, F, C]
};

struct Mix {
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Mix {
    /// Хвосты заворачиваются в начало — петля получается бесшовной.
    fn add(&mut self, at: usize, value: f32, pan: f32) {
        let i = at % self.left.len();
        self.left[i] += value * (1.0 - pan).min(1.0);
        self.right[i] += value * (1.0 + pan).min(1.0);
    }

    fn bell(&mut self, beat: f32, note: u8, volume: f32, decay: f32, pan: f32) {
        let start = (beat * 60.0 / BPM * RATE as f32) as usize;
        let freq = 440.0 * 2f32.powf((f32::from(note) - 69.0) / 12.0);
        // Обертоны язычка шкатулки: чем выше, тем быстрее гаснут.
        let partials = [(1.0, 1.0, 1.0), (2.0, 0.28, 1.7), (3.01, 0.12, 2.6), (6.27, 0.10, 6.0)];
        for n in 0..(RATE as f32 * decay * 5.0) as usize {
            let t = n as f32 / RATE as f32;
            let attack = (t / 0.002).min(1.0);
            let wave: f32 = partials
                .iter()
                .filter(|(k, ..)| freq * k < 16_000.0)
                .map(|(k, a, d)| a * (TAU * freq * k * t).sin() * (-t * d / decay).exp())
                .sum();
            self.add(start + n, wave * attack * volume, pan);
        }
    }

    /// Бубенцы: короткий шумовой всплеск с высоким звоном.
    fn jingle(&mut self, beat: f32, volume: f32) {
        let start = (beat * 60.0 / BPM * RATE as f32) as usize;
        let mut seed = 0x9E37_79B9_u32 ^ start as u32;
        let mut last = 0.0;
        for n in 0..RATE / 6 {
            let t = n as f32 / RATE as f32;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let high = noise - last;
            last = noise;
            let ring = (TAU * 5230.0 * t).sin() + (TAU * 6710.0 * t).sin() + (TAU * 8120.0 * t).sin();
            self.add(start + n, (high * 0.5 + ring * 0.25) * (-t * 34.0).exp() * volume, 0.25);
        }
    }

    /// Мягкое эхо небольшой комнаты.
    fn echo(&mut self) {
        let len = self.left.len();
        let (dry_l, dry_r) = (self.left.clone(), self.right.clone());
        for (ms, gain) in [(83, 0.22), (137, 0.17), (211, 0.12), (307, 0.08), (433, 0.05)] {
            let shift = RATE * ms / 1000;
            for i in 0..len {
                let from = (i + len - shift) % len;
                self.left[i] += dry_r[from] * gain;
                self.right[i] += dry_l[from] * gain;
            }
        }
    }
}

fn render() -> Mix {
    const VERSES: usize = 4;
    let len = ((VERSES * VERSE) as f32 * 60.0 / BPM * RATE as f32) as usize;
    let mut mix = Mix { left: vec![0.0; len], right: vec![0.0; len] };
    for verse in 0..VERSES {
        let from = (verse * VERSE) as f32;
        // Третий куплет — на октаву выше, последний — в два голоса.
        let lift = if verse == 2 { 12 } else { 0 };
        let mut beat = from;
        for (note, dur) in MELODY {
            mix.bell(beat, note + lift, 0.30, 0.55, 0.12);
            if verse == 3 {
                mix.bell(beat, note + 12, 0.11, 0.4, -0.3);
            }
            beat += dur;
        }
        for (half, chord) in CHORDS.iter().enumerate() {
            let at = from + half as f32 * 2.0;
            mix.bell(at, chord[0], 0.20, 0.9, -0.15);
            if verse == 0 {
                mix.bell(at + 1.0, chord[2], 0.09, 0.6, -0.25);
                continue;
            }
            for (k, step) in [1, 2, 1].into_iter().enumerate() {
                let offbeat = 0.5 * (k + 1) as f32;
                mix.bell(at + offbeat, chord[step] + 12, 0.085, 0.45, -0.35);
            }
        }
        if verse % 2 == 1 {
            for beat in 0..VERSE {
                mix.jingle(from + beat as f32, 0.05);
                mix.jingle(from + beat as f32 + 0.5, 0.025);
            }
        }
    }
    mix.echo();
    mix
}

pub fn build(dir: &Path) -> Result<()> {
    let mix = render();
    let peak = mix.left.iter().chain(&mix.right).fold(0f32, |m, v| m.max(v.abs()));
    let mut pcm = Vec::with_capacity(mix.left.len() * 4);
    for (l, r) in mix.left.iter().zip(&mix.right) {
        for v in [l, r] {
            pcm.extend(((v / peak * 0.85 * 32_767.0) as i16).to_le_bytes());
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
    fs::create_dir_all(dir)?;
    fs::write(dir.join("yolochka.wav"), wav)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verse_is_exactly_eight_bars() {
        let beats: f32 = MELODY.iter().map(|(_, d)| d).sum();
        assert_eq!(beats, VERSE as f32);
        assert_eq!(CHORDS.len() * 2, VERSE);
    }
}
