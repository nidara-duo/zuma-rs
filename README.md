# Новогодняя Зума

Игра в духе Zuma Deluxe на Rust: двенадцать новых новогодних уровней, вся
классика и таблицы рекордов. Документация по механике и форматам — в [docs](docs/README.md).

## Запуск

```powershell
cargo run --release                        # игра
cargo run --release -- --window            # в окне
powershell -ExecutionPolicy Bypass -File tools\package.ps1   # папка и zip для переноса
```

Классические карты, спрайты и звуки не входят в репозиторий: игра ищет папку
`content` рядом с собой, в `ethalon/Zuma-Deluxe-HD/content`, в `ZUMA_ASSETS_DIR`
или в `--assets-dir`. Музыку скрипт упаковки извлекает из `zuma.mo3` в `local/music`.

Рекорды, настройки и незаконченная партия лежат в `%APPDATA%\NewYearZuma\data`;
туда же при сбое пишется `crash.log`.

## Устройство

| Крейт | Что делает |
|---|---|
| `zuma-formats` | кривые `CURV` и `levels.xml` |
| `zuma-sim` | правила игры: 100 тиков в секунду, без окна и звука; автоигрок для проверок |
| `zuma-levelgen` | рисует новогодние уровни, миниатюры и «Ёлочку» |
| `zuma-app` | окно, звук, меню, рекорды |

```powershell
cargo test --workspace
cargo run --release -p zuma-levelgen            # пересобрать assets/newyear
cargo run --release -p zuma-levelgen -- check   # проходимы ли новогодние уровни
cargo run --release -- --shots ПАПКА            # снимки всех экранов
```

## Чего нет по сравнению с docs

- Рендер на macroquad, а не на wgpu: проще и работает на старых видеокартах.
- Нет растровых шрифтов (в них нет кириллицы), классического профиля ассетов 640×480
  и режима `hd_compat`.
- Музыка сконвертирована в ogg заранее, libopenmpt к игре не подключается.

Шрифты Lobster и Fira Sans Condensed распространяются по SIL OFL, тексты лицензий
лежат рядом с ними в `assets/newyear/fonts`.
