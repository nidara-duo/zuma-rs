//! Проверка на настоящих файлах: оба набора из репозитория
//! и набор из Zuma Deluxe, если он есть рядом.

use std::fs;
use std::path::{Path, PathBuf};

use zuma_formats::{CurvePath, LevelsFile};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn dat_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            dat_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "dat") {
            out.push(path);
        }
    }
}

fn check_curves(dir: &Path) -> usize {
    let mut files = Vec::new();
    dat_files(dir, &mut files);
    for file in &files {
        let path = CurvePath::parse(&fs::read(file).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        assert!(path.length() > 1500.0, "{}: слишком короткая кривая", file.display());
        for pair in path.points().windows(2) {
            let step = pair[0].pos.distance(pair[1].pos);
            assert!(step < 1.6, "{}: шаг {step}", file.display());
            assert!(pair[0].tangent.is_normalized());
        }
    }
    files.len()
}

#[test]
fn classic_content_parses() {
    let levels = root().join("ethalon/Zuma-Deluxe-HD/content/levels");
    if !levels.is_dir() {
        eprintln!("классический набор не найден, тест пропущен");
        return;
    }
    assert_eq!(check_curves(&levels), 25);

    let xml = fs::read_to_string(levels.join("levels.xml")).unwrap();
    let file = LevelsFile::parse(&xml).unwrap();
    assert_eq!(file.graphics.len(), 22);
    assert_eq!(file.graphics.iter().filter(|g| g.curves.len() == 2).count(), 3);
    assert_eq!(file.stages.len(), 13);
    assert_eq!(file.stages.iter().map(Vec::len).sum::<usize>(), 76);
    assert_eq!(file.settings["lvl11"].repeat, 50);
    assert_eq!(file.settings["lvl131"].score, 10_000);
    assert_eq!(file.progressions["standard"].len(), 30);
    assert_eq!(file.progressions["dual"].len(), 24);
    assert!(file.graphics("space").unwrap().image.is_none());
}

#[test]
fn temple_content_parses() {
    let levels = root().join("assets/temple/levels");
    assert_eq!(check_curves(&levels), 19);
    let xml = fs::read_to_string(levels.join("levels.xml")).unwrap();
    let file = LevelsFile::parse(&xml).unwrap();
    assert_eq!(file.graphics.len(), 16);
    assert_eq!(file.graphics.iter().filter(|g| g.curves.len() == 2).count(), 3);
    assert_eq!(file.stages.len(), 12);
    assert_eq!(file.stages.iter().map(Vec::len).sum::<usize>(), 60);
    assert_eq!(file.progressions["standard"].len(), 28);
    assert_eq!(file.progressions["dual"].len(), 28);
}

#[test]
fn new_year_content_parses() {
    let levels = root().join("assets/newyear/levels");
    assert_eq!(check_curves(&levels), 13);
    let xml = fs::read_to_string(levels.join("levels.xml")).unwrap();
    let file = LevelsFile::parse(&xml).unwrap();
    assert_eq!(file.graphics.len(), 12);
    assert_eq!(file.stages.iter().map(Vec::len).sum::<usize>(), 12);
}
