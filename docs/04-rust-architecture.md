# 04. Архитектура `zuma-rs` на Rust (Edition 2024)

Этот документ задаёт целевую архитектуру **clean-room реализации `zuma-rs`** на современном **Rust (Edition 2024)**. Цель — не построчный перевод C-кода [`Zuma-Deluxe-HD`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD), а чистая, безопасная, детерминированная и легко тестируемая система, в которой классы ошибок C-версии исключены на уровне типов и владения.

---

## 1. Шесть главных архитектурных принципов

1. **Изолированное детерминированное ядро симуляции (`zuma-sim`) на `100 Гц`**:
   - Игровая логика (`Board`, `CurveState`, `Ball`, `Bullet`, `Frog`, `Coin`, бонусы, очки, правила Adventure/Gauntlet) полностью отвязана от окна, GPU, аудио и файловой системы.
   - Время поступает только через явные вызовы `board.tick(&input, &mut events)` с фиксированным шагом `10 мс` (`1/100 с`). Главный цикл использует классический `accumulator` (с ограничением `dt <= 0.1 s` от spiral-of-death) и передаёт фактор интерполяции `alpha ∈ [0.0, 1.0)` в рендер для идеальной плавности на `60/120/144/240 Гц`.
   - ГСЧ — явный `ChaCha8Rng` (`rand_chacha`) внутри состояния партии (никакого глобального `srand`/`rand`): при одном `seed` и последовательности действий партия воспроизводится бит-в-бит.

2. **Канонические координаты симуляции `640 × 480` -> Слой презентации (`16:9 HD` и `4:3`)**:
   - Вся физика, `.dat` кривые, параметры `levels.xml`, хитбоксы (`R = 16`, `Bomb = 122`, `Coin = 36`) и скорости живут строго в каноническом пространстве **`640 × 480`**.
   - Преобразование в экранные пиксели и обратно сосредоточено в одном модуле `ViewportTransform`:
     - **HD 16:9 (`1280 × 720`, как в `Zuma-Deluxe-HD`)**: `offset_x = 104.0` (единый для **всех** сущностей, включая лягушку — без C-бага `+106`!), `scale = 1.5`: `screen_x = (sim_x + 104.0) * 1.5`, `screen_y = sim_y * 1.5`.
     - **Классика 4:3 (`640 × 480`)**: `offset_x = 0.0`, `scale = 1.0` -> letterbox/pillarbox в окно.
   - Обратное преобразование мыши (`screen_to_sim`) использует ту же `ViewportTransform` — корректное попадание курсора при любом ресайзе, соотношении сторон и HiDPI.

3. **Безопасная цепочка шаров без сырых указателей и фиксированных C-массивов**:
   - Вместо фиксированного массива `Ball[256]` (с риском переполнения) или связного списка с перекрёстными указателями, `CurveState` хранит шары в плотном упорядоченном **`Vec<Ball>`** (кэш-локально, `O(1)` индексация соседей `balls[i-1]` / `balls[i+1]`, отсутствие `Rc<RefCell<...>>`). При типичной длине цепочки 50–150 шаров `Vec::insert`/`drain` занимает наносекунды.
   - Каждому шару при спавне выдаётся уникальный монотонный **`BallId(u64)`**.
   - Плавновстраиваемая пуля (`MergingBullet`) ссылается на целевой шар через **`target: BallId`** и `InsertSide::Before | InsertSide::After`, а не через индекс. Если целевой шар был уничтожен бомбой до окончания `merge`, пуля безопасно находит ближайшего живого соседа или корректно завершает вставку без паники.

4. **Предвычисленная кривая `CurvePath` (`O(1)` вместо `O(N · L)`)**:
   - При загрузке `.dat` все дельты `v2` (`dx as f32 * 0.01`, `dy as f32 * 0.01`) **один раз** суммируются в `Vec<WayPoint>` с готовыми полями `(pos, tangent, angle_rad, in_tunnel, priority)`.
   - Получение позиции и касательной для произвольного дробного `wp: f32` выполняется за **`O(1)`** через `lerp` двух соседних точек (устраняет `O(N · L)` цикл из `BallChain.c`).

5. **Развязка симуляции, аудио и VFX через поток событий (`Vec<SimEvent>`)**:
   - `zuma-sim` не вызывает аудио и не мутирует рендер-анимации внутри `draw()` (устраняет баг двойного тика анимации монеты в `Zuma-Deluxe-HD`).
   - Вместо этого `board.tick(...)` возвращает строго типизированные события `SimEvent` (`BallFired`, `BallsExploded`, `PowerUpActivated`, `RequestMusic`, `WarningPulse` и т. д.). Аудио-слой вычисляет по `pos.x` стерео-панорамирование, а рендер спавнит частицы, вспышки и плавающий текст.

6. **Универсальный загрузчик ассетов (`AssetPack`)**:
   - Поддерживает внешнюю папку ресурсов `--assets-dir` / `ZUMA_ASSETS_DIR` с регистронезависимым поиском путей (фикс `Blackswirley/` на Linux) и автодетектом профиля:
     - **HD-профиль** (`images/gameobjects.png`, `1280×720` фоны, `image-top` PNG-туннели, упрощённые `.txt` шрифты);
     - **Классический профиль** (`properties/resources.xml`, `.jpg`/`.gif` + `_*.gif` альфа-маски, `<Cutout>`, многослойные шрифты).

---

## 2. Структура проекта (Cargo Workspace)

Разделение на три крейта гарантирует на этапе компиляции, что парсеры и симуляция не зависят от графики и аудио:

```text
zuma-rs/
├── Cargo.toml                    # [workspace] members = ["crates/*"]
├── docs/                         # Документация проекта
└── crates/
    ├── zuma-formats/             # Чистый Rust (без GPU/Audio):
    │   └── src/
    │       ├── curve.rs          # Парсер бинарного формата CURV v1/v2 (.dat)
    │       ├── levels_xml.rs     # Полный парсер levels.xml (Graphics, Settings, Progressions)
    │       ├── resources_xml.rs  # Парсер properties/resources.xml (опциональный классический профиль)
    │       ├── font.rs           # Парсеры HD .txt и многослойных bitmap-шрифтов
    │       └── hd_compat.rs      # Импорт settings.txt и progress.bin из Zuma-Deluxe-HD
    │
    ├── zuma-sim/                 # Чистое 100 Hz headless-ядро симуляции:
    │   └── src/
    │       ├── types.rs          # BallId, BallColor, PowerUpKind, SimEvent, GameMode, Rank
    │       ├── rng.rs            # ChaCha8Rng + генератор цветов (repeat / single)
    │       ├── curve_state.rs    # Цепочка шаров, скорость, инерция, suction, recoil, anti-stall
    │       ├── bullet.rs         # Полёт, коллизия, векторная сторона вставки, плавный merge
    │       ├── frog.rs           # Прицеливание, выстрел, swap, гистограмма живых цветов
    │       ├── powerups.rs       # Спавн и эффекты Bomb, Slow, Accuracy, Backwards
    │       ├── coin.rs           # TreasurePoint с проверкой dist1/dist2, хитбокс R=36
    │       ├── scoring.rs        # Match, Combo, Chain, Gap, Ace Time, Extra Life, Survival
    │       ├── progression.rs    # Adventure (13 стадий, 76 уровней) и Gauntlet (Rabbit..SunGod)
    │       └── board.rs          # Машина состояний уровня (Intro/Playing/Win/Death/Pause)
    │
    └── zuma-app/                 # Исполняемый бинарник (окно, рендер, аудио, UI, сейвы):
        └── src/
            ├── main.rs           # CLI (--assets-dir, --mode), 100 Hz цикл + интерполяция
            ├── viewport.rs       # 640x480 <-> Screen (16:9 HD +104 * 1.5 / 4:3)
            ├── assets/
            │   ├── mod.rs        # AssetPack, регистронезависимый индекс, автодетект HD/Classic
            │   ├── compose.rs    # Композитинг альфа-масок (alphaimage / alphagrid / Cutout)
            │   └── font_atlas.rs # Отрисовка растровых шрифтов, кернинг, fallback регистра
            ├── render/
            │   ├── mod.rs        # 2D SpriteBatch (поворот, color_mul, color_add, слои, blend)
            │   ├── board_view.rs # Фон, BackgroundAlpha, туннели, шары, лягушка, лазер
            │   └── vfx.rs        # Частицы, искры, взрывы, светлячки, плавающий текст, тряска
            ├── audio/
            │   ├── mod.rs        # Обработка SimEvent, стерео-панорамирование, громкости
            │   ├── sfx.rs        # Преддекодирование 38 .ogg + полифония + pitch
            │   └── music.rs      # Декодер zuma.mo3 (libopenmpt) + кроссфейд + order-переключение
            ├── ui/               # MainMenu, AdventureMap, GauntletScreen, Dialogs, Stats, Credits
            └── save.rs           # Профили, рекорды, автосейв партии (ProjectDirs + serde/ron)
```

```mermaid
flowchart BT
    FMT["zuma-formats\n(CURV, XML, Fonts, Compat)"]
    SIM["zuma-sim\n(100 Hz Headless Core)"]
    APP["zuma-app\n(Window, Render, Audio, UI)"]

    APP --> SIM
    APP --> FMT
    SIM --> FMT
```

---

## 3. Рекомендуемый стек крейтов Rust

### 3.1. Окно и 2D-рендер (два проверенных варианта)

| Вариант | Крейты | Плюсы | Минусы | Рекомендация |
|---|---|---|---|---|
| **A. Нативный современный стек (Рекомендуется)** | `winit` + `wgpu` + `bytemuck` + `glam` | Полный контроль над 2D-батчингом, слоями, `color_mul`/`color_add` и аддитивным свечением; без C-зависимостей для графики; Windows/Linux/macOS/WASM | ~400–600 строк стартового кода инстансированного 2D quad-шейдера | Лучший выбор для продакшн-качества |
| **B. Быстрый прототип** | `macroquad` (или `sdl2` / `ggez`) | Первое окно и спрайты за 30 минут, минимум boilerplate | Меньше контроля над окном и аудио-интеграцией (у `sdl2` — C-зависимость) | Хорош, чтобы быстро увидеть `zuma-sim` в действии |

> Для 2D-игры класса Zuma весь рендер на `wgpu` — это **один** инстансированный quad-пайплайн с позицией, поворотом, масштабом, UV-прямоугольником, `color_mul` и `color_add` + 2 blend-состояния (`AlphaBlend` и `Additive`).

### 3.2. Парсинг, графика, аудио и системные крейты

| Подсистема | Крейты | Обоснование |
|---|---|---|
| XML (`levels.xml`, `resources.xml`) | **`quick-xml`** (или нормализация дубликатов атрибутов + `roxmltree`) | `levels.xml` содержит повторяющийся атрибут `repeat` в одном теге (`level1`, `lvl11`, `lvl12`); `quick-xml` легко и без ошибок обрабатывает это потоково |
| Изображения (`.png`, `.jpg`, `.gif`) | **`image`** (`png`, `jpeg`, `gif`) | Чистый Rust, заменяет `stb_image`, поддерживает GIF для классических масок |
| Математика | **`glam`** (`Vec2`, `Mat3`) | Стандарт экосистемы Rust gamedev |
| Детерминированный ГСЧ | **`rand` + `rand_chacha`** | Воспроизводимые партии и тесты |
| Сериализация конфигов и сейвов | **`serde` + `ron` / `serde_json`** + **`directories`** | Хранение профилей, настроек и автосейвов в стандартной папке пользователя (`ProjectDirs`), а не в CWD |
| Аудио-микшер + SFX (`.ogg`) | **`kira`** (или `cpal` + `symphonia`/`lewton`) | Из коробки даёт полифонию, pitch (`PlaybackRate = 2^(semitones/12)`), стерео-панорамирование (`Panning`), отдельные треки микшера (`sfx`/`music`) и твины громкости для кроссфейда |
| Музыка `zuma.mo3` (MO3 v3) | **`openmpt`** (Rust bindings к `libopenmpt`) или тонкий `openmpt-sys` FFI | В чистом Rust нет декодера формата MO3 v3 (IT/XM со сжатыми сэмплами); `libopenmpt` — проверенное кроссплатформенное решение (как и в `Zuma-Deluxe-HD`), поддерживает `set_position_order_row(order, 0)` |
| Ошибки и диагностика | **`thiserror`**, **`tracing`**, **`tracing-subscriber`** | Читаемые ошибки парсинга файлов и логика профилирования |

---

## 4. Базовые структуры данных (`zuma-formats` и `zuma-sim`)

### 4.1. Предвычисленная кривая (`zuma-formats/src/curve.rs`)

```rust
use glam::Vec2;

#[derive(Debug, Clone, Copy)]
pub struct WayPoint {
    pub pos: Vec2,         // Координаты в каноническом пространстве 640x480
    pub tangent: Vec2,     // Единичный вектор касательной вдоль пути
    pub angle_rad: f32,    // atan2(tangent.y, tangent.x)
    pub in_tunnel: bool,   // true -> пули игнорируют шар
    pub priority: u8,      // 0 = под перекрытием/туннелем, 1 = над ним
}

#[derive(Debug, Clone)]
pub struct CurvePath {
    pub points: Vec<WayPoint>,
}

impl CurvePath {
    /// O(1) выборка позиции, касательной и флагов по дробной координате пути.
    pub fn sample(&self, wp: f32) -> WayPoint {
        let max_idx = self.points.len().saturating_sub(1);
        let clamped = wp.clamp(0.0, max_idx as f32);
        let i0 = (clamped.floor() as usize).min(max_idx);
        let i1 = (i0 + 1).min(max_idx);
        let t = clamped - i0 as f32;
        let a = self.points[i0];
        let b = self.points[i1];
        WayPoint {
            pos: a.pos.lerp(b.pos, t),
            tangent: a.tangent.lerp(b.tangent, t).normalize_or_zero(),
            angle_rad: a.angle_rad,
            in_tunnel: a.in_tunnel,
            priority: a.priority,
        }
    }

    pub fn len_f32(&self) -> f32 {
        self.points.len().saturating_sub(1) as f32
    }
}
```

### 4.2. Игровые сущности (`zuma-sim`)

```rust
pub const SIM_WIDTH: f32 = 640.0;
pub const SIM_HEIGHT: f32 = 480.0;
pub const SIM_HZ: u32 = 100;
pub const BALL_RADIUS: f32 = 16.0;
pub const BALL_DIAMETER: f32 = 32.0;
pub const BOMB_RADIUS: f32 = 122.0;
pub const COIN_HIT_RADIUS: f32 = 36.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BallId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BallColor {
    Blue = 0,
    Yellow = 1,
    Red = 2,
    Green = 3,
    Purple = 4,
    White = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerUpKind {
    Bomb = 0,
    Slow = 1,
    Accuracy = 2,
    Backwards = 3,
}

#[derive(Debug, Clone, Copy)]
pub struct PowerUpState {
    pub kind: PowerUpKind,
    pub timer: u16, // 0..100 fade-in, 100..2100 active (20s), 2100..2200 fade-out
}

#[derive(Debug, Clone)]
pub struct Ball {
    pub id: BallId,
    pub color: BallColor,
    pub way_point: f32,
    pub collides_with_prev: bool,
    pub power_up: Option<PowerUpState>,
    pub suck_count: u16,           // Шаг притяжения = suck_count >> 3
    pub combo_count: u8,
    pub explode_ticks: Option<u8>, // Some(0..40) во время взрыва
    pub gap_bonus: u32,
    pub gap_count: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertSide {
    Before, // Ближе к хвосту (меньший way_point)
    After,  // Ближе к черепу (больший way_point)
}

#[derive(Debug, Clone)]
pub struct MergingBullet {
    pub color: BallColor,
    pub target: BallId,
    pub side: InsertSide,
    pub hit_pos: Vec2,
    pub hit_percent: f32, // 0.0 -> 1.0 с шагом desc.merge_speed (0.05)
    pub gap_bonus: u32,
    pub gap_count: u8,
}

#[derive(Debug, Clone)]
pub struct CurveState {
    pub path: CurvePath,
    pub desc: CurveDesc,
    /// Строго упорядочено по возрастанию way_point: [0] = хвост (вход), last = голова (у черепа).
    pub balls: Vec<Ball>,
    pub merging: Vec<MergingBullet>,
    pub cur_speed: f32,
    pub acc_accum: f32,
    pub stop_ticks: u16,
    pub slow_ticks: u16,
    pub backward_ticks: u16,
    pub recoil_ticks: u16,
    pub recoil_speed: f32,
    pub last_powerup_tick: [u32; 4],
    pub total_spawned: u32,
    pub have_reached_target: bool,
    pub target_reached_tick: Option<u32>, // Для Anti-Stall через 3000 тиков
    pub in_danger: bool,
}
```

### 4.3. Поток событий симуляции (`SimEvent`)

```rust
#[derive(Debug, Clone)]
pub enum SimEvent {
    BallFired { pos: Vec2, color: BallColor },
    BallSwapped,
    BallMerged { pos: Vec2 },
    BallsCollided { pos: Vec2 },
    BallsExploded { pos: Vec2, color: BallColor, count: usize, combo: u8 },
    ChainBonus { pos: Vec2, chain: u32, bonus: u32 },
    GapBonus { pos: Vec2, gaps: u8, bonus: u32 },
    PowerUpActivated { pos: Vec2, kind: PowerUpKind },
    CoinSpawned { pos: Vec2 },
    CoinCollected { pos: Vec2, points: u32 },
    CoinVanished { pos: Vec2 },
    ZumaBarFilled,
    ExtraLifeAwarded,
    WarningPulse { pos: Vec2, urgency: f32 },
    DangerStateChanged { in_danger: bool },
    LevelWon { is_survival_rank_up: bool },
    LifeLost,
    GameOver,
    RequestMusic { order: u32, loop_track: bool, cooldown_ms: u32 },
}
```

Благодаря разделению `zuma-sim` / `zuma-app` вся игровая физика и экономика очков тестируются за миллисекунды через обычный `cargo test` без окна и звукового устройства.
