# 03. Аудит C/CMake-базы `Zuma-Deluxe-HD` и реестр замечаний

В директории [`ethalon/Zuma-Deluxe-HD`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD) расположен открытый C/CMake-проект (MIT-лицензия для кода). Поскольку мы строим `zuma-rs` как clean-room переработку и значительное развитие этой базы на Rust, ниже приведён полный аудит всех 32 исходных файлов `src/`, матрица пробелов и **исчерпывающий перечень критических замечаний**, которые необходимо устранить при переносе.

---

## 1. Устройство и зависимости `Zuma-Deluxe-HD`

### Сборка ([`CMakeLists.txt`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/CMakeLists.txt))

- **Среда**: CMake `4.0...4.4`, `LANGUAGES C CXX`, автосбор `src/*.c`; после сборки папка `content/` целиком копируется в `build/bin/`.
- **Зависимости (`thirdparty/`)**:
  1. **SDL2** — окно (`SDL_WINDOW_OPENGL`), 2D-рендерер (`SDL_RENDERER_ACCELERATED | PRESENTVSYNC`), события, аудио-коллбэк (`SDL_OpenAudioDevice`).
  2. **Expat** — потоковый XML-парсер для `levels.xml` ([`Level.c`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Level.c)).
  3. **libogg + libvorbis + miniaudio** — декодирование 38 `.ogg` эффектов в RAM при старте, программный микшер и pitch-ресемплинг (`powf(2.0f, semitones / 12.0f)`).
  4. **libopenmpt** — кроссплатформенное декодирование трекерного модуля `content/music/zuma.mo3` без закрытых DLL.
  5. **stb_image** — загрузка `.png`/`.jpg` в RGBA8888.
- **Замечание по сборке в текущем чекауте**: в `ethalon/Zuma-Deluxe-HD/thirdparty/` 4 git-подмодуля (`expat`, `sdl2`, `ogg`, `vorbis`) пустые (не инициализированы), а у `thirdparty/libopenmpt/` отсутствует `CMakeLists.txt`; кроме того, на MSVC код использует `M_PI` без `#define _USE_MATH_DEFINES` (`BallChain.h:30`, `Bullet.h:19`, `Frog.c:3`).

### Модули C-кода (`src/`)

- `main.c`, `Application.{h,c}` — цикл `MAX_FPS = 60` (`SDL_Delay(16)` + VSync), переключение `inMenu` / `Game`.
- `global/{Consts.h, Enums.h, Engine.{h,c}, Animation.{h,c}}` — 22 текстуры (4 атласа + 18 миниатюр), 9 шрифтов, 38 звуков (по 4 копии) + 6 питч-звуков (по 1 копии), `settings.txt`.
- `gameplay/{Level.{h,c}, Game.{h,c}}` и `gameplay/objects/{BallChain.{h,c}, Bullet.{h,c}, Frog.{h,c}, FX.{h,c}}` — XML/DAT парсер, `progress.bin`, вся логика игры.
- `menu/MenuMgr.{h,c}` — 3 состояния (`MR_MAIN`, `MR_GAUNTLET`, `MR_GAME`), UI-виджеты (Button, CheckBox, Slider, 9-slice DialogueBox).
- `sound/{SoundEngine, Sound, Music, SdlAudioOutput, MiniaudioImpl}.{h,c}` — аудиовывод через `miniaudio` + `libopenmpt` + SDL2 callback.

### HD-координатная система `1280×720`

`Zuma-Deluxe-HD` растягивает базовое поле `640×480` с множителем **`1.5`** (`960×720`) и добавляет `320 px` широкоэкранного окружения (`160 px` по бокам) в `1280×720` фонах:
- Кривые, шары, череп, монеты: `(x + 104) * 1.5`, `y * 1.5` (`Level.c:516`, `BallChain.c:6,260`, `Game.c:115,568`).
- **Замечание (баг смещения)**: позиция лягушки в [`Game.c:63`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Game.c#L63) считается как `(frogPos.x + 106) * 1.5`, что даёт паразитный сдвиг на **3 HD-пикселя** относительно кривой!

---

## 2. Матрица пробелов: `Zuma-Deluxe-HD` vs целевой `zuma-rs`

| Подсистема | Текущее состояние `Zuma-Deluxe-HD` (C) | Требуемая доработка в `zuma-rs` (Rust) |
|---|---|---|
| **Игровой цикл и время** | Нет delta-time (`1 кадр = 1 шаг` при 60 FPS); таймеры через `clock()` (сломаны на POSIX!) | Фиксированные **`100 Гц`** (`accumulator`) + интерполяция рендера; все игровые таймеры в целых тиках |
| **Координаты** | Физика смешана с HD-масштабом (`×1.5` и `+104`/`+106` разбросаны по коду) | Симуляция строго в **`640 × 480`**; единый `ViewportTransform` для `16:9 HD` и `4:3` |
| **Режимы игры** | Только Gauntlet Practice на 18 картах (кнопка Adventure ведёт в Gauntlet, кнопка Gauntlet — заглушка!) | Полный **Adventure** (13 стадий, 76 уровней, `space`) + **Gauntlet** (Practice и Survival) |
| **Многокривые уровни** | Только 1 кривая (`curve2` не загружается; `blackswirley`, `serpents`, `snakepit` отключены) | `Vec<CurveState>` — полная поддержка 1, 2 и 3 кривых |
| **Сложность и баланс** | Захардкоженные индексы `settings[4/8/13/24]` мутируются на месте; **Jaguar (`0.75`) медленнее Rabbit (`0.80`) и Eagle (`0.95`)!** | Чистые неизменяемые дескрипторы из `<StageProgression>` и `<LevelProgression>` |
| **Бонусы (Power-ups)** | **Полностью отсутствуют** (`Ball.bonus = 0`, 4 звука бонусов загружены впустую) | Все 4 бонуса: Bomb (`R=122`), Slow (`8 с`), Accuracy (`20 с`, лазер), Backwards (`3 с`) |
| **Очки и правила** | Нет `Gap Bonus`, нет `Ace Time Bonus`, нет `Extra Life`, нет `zumaback`/`zumaslow`, нет `Anti-Stall`; попадание в монету ошибочно сбрасывает `chainBonus` | Полный набор правил и формул из [02-gameplay-specification.md](file:///C:/Users/Utochken/projects/rust/zuma-rs/docs/02-gameplay-specification.md) |
| **Физика вставки и отката** | Резкий сдвиг `+4`/кадр, баг с множителем `0.5` в `Bullet_isInsertInBack`; упрощённое притяжение без `recoil`/`stop_time` | Плавный `merge` (`20` тиков, `32 * t²`), векторное определение стороны, `suction` + `recoil` + `stop_ticks` |
| **Производительность кривых** | Пересчёт координат от индекса `0` до `pos` для каждого шара каждый кадр (**`O(N · L)`**) | Предвычисленный `Vec<WayPoint>` (**`O(1)`** доступ) |
| **Туннели и фон** | Только HD `image-top` PNG; `<Cutout>` и `<BackgroundAlpha>` игнорируются | Поддержка и HD `image-top`, и `<Cutout>` + `<BackgroundAlpha>` |
| **Ввод** | Только мышь (0 обработчиков клавиатуры), ПКМ работает даже на паузе | Мышь + полная клавиатура (`Space`, `Esc`, `T`, `S`), строгая блокировка ввода на паузе |
| **Аудио** | Нет панорамирования, нет кроссфейда музыки, `MUS_NEAR_HOLE` (`36`) и ~20 из 38 `.ogg` не используются | Стерео-панорамирование по `X`, плавный кроссфейд `zuma.mo3`, все 38 `.ogg` и все 8 `order` |
| **Сохранения и UI** | Один `progress.bin` в CWD, нет профилей, нет сейва посреди партии, меню паузы не сохраняет настройки и возвращает в Gauntlet | Профили, таблицы рекордов, автосейв партии, стандартная директория ОС (`ProjectDirs`) |

---

## 3. Большой реестр замечаний, багов и UB в C-коде `Zuma-Deluxe-HD`

Этот раздел фиксирует **все найденные при аудите дефекты** C-кодовой базы с точными ссылками, чтобы гарантированно не перенести их в `zuma-rs`.

### 3.1. Критические ошибки безопасности памяти и UB (высокий приоритет)

1. **Переполнение буфера на стеке на каждом кадре интро ([`Game.c:787-790`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Game.c#L787-L790))**:
   `char buff[16]; sprintf(buff, "%s", game->graphics->dispName);` — гарантированный stack buffer overflow на 5 картах с названиями длиннее 15 символов (`"When Spirals Attack"`, `"Mouth of Centeotl"`, `"Lair of the Mud Snake"`, `"Shrine of Quetzalcoatl"`, `"Breath of Ehecatl"`).
   Аналогичные уязвимые буферы: `char buff[8]` (`Game.c:259, 336`), `char resPath[100]` (`Application.c:58`), `char errMsg[128]` (`Engine.c:12,21,29,38`), `fscanf(file, "%s", buff)` в `char buff[11]` (`Engine.c:677`).
2. **Запись за пределы массива `stages` в парсере XML ([`Level.c:146, 183`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Level.c#L146))**:
   `STAGE_COUNT = 1` (валиден только индекс `0`), но проверка `if (stageID > STAGE_COUNT)` пропускает `stageID == 1` (`stage2`/`diffi2`), затирая соседние поля структуры `LevelMgr` в памяти! Там же `strtok((char*)attribute[i], ...)` мутирует `const char*` буферы Expat на месте.
3. **Выход за границы массивов `bestScore`/`bestTime` при инициализации ([`Level.c:229-234`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Level.c#L229-L234))**:
   Массивы объявлены как `[18][4]`, но цикл обнуляет `i = 0..10, j = 0..10` — переполняет ширину строк `j = 4..10` и оставляет уровни `13..18` **неинициализированным мусором** со стека.
4. **Отсутствие проверок переполнения массивов сущностей**:
   `BallChain_Append`/`Insert` (`256`), `BulletsArr_AddBullet` (`32`), `Messages_NewMsg`/`Particles_NewParticle` (`256`) никогда не проверяют `len < MAX`. `BallChain_Update` (`BallChain.c:345`) и `Bullet_isInsertInBack` (`Bullet.c:85`) могут читать `spiral[pos]` за концом массива.
5. **Чтение за границей буфера в кернинге `cancun12.txt` ([`Engine.c:423, 469`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/global/Engine.c#L423))**:
   В [`content/fonts/cancun12.txt`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/content/fonts/cancun12.txt) объявлено `KerningPairs 154` (из-за лишнего перевода строки внутри пары `"F,"`), но `KerningValues 153` -> OOB-чтение `kerningValues[153]`. А секции `OutlineRectList`/`OutlineOffsetList` в `cancun10.txt` не ломают `Engine_FontLoad` лишь по случайному совпадению чётности числа токенов.
6. **Неверные размеры выделения памяти в загрузчике шрифтов ([`Engine.c:289, 332`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/global/Engine.c#L289))**:
   `Engine_FontsLoad` выделяет `sizeof(Font) * n` вместо `sizeof(Font*) * n`, а `Engine_FontLoad` выделяет `sizeof(font->kerningPairs) * n` (размер указателя!) и передаёт `&temp` (`char(*)[10]`) в `fscanf("%s")`.
7. **Чтение XML порциями по 8 байт ([`Level.c:260-261`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Level.c#L260-L261))**:
   `fread(buff, 1, sizeof(buff), fp)` использует размер указателя `sizeof(char*)` (`8` байт на x64) вместо `XML_BUFF_SIZE` (`32678`).
8. **Разыменование `NULL` и деление на `0`**:
   - `fclose(NULL)` при отсутствии `.dat` файла ([`Level.c:467-501`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Level.c#L467-L501)).
   - `% 0` в `randInt(0, coinsLen - 1)` ([`Game.c:550`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Game.c#L550)) на карте без `<TreasurePoint>` (например, `space`).
   - Деление на `0` (`NaN`) в `Frog_Rotate` ([`Frog.c:30-32`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/objects/Frog.c#L30-L32)), когда курсор точно на центре лягушки.
9. **Пропущенные `return` в не-`void` функциях (UB)**: `ApplicationZuma_LoadResources` (`Application.c:32-53`, чья ошибка вдобавок игнорируется!), `ApplicationZuma_ShowStartupImage` (`Application.c:55-70`), `LevelMgr_Free` (`Level.c:406-415`).
10. **Неинициализированные переменные и поля**: `engine->fonts`/`fontsLen` не обнуляются в `Engine_Init` (`Engine.c:47-71`), `char color` используется неинициализированным в `BallChain_Append` (`BallChain.c:151`).
11. **Баг знаковости `char` на ARM Linux ([`Level.c:488`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Level.c#L488))**: чтение дельт `.dat` в `char` без `signed` / `int8_t` ломает все отрицательные смещения.

### 3.2. Геймплейные, логические и рендер-дефекты

1. **Бесконечное зависание при зачистке цепочки до заполнения шкалы Zuma ([`Game.c:379-419`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Game.c#L379-L419))**: все `colorInChain[]` становятся `0`, новый шар спавнится без пересчёта `colorInChain`, и цикл `while (!colorInChain[frog.nextColor])` вешает игру намертво.
2. **Таймеры на `clock()` не работают на Linux/macOS**: `clock()` в POSIX считает процессорное время, а не реальное (игнорирует время сна в VSync / `SDL_Delay`), из-за чего монеты, сообщения, вспышки и счётчик времени уровня идут в 5–20 раз медленнее.
3. **Некорректная проверка массива `textureTopLayerFile` ([`Game.c:473`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Game.c#L473))**: `if (!game->graphics->textureTopLayerFile)` проверяет адрес массива `char[48]` (всегда `false`), вызывая отрисовку с `NULL`-текстурой на каждом уровне без туннелей.
4. **Сравнение логических и физических координат окна ([`Bullet.c:29-46`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/objects/Bullet.c#L29-L46))**: `BulletsArr_UpdateOnScreenStatus` сравнивает `1280×720` координаты пули с реальным размером окна `SDL_GetWindowSize`.
5. **Перепутанные аргументы при респавне жизни ([`Game.c:325`](file:///C:/Users/Utochken/projects/rust/zuma-rs/ethalon/Zuma-Deluxe-HD/src/gameplay/Game.c#L325))**: `Game_Init(..., game->stageID, game->lvlID)` передаёт `stageID` на место `lvlID`, а `lvlID` на место `difficulty`.
6. **Ошибки рендера и UI**:
   - `Game_DrawTreasure` (`Game.c:605-612`) вызывает `Animation_Draw` дважды за кадр (тень + монета), ускоряя вращение монеты в 2 раза (так как `Animation_Draw` мутирует `anim->frame` внутри Draw!).
   - `Animation_Draw` (`Animation.c:72-82`) меняет `ColorMod`/`AlphaMod` общего текстурного атласа и не сбрасывает их обратно в `255`.
   - `Engine_DrawTextScale` (`Engine.c:420-430`) применяет кернинг *до* вывода символа `i`, а не между `i` и `i+1`.
   - `Game_DrawFinish` (`Game.c:622-626`) не закрывает пасть черепа при откате шаров из опасной зоны.
   - `DialogueBox_UpdateOptions` (`MenuMgr.c:697-707`) вызывает `SDL_SetWindowFullscreen` на каждом кадре, пока зажата кнопка мыши на чекбоксе; меню паузы (`Game.c:199-216`) не сохраняет `settings.txt` и кнопка `"RETURN TO MAIN MENU"` возвращает в `MR_GAUNTLET`, а не в главное меню.
   - Множественные утечки памяти и дескрипторов (`texDisc`, `basePath`, `FILE*` в `Engine_LoadSettings`, `settingsID`, пропуск cleanup при `exit(0)`).

### 3.3. Полезные идеи `Zuma-Deluxe-HD`, которые стоит забрать в `zuma-rs`

- Использование **`libopenmpt`** для прямого кроссплатформенного воспроизведения `zuma.mo3`.
- Конвенция **HD-ассетов `1280×720`** (4 PNG-атласа + `1280×720` фоны и `image-top` PNG-туннели) как одного из поддерживаемых профилей `AssetPack` (с исправлением сдвига лягушки с `+106` на единые `+104`).
- Защита при отсутствии аудиоустройства (`sound == NULL` -> тихий no-op без краша).
