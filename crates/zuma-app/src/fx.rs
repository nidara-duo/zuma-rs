//! Эффекты: всплывающие надписи, искры, салют и снег. Координаты экранные.

use macroquad::prelude::*;
use macroquad::rand::gen_range;

use crate::assets::Textures;
use crate::ui::{LABEL_SIZES, Ui, fade, sprite};

pub const TINTS: [Color; 6] = [
    Color::new(0.0, 0.75, 1.0, 1.0),
    Color::new(0.1, 1.0, 0.25, 1.0),
    Color::new(1.0, 0.95, 0.1, 1.0),
    Color::new(1.0, 0.32, 0.25, 1.0),
    Color::new(1.0, 0.4, 1.0, 1.0),
    Color::new(1.0, 0.95, 0.85, 1.0),
];

struct Label {
    text: String,
    pos: Vec2,
    size: f32,
    color: Color,
    age: f32,
    life: f32,
}

struct Spark {
    pos: Vec2,
    vel: Vec2,
    color: Color,
    size: f32,
    age: f32,
    life: f32,
    gravity: f32,
}

struct Blast {
    pos: Vec2,
    age: f32,
}

#[derive(Default)]
pub struct Fx {
    labels: Vec<Label>,
    sparks: Vec<Spark>,
    blasts: Vec<Blast>,
    shake: f32,
}

impl Fx {
    pub fn label(&mut self, text: impl Into<String>, pos: Vec2, size: f32, color: Color) {
        let text = text.into();
        let size = LABEL_SIZES.into_iter().find(|s| *s >= size).unwrap_or(LABEL_SIZES[6]);
        // Примерная ширина строки: точная здесь не нужна.
        let width = |text: &str, size: f32| text.chars().count() as f32 * size * 0.42;
        let half = width(&text, size) / 2.0;
        let mut pos = vec2(pos.x.clamp(40.0 + half, 1240.0 - half), pos.y.clamp(108.0, 645.0));
        // Соседние надписи не накладываем друг на друга.
        let clash = |l: &Label, pos: Vec2| {
            let near = (l.pos - pos).abs();
            l.age < 0.9 && near.x < half + width(&l.text, l.size) / 2.0 && near.y < (size + l.size) * 0.42
        };
        for _ in 0..8 {
            if !self.labels.iter().any(|l| clash(l, pos)) {
                break;
            }
            pos.y += if pos.y > 600.0 { -90.0 } else { 26.0 };
        }
        self.labels.push(Label { text, pos, size, color, age: 0.0, life: 1.5 });
    }

    pub fn burst(&mut self, pos: Vec2, color: Color, count: usize, speed: f32) {
        for _ in 0..count {
            let dir = Vec2::from_angle(gen_range(0.0, std::f32::consts::TAU));
            self.sparks.push(Spark {
                pos,
                vel: dir * gen_range(0.25, 1.0) * speed,
                color,
                size: gen_range(5.0, 12.0),
                age: 0.0,
                life: gen_range(0.35, 0.8),
                gravity: 160.0,
            });
        }
    }

    /// Огонёк, бегущий по пути в начале и в конце уровня.
    pub fn trail(&mut self, pos: Vec2, color: Color) {
        let drift = Vec2::from_angle(gen_range(0.0, std::f32::consts::TAU)) * 18.0;
        self.sparks.push(Spark {
            pos,
            vel: drift,
            color,
            size: gen_range(12.0, 22.0),
            age: 0.0,
            life: 0.7,
            gravity: 0.0,
        });
    }

    pub fn blast(&mut self, pos: Vec2) {
        self.blasts.push(Blast { pos, age: 0.0 });
    }

    pub fn shake(&mut self, power: f32) {
        self.shake = self.shake.max(power);
    }

    pub fn firework(&mut self) {
        let pos = vec2(gen_range(140.0, 1140.0), gen_range(90.0, 380.0));
        let color = TINTS[gen_range(0, TINTS.len())];
        let speed = gen_range(190.0, 330.0);
        for k in 0..70 {
            let dir = Vec2::from_angle(k as f32 / 70.0 * std::f32::consts::TAU);
            self.sparks.push(Spark {
                pos,
                vel: dir * speed * gen_range(0.55, 1.0),
                color,
                size: gen_range(8.0, 15.0),
                age: 0.0,
                life: gen_range(0.9, 1.7),
                gravity: 110.0,
            });
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.shake = (self.shake - dt * 22.0).max(0.0);
        for l in &mut self.labels {
            l.age += dt;
            l.pos.y = (l.pos.y - 34.0 * dt).max(74.0);
        }
        self.labels.retain(|l| l.age < l.life);
        for s in &mut self.sparks {
            s.age += dt;
            s.pos += s.vel * dt;
            s.vel *= 1.0 - 1.6 * dt;
            s.vel.y += s.gravity * dt;
        }
        self.sparks.retain(|s| s.age < s.life);
        for b in &mut self.blasts {
            b.age += dt;
        }
        self.blasts.retain(|b| b.age < 0.55);
    }

    pub fn shake_offset(&self) -> Vec2 {
        if self.shake <= 0.0 {
            return Vec2::ZERO;
        }
        vec2(gen_range(-1.0, 1.0), gen_range(-1.0, 1.0)) * self.shake
    }

    pub fn draw(&self, tex: &Textures) {
        for b in &self.blasts {
            let frame = (b.age / 0.55 * 17.0).floor();
            let src = Rect::new(528.0, frame * 130.0, 100.0, 130.0);
            sprite(&tex.objects, src, b.pos, vec2(150.0, 195.0), 0.0, WHITE);
        }
        let glow = Rect::new(0.0, 0.0, 64.0, 64.0);
        for s in &self.sparks {
            let k = 1.0 - s.age / s.life;
            sprite(&tex.glow, glow, s.pos, Vec2::splat(s.size * (0.6 + k)), 0.0, fade(s.color, k));
            sprite(&tex.glow, glow, s.pos, Vec2::splat(s.size * 0.45), 0.0, fade(WHITE, k));
        }
    }

    pub fn draw_labels(&self, ui: &Ui) {
        for l in &self.labels {
            let appear = (l.age / 0.12).min(1.0);
            let alpha = ((l.life - l.age) / 0.4).min(1.0);
            let zoom = 0.6 + 0.4 * appear;
            ui.zoomed_banner(&l.text, l.pos, l.size, zoom, fade(l.color, alpha));
        }
    }
}

struct Flake {
    pos: Vec2,
    depth: f32,
    phase: f32,
}

/// Падающий снег. Ближние снежинки крупнее и быстрее.
pub struct Snow {
    flakes: Vec<Flake>,
    time: f32,
}

impl Snow {
    pub fn new(count: usize) -> Self {
        let flakes = (0..count)
            .map(|_| Flake {
                pos: vec2(gen_range(0.0, 1280.0), gen_range(0.0, 720.0)),
                depth: gen_range(0.0, 1.0),
                phase: gen_range(0.0, 6.0),
            })
            .collect();
        Self { flakes, time: 0.0 }
    }

    pub fn update(&mut self, dt: f32) {
        self.time += dt;
        for f in &mut self.flakes {
            f.pos.y += (26.0 + 60.0 * f.depth) * dt;
            f.pos.x += (self.time * 0.7 + f.phase).sin() * 18.0 * dt;
            if f.pos.y > 740.0 {
                f.pos = vec2(gen_range(0.0, 1280.0), -20.0);
            }
        }
    }

    pub fn draw(&self, tex: &Textures, alpha: f32) {
        for f in &self.flakes {
            let size = 5.0 + 17.0 * f.depth * f.depth;
            let turn = self.time * (0.3 + 0.5 * f.depth) + f.phase;
            let color = Color::new(1.0, 1.0, 1.0, alpha * (0.35 + 0.55 * f.depth));
            sprite(&tex.flake, Rect::new(0.0, 0.0, 64.0, 64.0), f.pos, Vec2::splat(size), turn, color);
        }
    }
}
