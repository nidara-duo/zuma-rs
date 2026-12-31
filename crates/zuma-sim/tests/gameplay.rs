//! Поведение ядра на синтетических и настоящих уровнях.

use std::sync::Arc;

use glam::Vec2;
use zuma_formats::{CurvePath, Settings, TreasurePoint};
use zuma_sim::bot::Bot;
use zuma_sim::*;

/// Круговая спираль вокруг лягушки длиной около 3000 точек.
fn spiral() -> Arc<CurvePath> {
    let mut raw = Vec::new();
    let (mut angle, mut radius) = (0.0f32, 215.0f32);
    while radius > 95.0 {
        raw.push((Vec2::new(320.0, 240.0) + Vec2::from_angle(angle) * radius, false, 1));
        angle += 1.0 / radius;
        radius -= 0.04;
    }
    Arc::new(CurvePath::from_points(&raw).unwrap())
}

fn def(mode: GameMode, settings: Settings) -> BoardDef {
    BoardDef {
        curves: vec![spiral()],
        frog: Vec2::new(320.0, 240.0),
        treasures: vec![TreasurePoint {
            pos: Vec2::new(20.0, 20.0),
            dist: [Some(0.0), None, None],
        }],
        mode,
        levels: vec![settings],
        bounds: (Vec2::new(-20.0, -20.0), Vec2::new(660.0, 500.0)),
        play_bounds: (Vec2::new(0.0, 24.0), Vec2::new(640.0, 468.0)),
    }
}

/// Настройки, при которых ничего не мешает ручной расстановке шаров.
fn quiet() -> Settings {
    Settings { speed: 0.0, start: 0, power_freq: [0; 4], treasure_freq: 0, ..Settings::default() }
}

const IDLE: Input = Input { aim: Vec2::new(320.0, 0.0), fire: false, swap: false };

fn ball(id: u64, color: Color, wp: f32) -> Ball {
    Ball {
        id: BallId(id),
        color,
        wp,
        prev_wp: wp,
        touching: false,
        power_up: None,
        suck_count: 0,
        combo_count: 0,
        explode_ticks: None,
        gap_bonus: 0,
        gap_count: 0,
    }
}

/// Поле в фазе игры с заданной цепочкой; новые шары не появляются.
fn staged(colors: &[(Color, f32)]) -> Board {
    let mut board = Board::new(&def(GameMode::Practice, quiet()), 0, 1);
    board.phase = Phase::Playing;
    board.curves[0].spawning_stopped = true;
    board.curves[0].balls =
        colors.iter().zip(1000..).map(|(&(c, wp), id)| ball(id, c, wp)).collect();
    for i in 1..board.curves[0].balls.len() {
        let gap = board.curves[0].balls[i].wp - board.curves[0].balls[i - 1].wp;
        board.curves[0].balls[i].touching = gap < 32.5;
    }
    board
}

fn run(board: &mut Board, ticks: usize) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        board.tick(&IDLE, &mut events);
        check_invariants(board);
    }
    events
}

fn check_invariants(board: &Board) {
    for curve in &board.curves {
        for pair in curve.balls.windows(2) {
            assert!(pair[1].wp - pair[0].wp >= 31.9, "шары перекрылись: {pair:?}");
        }
        assert!(curve.balls.iter().all(|b| b.wp.is_finite() && b.color < 6));
        assert!(curve.cur_speed.is_finite() && curve.cur_speed >= 0.0);
    }
    assert!(board.frog.dir.is_normalized());
    let live = board.live_colors();
    if matches!(board.phase, Phase::Playing) && live.contains(&true) {
        assert!(live[board.frog.current as usize] && live[board.frog.next as usize]);
    }
}

fn shoot_at(board: &mut Board, index: usize, offset: f32, color: Color) -> Vec<SimEvent> {
    let curve = &board.curves[0];
    let target = curve.path.sample(curve.balls[index].wp + offset).pos;
    board.frog.current = color;
    let mut events = Vec::new();
    board.tick(&Input { aim: target, fire: true, swap: false }, &mut events);
    events.extend(run(board, 60));
    events
}

#[test]
fn three_in_a_row_explode_and_score() {
    let mut board = staged(&[(0, 900.0), (1, 932.0), (1, 964.0), (2, 996.0)]);
    let events = shoot_at(&mut board, 2, 8.0, 1);
    assert!(events.iter().any(|e| matches!(
        e,
        SimEvent::BallsExploded { count: 3, combo: 0, points: 30, .. }
    )));
    assert_eq!(board.score, 30);
    run(&mut board, 60);
    assert_eq!(board.curves[0].balls.len(), 2);
}

#[test]
fn miss_inserts_ball_and_breaks_chain() {
    let mut board = staged(&[(0, 900.0), (1, 932.0), (2, 964.0)]);
    board.chain = 4;
    shoot_at(&mut board, 1, 8.0, 0);
    let colors: Vec<_> = board.curves[0].balls.iter().map(|b| b.color).collect();
    assert_eq!(colors, [0, 1, 0, 2]);
    assert_eq!(board.chain, 0);
}

#[test]
fn matching_edges_attract_and_make_a_combo() {
    // 0 0 [1 1 1] 0: после взрыва единиц сходятся три нуля.
    let mut board =
        staged(&[(0, 900.0), (0, 932.0), (1, 964.0), (1, 996.0), (0, 1028.0), (2, 1060.0)]);
    let mut events = shoot_at(&mut board, 3, -8.0, 1);
    events.extend(run(&mut board, 200));
    let combos: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            SimEvent::BallsExploded { combo, points, .. } => Some((*combo, *points)),
            _ => None,
        })
        .collect();
    assert_eq!(combos, [(0, 30), (1, 130)]);
    assert_eq!(board.stats.max_combo, 1);
    assert_eq!(board.curves[0].balls.len(), 1);
}

#[test]
fn different_edges_do_not_attract() {
    let mut board = staged(&[(0, 900.0), (1, 1100.0)]);
    run(&mut board, 300);
    assert_eq!(board.curves[0].balls[1].wp, 1100.0);
}

#[test]
fn chain_bonus_starts_at_five() {
    let mut board = staged(&[(0, 900.0), (1, 932.0), (1, 964.0), (2, 996.0)]);
    board.chain = 4;
    let events = shoot_at(&mut board, 2, 8.0, 1);
    assert!(events.iter().any(|e| matches!(e, SimEvent::ChainBonus { chain: 5, bonus: 100, .. })));
    assert_eq!(board.score, 130);
}

#[test]
fn bomb_clears_radius_and_target_ball_loss_is_safe() {
    let mut balls: Vec<_> = (0..12).map(|i| ((i % 2) as Color, 900.0 + i as f32 * 32.0)).collect();
    balls[6].0 = 3;
    balls[7].0 = 3;
    let mut board = staged(&balls);
    board.curves[0].balls[6].power_up =
        Some(PowerUpState { kind: PowerUpKind::Bomb, timer: 500 });
    let events = shoot_at(&mut board, 6, 8.0, 3);
    assert!(events.iter().any(|e| matches!(
        e,
        SimEvent::PowerUpActivated { kind: PowerUpKind::Bomb, .. }
    )));
    run(&mut board, 60);
    assert!(board.curves[0].balls.len() <= 6);
    assert!(board.score > 60);
}

#[test]
fn power_ups_change_the_board() {
    let mut board = staged(&[(1, 932.0), (1, 964.0), (2, 1300.0)]);
    board.settings.speed = 0.5;
    board.curves[0].balls[0].power_up =
        Some(PowerUpState { kind: PowerUpKind::Backwards, timer: 500 });
    board.curves[0].balls[1].power_up =
        Some(PowerUpState { kind: PowerUpKind::Accuracy, timer: 500 });
    shoot_at(&mut board, 1, 8.0, 1);
    assert!(board.accuracy_ticks > 1900);
    while board.curves[0].backward_ticks > 0 {
        run(&mut board, 1);
    }
    let wp = board.curves[0].balls[0].wp;
    assert!((998.0..1002.0).contains(&wp), "откат на 300 пикселей, а шар на {wp}");
}

#[test]
fn slow_motion_quarters_the_speed() {
    let mut board = staged(&[(1, 500.0)]);
    board.settings.speed = 0.8;
    let s = board.settings.clone();
    assert_eq!(board.curves[0].target_speed(&s, false, 0), 0.8);
    board.curves[0].slow_ticks = 800;
    assert_eq!(board.curves[0].target_speed(&s, false, 0), 0.2);
}

#[test]
fn speed_drops_near_the_skull() {
    let mut board = staged(&[(1, 500.0)]);
    board.settings.speed = 0.8;
    let s = board.settings.clone();
    board.curves[0].balls[0].wp = board.curves[0].path.length() - 100.0;
    assert_eq!(board.curves[0].target_speed(&s, false, 0), 0.2);
    board.curves[0].balls[0].wp = board.curves[0].path.length() - 850.0;
    let mid = board.curves[0].target_speed(&s, false, 0);
    assert!((0.4..0.6).contains(&mid), "{mid}");
}

#[test]
fn aiming_at_frog_centre_is_not_nan() {
    let mut board = staged(&[(1, 500.0)]);
    let mut events = Vec::new();
    let input = Input { aim: board.frog.pos, fire: true, swap: false };
    for _ in 0..50 {
        board.tick(&input, &mut events);
        check_invariants(&board);
    }
}

#[test]
fn clearing_the_field_before_target_does_not_hang() {
    let mut board = staged(&[(1, 900.0), (1, 932.0)]);
    board.curves[0].spawning_stopped = false;
    board.settings.speed = 0.5;
    shoot_at(&mut board, 1, 8.0, 1);
    run(&mut board, 400);
    assert!(matches!(board.phase, Phase::Playing));
    assert!(!board.curves[0].balls.is_empty());
}

#[test]
fn win_gives_trail_and_ace_bonus() {
    let mut board = staged(&[(1, 900.0), (1, 932.0)]);
    board.score = 990;
    let mut events = shoot_at(&mut board, 1, 8.0, 1);
    events.extend(run(&mut board, 800));
    let Phase::Won { ace_bonus } = board.phase else { panic!("{:?}", board.phase) };
    assert!(ace_bonus > 20_000);
    let pops = events.iter().filter(|e| matches!(e, SimEvent::TrailPop { .. })).count() as u32;
    assert_eq!(board.score, 990 + 30 + pops * 100 + ace_bonus);
}

#[test]
fn reaching_the_skull_loses_the_level() {
    let mut board = staged(&[(1, 900.0), (2, 932.0)]);
    let end = board.curves[0].path.length();
    board.curves[0].balls[1].wp = end + 1.0;
    let events = run(&mut board, 400);
    assert!(matches!(board.phase, Phase::Lost));
    assert_eq!(events.iter().filter(|e| matches!(e, SimEvent::LevelLost)).count(), 1);
}

#[test]
fn coin_keeps_the_chain() {
    let mut board = staged(&[(1, 900.0)]);
    board.chain = 3;
    board.coin = Some(Coin { pos: Vec2::new(320.0, 100.0), age: 0 });
    let mut events = Vec::new();
    board.tick(&Input { aim: Vec2::new(320.0, 0.0), fire: true, swap: false }, &mut events);
    events.extend(run(&mut board, 40));
    assert!(events.iter().any(|e| matches!(e, SimEvent::CoinCollected { points: 500, .. })));
    assert_eq!(board.chain, 3);
}

#[test]
fn shot_through_a_gap_pays_after_a_match() {
    // Внешний виток с парой, на внутреннем витке перед ней просвет.
    let path = spiral();
    let outer = 700.0;
    let target = path.sample(outer + 16.0).pos;
    let dir = (target - Vec2::new(320.0, 240.0)).normalize();
    let inner = (outer as usize + 800..path.points().len())
        .min_by(|&a, &b| {
            let off = |i: usize| {
                let v = path.points()[i].pos - Vec2::new(320.0, 240.0);
                (v.normalize() - dir).length()
            };
            off(a).total_cmp(&off(b))
        })
        .unwrap() as f32;
    let mut board = staged(&[
        (1, outer),
        (1, outer + 32.0),
        (2, inner - 60.0),
        (3, inner + 60.0),
    ]);
    let events = shoot_at(&mut board, 0, 16.0, 1);
    assert!(
        events.iter().any(|e| matches!(e, SimEvent::GapBonus { gaps: 1, .. })),
        "{events:?}"
    );
}

#[test]
fn survival_ranks_up_and_continues() {
    let mut d = def(GameMode::Survival, quiet());
    d.levels.push(Settings { colors: 5, ..quiet() });
    let mut board = Board::new(&d, 0, 3);
    board.phase = Phase::Playing;
    board.score = 1250;
    let events = run(&mut board, 1);
    assert!(events.iter().any(|e| matches!(e, SimEvent::RankUp { level: 1, bonus: 10_000 })));
    assert_eq!(board.settings.colors, 5);
    assert_eq!(board.gauge_to - board.score, 1250);
    assert!(matches!(board.phase, Phase::Playing));
}

fn play(mode: GameMode, seed: u64, ticks: u32) -> Board {
    let settings = Settings { speed: 0.6, start: 30, ..Settings::default() };
    let mut board = Board::new(&def(mode, settings), 0, seed);
    let mut bot = Bot::new(35);
    let mut events = Vec::new();
    for _ in 0..ticks {
        let input = bot.play(&board);
        board.tick(&input, &mut events);
        check_invariants(&board);
        events.clear();
    }
    board
}

#[test]
fn long_random_games_keep_invariants() {
    std::thread::scope(|s| {
        for seed in 0..8 {
            s.spawn(move || play(GameMode::Survival, seed, 12_500));
        }
    });
}

#[test]
fn spawned_triples_do_not_auto_explode_or_score() {
    // Даём 100% повтора одного цвета: цепочка рождает одинаковые шары подряд,
    // но без выстрелов игрока ни один шар не должен взрываться сам по себе.
    let settings = Settings {
        speed: 0.8,
        start: 10,
        repeat: 100,
        colors: 4,
        power_freq: [0; 4],
        treasure_freq: 0,
        ..Settings::default()
    };
    let mut board = Board::new(&def(GameMode::Practice, settings), 0, 1);
    let mut events = Vec::new();
    // Проходим интро и стартовый выкат, затем даём шарам выезжать ещё 10 секунд без выстрелов.
    for _ in 0..1500 {
        board.tick(&IDLE, &mut events);
        check_invariants(&board);
    }
    assert!(matches!(board.phase, Phase::Playing));
    assert_eq!(board.score, 0, "очки не должны начисляться сами по себе");
    assert_eq!(board.chain, 0);
    assert_eq!(board.stats.balls, 0);
    assert!(
        !events.iter().any(|e| matches!(e, SimEvent::BallsExploded { .. } | SimEvent::BallsCollided { .. })),
        "рождение шаров не должно вызывать взрывы или столкновения: {events:?}"
    );
}

#[test]
fn offscreen_spawn_balls_cannot_be_hit_or_matched() {
    // Путь начинается сверху за экраном (y = -80) и входит в видимую область на y = 24.
    let raw: Vec<_> = (0..400).map(|i| (Vec2::new(320.0, -80.0 + i as f32), false, 1)).collect();
    let path = Arc::new(CurvePath::from_points(&raw).unwrap());
    let board_def = BoardDef {
        curves: vec![path],
        frog: Vec2::new(320.0, 240.0),
        treasures: Vec::new(),
        mode: GameMode::Practice,
        levels: vec![quiet()],
        bounds: (Vec2::new(-124.0, -20.0), Vec2::new(769.0, 500.0)),
        play_bounds: (Vec2::new(-92.0, 24.0), Vec2::new(737.0, 467.0)),
    };
    let mut board = Board::new(&board_def, 0, 1);
    board.phase = Phase::Playing;
    board.curves[0].spawning_stopped = true;
    // Три одинаковых шара стоят выше границы HUD (y = -44, -12, +20 — все < 24).
    board.curves[0].balls = vec![ball(1, 2, 36.0), ball(2, 2, 68.0), ball(3, 2, 100.0)];
    board.curves[0].balls[1].touching = true;
    board.curves[0].balls[2].touching = true;
    board.frog.current = 2;

    // Стреляем прямо вверх в точку появления шаров: пуля должна пролететь мимо.
    let mut events = Vec::new();
    board.tick(&Input { aim: Vec2::new(320.0, 0.0), fire: true, swap: false }, &mut events);
    events.extend(run(&mut board, 100));
    assert_eq!(board.score, 0);
    assert_eq!(board.curves[0].balls.len(), 3);
    assert!(!events.iter().any(|e| matches!(e, SimEvent::BallMerged { .. } | SimEvent::BallsExploded { .. })));

    // Теперь передвинем один шар в видимую зону (y = 32), а два оставим скрытыми (y = -32, 0):
    // выстрел в видимый шар не должен тайно складываться со скрытыми шарами за HUD.
    board.curves[0].balls = vec![ball(1, 2, 48.0), ball(2, 2, 80.0), ball(3, 2, 112.0)];
    board.curves[0].balls[1].touching = true;
    board.curves[0].balls[2].touching = true;
    let events = shoot_at(&mut board, 2, 8.0, 2);
    assert_eq!(board.score, 0);
    assert!(!events.iter().any(|e| matches!(e, SimEvent::BallsExploded { .. })));
    assert_eq!(board.curves[0].balls.len(), 4);
}

#[test]
fn offscreen_balls_disappear_after_gauge_is_full() {
    // Путь начинается сверху за экраном (y = -80) и входит в видимую область на y = 24.
    let raw: Vec<_> = (0..400).map(|i| (Vec2::new(320.0, -80.0 + i as f32), false, 1)).collect();
    let path = Arc::new(CurvePath::from_points(&raw).unwrap());
    let board_def = BoardDef {
        curves: vec![path],
        frog: Vec2::new(320.0, 240.0),
        treasures: Vec::new(),
        mode: GameMode::Practice,
        levels: vec![quiet()],
        bounds: (Vec2::new(-124.0, -20.0), Vec2::new(769.0, 500.0)),
        play_bounds: (Vec2::new(-92.0, 24.0), Vec2::new(737.0, 467.0)),
    };
    let mut board = Board::new(&board_def, 0, 1);
    board.phase = Phase::Playing;
    // Два шара за пределами поля (wp < 0 и y < 24) и один видимый (y = 120).
    board.curves[0].balls = vec![ball(1, 0, -20.0), ball(2, 1, 60.0), ball(3, 2, 200.0)];
    board.curves[0].balls[1].touching = true;
    board.score = board.gauge_to;

    let events = run(&mut board, 1);
    assert!(board.target_reached.is_some());
    assert!(events.iter().any(|e| matches!(e, SimEvent::TargetReached)));
    // Скрытые шары исчезли сразу, видимый остался.
    assert_eq!(board.curves[0].balls.len(), 1);
    assert_eq!(board.curves[0].balls[0].id, BallId(3));
    assert!(matches!(board.phase, Phase::Playing));

    // Откатываем последний шар за край поля — он исчезает и засчитывается победа.
    board.curves[0].balls[0].wp = 90.0; // y = 10 < 24
    let events = run(&mut board, 1);
    assert!(board.curves[0].is_empty());
    assert!(events.iter().any(|e| matches!(e, SimEvent::LevelCleared)));
    assert!(matches!(board.phase, Phase::Outro { .. }));
}

#[test]
fn wrong_color_before_existing_triple_does_not_explode_it() {
    let mut board = staged(&[(1, 900.0), (1, 932.0), (1, 964.0)]);
    // Сбрасываем touching на первом шаре, имитируя край разрыва.
    board.curves[0].balls[0].touching = false;
    let events = shoot_at(&mut board, 0, -8.0, 2);
    assert_eq!(board.score, 0);
    assert!(!events.iter().any(|e| matches!(e, SimEvent::BallsExploded { .. })));
    assert_eq!(board.curves[0].balls.len(), 4);
}

#[test]
fn same_seed_replays_identically_even_through_a_save() {
    let whole = play(GameMode::Survival, 42, 4000);
    let half = play(GameMode::Survival, 42, 4000);
    let json = |b: &Board| serde_json::to_string(b).unwrap();
    assert_eq!(json(&whole), json(&half));

    let d = def(GameMode::Survival, Settings::default());
    let mut loaded: Board = serde_json::from_str(&json(&half)).unwrap();
    assert!(loaded.attach(&d));
    let (mut a, mut b) = (whole, loaded);
    run(&mut a, 500);
    run(&mut b, 500);
    assert_eq!(json(&a), json(&b));
}
