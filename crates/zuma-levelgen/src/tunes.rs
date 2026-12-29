//! Музыка храма: семь собственных тем для барабанов, маримбы, флейты и хора.
//! Мелодии записаны ступенями минорной пентатоники.

use std::path::Path;

use crate::synth::*;
use crate::{Result, run_parallel};

/// Нота по ступени пентатоники (0 — тоника, 5 — она же октавой выше).
fn degree(root: f32, step: i32) -> f32 {
    const SCALE: [f32; 5] = [0.0, 3.0, 5.0, 7.0, 10.0];
    root + SCALE[step.rem_euclid(5) as usize] + 12.0 * step.div_euclid(5) as f32
}

/// Пауза в мелодии.
const REST: i32 = i32::MIN;

/// Мелодия: (ступень, длина в долях).
type Line = &'static [(i32, f32)];

struct Song {
    mix: Stereo,
    beat: f32,
    root: f32,
}

impl Song {
    fn new(bpm: f32, bars: usize, root: f32, ring: bool, tail: f32) -> Self {
        let beat = 60.0 / bpm;
        Self { mix: Stereo::new(bars as f32 * 4.0 * beat + tail, ring), beat, root }
    }

    fn hit(&mut self, beat: f32, sound: &[f32], pan: f32) {
        self.mix.add(beat * self.beat, sound, pan);
    }

    fn flute(&mut self, from: f32, line: Line, octave: f32, volume: f32) {
        let mut at = from;
        for &(step, len) in line {
            if step != REST {
                let note = degree(self.root, step) + octave;
                self.hit(at, &flute(note, len * self.beat * 0.92, volume), 0.18);
            }
            at += len;
        }
    }

    fn mallets(&mut self, from: f32, line: Line, octave: f32, volume: f32) {
        let mut at = from;
        for &(step, len) in line {
            if step != REST {
                self.hit(at, &marimba(degree(self.root, step) + octave, volume), -0.22);
            }
            at += len;
        }
    }

    /// Перебор маримбы восьмыми: `shape` — ступени относительно баса такта.
    fn arpeggio(&mut self, bar: usize, bass: i32, shape: &[i32; 8], volume: f32) {
        for (k, s) in shape.iter().enumerate() {
            let accent = if k % 4 == 0 { 1.0 } else { 0.72 };
            let note = degree(self.root, bass + s) + 12.0;
            self.hit(bar as f32 * 4.0 + k as f32 * 0.5, &marimba(note, volume * accent), if k % 2 == 0 { -0.3 } else { 0.3 });
        }
    }

    fn bass(&mut self, bar: usize, bass: i32, beats: &[f32], volume: f32) {
        for b in beats {
            self.hit(bar as f32 * 4.0 + b, &marimba(degree(self.root, bass) - 12.0, volume), 0.0);
        }
    }

    /// Рисунок на такт из 16 шагов: `x` — удар, `o` — тише, прочее — пауза.
    fn beat(&mut self, bar: usize, pattern: &str, sound: impl Fn(f32) -> Vec<f32>, pan: f32) {
        for (k, ch) in pattern.chars().enumerate() {
            let volume = match ch {
                'x' => 1.0,
                'o' => 0.5,
                _ => continue,
            };
            self.hit(bar as f32 * 4.0 + k as f32 * 0.25, &sound(volume), pan);
        }
    }

    fn pad(&mut self, bar: usize, bars: f32, bass: i32, volume: f32) {
        let secs = bars * 4.0 * self.beat * 1.25;
        let notes = [degree(self.root, bass), degree(self.root, bass + 3), degree(self.root, bass + 5)];
        self.hit(bar as f32 * 4.0, &choir(&notes, secs, U, O, volume), 0.0);
    }

    fn low(&mut self, bar: usize, pattern: &str, volume: f32) {
        self.beat(bar, pattern, |v| drum(66.0, 0.26, 0.7, volume * v), 0.0);
    }

    fn high(&mut self, bar: usize, pattern: &str, volume: f32) {
        self.beat(bar, pattern, |v| drum(172.0, 0.10, 1.0, volume * v), 0.28);
    }

    fn seeds(&mut self, bar: usize, pattern: &str, volume: f32) {
        self.beat(bar, pattern, |v| shaker(volume * v, bar as u32), -0.4);
    }

    fn finish(mut self, echo: f32) -> Stereo {
        self.mix.echo(echo);
        self.mix
    }
}

const WAVE: [i32; 8] = [0, 2, 3, 5, 3, 2, 3, 2];
const HOPS: [i32; 8] = [0, 3, 5, 3, 6, 5, 3, 2];
const LOW: &str = "x.....x.x.......";
const LOW_BUSY: &str = "x..x..x.x...x.x.";
const HIGH: &str = "....x..o....x.o.";
const HIGH_BUSY: &str = "..o.x.oo..o.x.xo";
const SEEDS: &str = "x.o.x.o.x.o.x.o.";

/// Обычная игра: спокойный шаг, мелодия вступает, уходит и возвращается.
fn game() -> Stereo {
    const BASS: [i32; 8] = [0, 0, -2, -2, 1, 1, -1, 0];
    const A: Line = &[
        (5, 1.5), (7, 0.5), (8, 2.0), (7, 1.0), (6, 0.5), (5, 0.5), (3, 2.0),
        (3, 1.5), (5, 0.5), (6, 1.0), (5, 1.0), (3, 1.0), (2, 1.0), (3, 2.0),
        (6, 1.5), (7, 0.5), (8, 1.0), (10, 1.0), (8, 1.0), (7, 1.0), (6, 2.0),
        (5, 1.0), (6, 0.5), (5, 0.5), (3, 1.0), (2, 1.0), (0, 3.0), (REST, 1.0),
    ];
    const B: Line = &[
        (REST, 1.0), (8, 0.5), (8, 0.5), (10, 1.0), (8, 1.0), (7, 0.5), (8, 0.5), (7, 0.5), (5, 0.5), (6, 2.0),
        (REST, 1.0), (6, 0.5), (6, 0.5), (8, 1.0), (6, 1.0), (5, 0.5), (6, 0.5), (5, 0.5), (3, 0.5), (5, 2.0),
        (REST, 1.0), (8, 0.5), (8, 0.5), (10, 1.0), (11, 1.0), (10, 1.0), (8, 1.0), (7, 2.0),
        (6, 1.0), (5, 1.0), (3, 1.0), (2, 1.0), (0, 4.0),
    ];
    let mut s = Song::new(100.0, 32, 57.0, true, 0.0);
    for bar in 0..32 {
        let (part, bass) = (bar / 8, BASS[bar % 8]);
        s.arpeggio(bar, bass, if part % 2 == 0 { &WAVE } else { &HOPS }, 0.20);
        s.bass(bar, bass, &[0.0, 1.5, 2.5], 0.36);
        let turn = bar % 8 == 7;
        s.low(bar, if turn { LOW_BUSY } else { LOW }, 0.42);
        if part > 0 {
            s.high(bar, if turn || part == 2 { HIGH_BUSY } else { HIGH }, 0.17);
        }
        s.seeds(bar, SEEDS, 0.10);
    }
    s.flute(32.0, A, 12.0, 0.15);
    s.mallets(64.0, B, 12.0, 0.30);
    s.flute(96.0, A, 12.0, 0.15);
    s.mallets(96.0, A, 0.0, 0.18);
    for bar in [16, 20] {
        s.pad(bar, 4.0, BASS[bar % 8], 0.16);
    }
    s.finish(0.75)
}

/// Шары у самой ямы: быстрый пульс и тревожные полутона.
fn danger() -> Stereo {
    const RIFF: Line = &[
        (0, 0.5), (0, 0.5), (3, 0.5), (0, 0.5), (4, 0.5), (3, 0.5), (1, 1.0),
        (0, 0.5), (0, 0.5), (3, 0.5), (0, 0.5), (5, 0.5), (4, 0.5), (3, 1.0),
    ];
    let mut s = Song::new(136.0, 16, 50.0, true, 0.0);
    for bar in 0..16 {
        s.low(bar, "x.x.x.x.x.x.x.xx", 0.50);
        s.high(bar, if bar % 4 == 3 { "x.xxx.xxx.xxxxxx" } else { "..x...x...x..xx." }, 0.24);
        s.seeds(bar, "xoxoxoxoxoxoxoxo", 0.11);
        s.bass(bar, if bar % 4 == 2 { 1 } else { 0 }, &[0.0, 0.5, 1.5, 2.0, 3.0, 3.5], 0.38);
        if bar % 4 == 0 {
            // Полутон между голосами создаёт напряжение.
            let secs = 8.0 * s.beat * 1.1;
            let clash = choir(&[50.0, 57.0, if bar % 8 == 0 { 58.0 } else { 56.0 }], secs, U, A, 0.24);
            s.hit(bar as f32 * 4.0, &clash, 0.0);
        }
    }
    for pass in 0..8 {
        s.mallets(pass as f32 * 8.0, RIFF, if pass % 4 == 3 { 24.0 } else { 12.0 }, 0.32);
    }
    s.finish(0.55)
}

/// Рекорды и справка: медленная флейта над перебором.
fn menu() -> Stereo {
    const BASS: [i32; 8] = [0, -1, 1, 0, -2, -1, 0, 0];
    const AIR: Line = &[
        (5, 3.0), (6, 1.0), (7, 2.0), (6, 1.0), (5, 1.0), (6, 3.0), (3, 1.0), (5, 4.0),
        (3, 3.0), (5, 1.0), (6, 2.0), (5, 1.0), (3, 1.0), (2, 2.0), (3, 2.0), (0, 4.0),
    ];
    const REPLY: Line = &[
        (REST, 2.0), (8, 1.0), (7, 1.0), (6, 2.0), (REST, 2.0), (REST, 2.0), (7, 1.0), (6, 1.0), (5, 2.0), (REST, 2.0),
        (REST, 2.0), (6, 1.0), (5, 1.0), (3, 2.0), (REST, 2.0), (2, 1.0), (3, 1.0), (5, 2.0), (3, 4.0),
    ];
    let mut s = Song::new(84.0, 24, 55.0, true, 0.0);
    for bar in 0..24 {
        let bass = BASS[bar % 8];
        s.arpeggio(bar, bass, &WAVE, 0.24);
        s.bass(bar, bass, &[0.0, 2.0], 0.32);
        s.seeds(bar, "..o...o...o...o.", 0.08);
        if bar >= 8 {
            s.low(bar, "x.........o.....", 0.26);
        }
        if bar % 4 == 0 {
            s.pad(bar, 4.0, bass, 0.15);
        }
    }
    s.flute(32.0, AIR, 12.0, 0.17);
    s.flute(64.0, AIR, 12.0, 0.15);
    s.mallets(64.0, REPLY, 24.0, 0.18);
    s.finish(0.95)
}

/// Выбор стадии: бодрый поход.
fn adventure() -> Stereo {
    const BASS: [i32; 4] = [0, 1, -1, 0];
    const MARCH: Line = &[
        (5, 0.75), (5, 0.25), (6, 0.5), (7, 0.5), (8, 1.0), (7, 1.0), (6, 0.75), (7, 0.25), (6, 0.5), (5, 0.5), (3, 2.0),
        (3, 0.75), (3, 0.25), (5, 0.5), (6, 0.5), (7, 1.0), (6, 1.0), (5, 0.75), (3, 0.25), (2, 0.5), (3, 0.5), (0, 2.0),
    ];
    let mut s = Song::new(112.0, 24, 57.0, true, 0.0);
    for bar in 0..24 {
        let bass = BASS[bar % 4];
        s.low(bar, "x...x.x.x...x...", 0.44);
        s.high(bar, if bar % 4 == 3 { HIGH_BUSY } else { "..x...x...x.x.x." }, 0.20);
        s.seeds(bar, SEEDS, 0.11);
        s.bass(bar, bass, &[0.0, 1.0, 2.0, 3.0], 0.34);
        if bar >= 8 {
            s.arpeggio(bar, bass, &HOPS, 0.15);
        }
    }
    s.mallets(0.0, MARCH, 12.0, 0.32);
    s.flute(16.0, MARCH, 12.0, 0.16);
    s.mallets(32.0, MARCH, 12.0, 0.28);
    s.flute(48.0, MARCH, 24.0, 0.09);
    s.mallets(48.0, MARCH, 12.0, 0.28);
    for (beat, note) in [(64.0, 57.0), (68.0, 60.0), (72.0, 55.0), (76.0, 57.0)] {
        s.hit(beat, &choir(&[note, note + 7.0], 3.4 * s.beat, O, A, 0.30), 0.0);
    }
    s.flute(80.0, MARCH, 12.0, 0.16);
    s.finish(0.7)
}

/// «Игра на рекорд»: азартный ритм почти без мелодии.
fn gauntlet() -> Stereo {
    const BASS: [i32; 4] = [0, 0, -2, -1];
    const HOOK: Line = &[
        (5, 0.5), (REST, 0.5), (5, 0.5), (6, 0.5), (REST, 0.5), (3, 0.5), (5, 1.0),
        (REST, 2.0), (3, 0.5), (2, 0.5), (0, 1.0),
    ];
    let mut s = Song::new(122.0, 24, 52.0, true, 0.0);
    for bar in 0..24 {
        let bass = BASS[bar % 4];
        s.low(bar, if bar % 2 == 0 { "x..x..x...x.x..." } else { LOW_BUSY }, 0.48);
        s.high(bar, if bar % 4 == 3 { "x.xx.xx.x.xxxxxx" } else { "..o.x..x..o.x..o" }, 0.22);
        s.seeds(bar, "xoooxoooxoooxooo", 0.11);
        s.bass(bar, bass + 5, &[0.0, 0.75, 1.5, 2.5, 3.25], 0.32);
        if (8..16).contains(&bar) {
            s.arpeggio(bar, bass, &HOPS, 0.20);
        }
    }
    for pass in 0..12 {
        if pass >= 2 {
            s.mallets(pass as f32 * 8.0, HOOK, if pass % 2 == 0 { 12.0 } else { 24.0 }, 0.28);
        }
    }
    for bar in [16, 18, 20, 22] {
        s.hit(bar as f32 * 4.0, &choir(&[52.0, 59.0], 1.5 * s.beat, O, A, 0.38), 0.0);
        s.hit(bar as f32 * 4.0 + 2.5, &choir(&[55.0, 62.0], 1.2 * s.beat, O, A, 0.34), 0.0);
    }
    s.finish(0.6)
}

fn win() -> Stereo {
    const LINE: Line = &[(5, 0.5), (6, 0.5), (8, 0.5), (10, 1.5), (8, 0.5), (10, 0.5), (11, 0.5), (13, 3.5)];
    let mut s = Song::new(116.0, 2, 57.0, false, 3.2);
    s.mallets(0.0, LINE, 12.0, 0.36);
    s.flute(0.0, LINE, 12.0, 0.17);
    s.low(0, "x.x.x...x.x.x.xx", 0.5);
    s.high(0, HIGH_BUSY, 0.24);
    s.hit(4.5, &choir(&[57.0, 64.0, 69.0, 73.0], 3.0, O, A, 0.6), 0.0);
    s.hit(4.5, &bell(45.0, 2.4, 0.25), 0.0);
    s.hit(4.5, &drum(60.0, 0.5, 1.0, 0.6), 0.0);
    s.finish(1.0)
}

fn game_over() -> Stereo {
    const LINE: Line = &[(8, 1.0), (7, 1.0), (6, 1.0), (5, 1.0), (3, 1.5), (2, 0.5), (0, 3.0)];
    let mut s = Song::new(80.0, 2, 53.0, false, 3.0);
    s.flute(0.0, LINE, 12.0, 0.20);
    s.mallets(0.0, LINE, 0.0, 0.26);
    s.hit(0.0, &choir(&[53.0, 60.0], 3.0, U, O, 0.30), 0.0);
    s.hit(4.0, &choir(&[48.0, 56.0], 2.2, O, U, 0.30), 0.0);
    s.hit(6.0, &choir(&[41.0, 48.0, 56.0], 3.4, O, U, 0.45), 0.0);
    s.hit(6.0, &drum(52.0, 0.7, 0.6, 0.6), 0.0);
    s.finish(1.1)
}

type Maker = fn() -> Stereo;

const LIST: [(&str, Maker); 7] = [
    ("game", game),
    ("danger", danger),
    ("menu", menu),
    ("adventure", adventure),
    ("gauntlet", gauntlet),
    ("win", win),
    ("gameover", game_over),
];

pub fn build(dir: &Path) -> Result<()> {
    run_parallel(
        LIST.iter()
            .map(|(name, make)| {
                let path = dir.join(format!("{name}.wav"));
                Box::new(move || make().save(&path, 0.84)) as Box<dyn FnOnce() -> Result<()> + Send>
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_wraps_by_octaves() {
        assert_eq!(degree(57.0, 0), 57.0);
        assert_eq!(degree(57.0, 5), 69.0);
        assert_eq!(degree(57.0, -1), 55.0);
        assert_eq!(degree(57.0, 7), 74.0);
    }

    /// Петля не должна щёлкать на стыке.
    #[test]
    fn loops_are_seamless() {
        std::thread::scope(|s| {
            for (name, make) in &LIST[..5] {
                s.spawn(move || {
                    let mix = make();
                    let top = mix.left.iter().fold(0f32, |m, v| m.max(v.abs()));
                    let jump = (mix.left[0] - mix.left[mix.left.len() - 1]).abs() / top;
                    assert!(top.is_finite() && jump < 0.12, "{name}: скачок {jump}");
                });
            }
        });
    }
}
