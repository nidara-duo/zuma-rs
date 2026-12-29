# Новогодняя Зума

Игра в духе Zuma Deluxe на Rust: двенадцать новогодних уровней, кампания «Храм
лягушки» на шестнадцати картах и таблицы рекордов. Документация по механике и форматам — в [docs](docs/README.md).

## Запуск

```powershell
cargo run --release                        # игра
cargo run --release -- --window            # в окне
powershell -ExecutionPolicy Bypass -File tools\package.ps1   # папка и zip для переноса
```

Всё нужное лежит в репозитории. Карты, спрайты, звуки и музыку в `assets` рисует и
синтезирует `zuma-levelgen`: они похожи на Zuma Deluxe по духу, но файлов оттуда не
содержат. Расположение спрайтов в атласах то же, поэтому вместо «Храма лягушки» можно
подключить папку `content` от оригинала:

```powershell
cargo run --release -- --assets-dir ethalon\Zuma-Deluxe-HD\content
powershell -ExecutionPolicy Bypass -File tools\package.ps1 -Content ethalon\Zuma-Deluxe-HD\content
```

Музыку оригинала скрипт упаковки извлекает из `zuma.mo3` в `local/music`. Рекорды и
открытые стадии второй кампании у обоих наборов общие.

Рекорды, настройки и незаконченная партия лежат в `%APPDATA%\NewYearZuma\data`;
туда же при сбое пишется `crash.log`.

## Устройство

| Крейт | Что делает |
|---|---|
| `zuma-formats` | кривые `CURV` и `levels.xml` |
| `zuma-sim` | правила игры: 100 тиков в секунду, без окна и звука; автоигрок для проверок |
| `zuma-levelgen` | рисует уровни и спрайты, синтезирует звуки и музыку |
| `zuma-app` | окно, звук, меню, рекорды |

```powershell
cargo test --workspace
cargo run --release -p zuma-levelgen            # пересобрать assets/newyear
powershell -ExecutionPolicy Bypass -File tools\temple.ps1   # пересобрать assets/temple (нужен ffmpeg)
cargo run --release -p zuma-levelgen -- check   # проходимы ли новогодние уровни
cargo run --release -p zuma-levelgen -- check temple   # проходима ли кампания храма
cargo run --release -- --shots ПАПКА            # снимки всех экранов
```

## Чего нет по сравнению с docs

- Рендер на macroquad, а не на wgpu: проще и работает на старых видеокартах.
- Нет растровых шрифтов (в них нет кириллицы), классического профиля ассетов 640×480
  и режима `hd_compat`.
- Музыка сконвертирована в ogg заранее, libopenmpt к игре не подключается.

Шрифты Lobster и Fira Sans Condensed распространяются по SIL OFL, тексты лицензий
лежат рядом с ними в `assets/newyear/fonts`.
