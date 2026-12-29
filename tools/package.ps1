# Собирает готовую к копированию папку dist\Новогодняя Зума и zip рядом с ней.
#
#   powershell -ExecutionPolicy Bypass -File tools\package.ps1
#
# Нужны cargo и ffmpeg со встроенным libopenmpt (для музыки из zuma.mo3).
param(
    [string]$Content = "$PSScriptRoot\..\ethalon\Zuma-Deluxe-HD\content"
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..").Path
$Content = (Resolve-Path $Content).Path
$name = 'Новогодняя Зума'
$out = Join-Path $root "dist\$name"

# Музыка: восемь тем внутри одного файла, ffmpeg нумерует их подряд.
$music = Join-Path $root 'local\music'
New-Item -ItemType Directory -Force $music | Out-Null
$themes = @{ game = 0; menu = 2; adventure = 3; gauntlet = 4; danger = 5; win = 6; gameover = 7 }
foreach ($theme in $themes.GetEnumerator()) {
    $file = Join-Path $music "$($theme.Key).ogg"
    if (-not (Test-Path $file)) {
        ffmpeg -v error -y -f libopenmpt -subsong $theme.Value -i "$Content\music\zuma.mo3" -c:a libvorbis -q:a 5 $file
        if ($LASTEXITCODE -ne 0) { throw "ffmpeg не смог извлечь тему $($theme.Key)" }
    }
}

Push-Location $root
try {
    cargo build --release -p zuma-app
    if ($LASTEXITCODE -ne 0) { throw 'сборка не удалась' }
} finally { Pop-Location }

# Папку dist\Новогодняя Зума целиком создаёт этот скрипт, поэтому её можно пересоздать.
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force "$out\content" | Out-Null
Copy-Item "$root\target\release\zuma.exe" "$out\$name.exe"
foreach ($part in 'images', 'levels', 'sounds') {
    Copy-Item -Recurse "$Content\$part" "$out\content\$part"
}
Copy-Item -Recurse "$root\assets\newyear" "$out\newyear"
Copy-Item -Recurse $music "$out\music"

# Текстовые файлы — с BOM, чтобы их верно открывал любой Блокнот.
$utf8 = New-Object Text.UTF8Encoding $true
$greeting = [IO.File]::ReadAllText("$root\assets\поздравление.txt")
[IO.File]::WriteAllText("$out\поздравление.txt", ($greeting -replace "`r?`n", "`r`n"), $utf8)
$readme = @"
Новогодняя Зума

Запустите файл «$name.exe». Устанавливать ничего не нужно.

Если Windows покажет синее окно «Система Windows защитила ваш компьютер»,
нажмите «Подробнее», затем «Выполнить в любом случае»: игра самодельная,
и Windows её ещё не видела.

Текст поздравления лежит в файле «поздравление.txt», его можно менять в Блокноте.
Папки content, newyear и music должны лежать рядом с игрой.

Рекорды и настройки хранятся отдельно, в папке пользователя, и не пропадут,
если папку с игрой переместить или обновить.
"@
[IO.File]::WriteAllText("$out\ПРОЧТИ.txt", ($readme -replace "`r?`n", "`r`n"), $utf8)

$zip = Join-Path $root "dist\$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
# Собираем архив сами: CreateFromDirectory в PowerShell 5.1 пишет пути через «\»,
# и не всякий распаковщик их понимает.
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::Open($zip, 'Create', [Text.Encoding]::UTF8)
try {
    $base = (Split-Path $out).Length + 1
    foreach ($file in Get-ChildItem -Recurse -File $out) {
        $entry = $file.FullName.Substring($base).Replace('\', '/')
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.FullName, $entry) | Out-Null
    }
} finally { $archive.Dispose() }
$size = (Get-ChildItem -Recurse $out | Measure-Object Length -Sum).Sum / 1MB
'Готово: {0} ({1:N1} МБ), архив {2:N1} МБ' -f $out, $size, ((Get-Item $zip).Length / 1MB)
