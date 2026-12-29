# Собирает набор «Храм лягушки» в assets\temple: спрайты, карты, звуки и музыку.
#
#   powershell -ExecutionPolicy Bypass -File tools\temple.ps1            # всё
#   powershell -ExecutionPolicy Bypass -File tools\temple.ps1 -AudioOnly # только звук
#
# Нужны cargo и ffmpeg с libvorbis.
param([switch]$AudioOnly)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..").Path
$wav = Join-Path $root 'local\temple-wav'
$out = Join-Path $root 'assets\temple'

Push-Location $root
try {
    cargo build --release -q -p zuma-levelgen
    if ($LASTEXITCODE -ne 0) { throw 'сборка не удалась' }
    if (-not $AudioOnly) {
        & "$root\target\release\zuma-levelgen.exe" temple
        if ($LASTEXITCODE -ne 0) { throw 'карты и спрайты не собрались' }
    }
    & "$root\target\release\zuma-levelgen.exe" audio $wav
    if ($LASTEXITCODE -ne 0) { throw 'звуки не собрались' }
} finally { Pop-Location }

foreach ($part in 'sounds', 'music') {
    New-Item -ItemType Directory -Force "$out\$part" | Out-Null
    $quality = if ($part -eq 'music') { 4 } else { 3 }
    foreach ($file in Get-ChildItem "$wav\$part" -Filter *.wav) {
        # bitexact убирает из файла версию кодировщика: пересборка не меняет байты.
        ffmpeg -v error -y -i $file.FullName -map_metadata -1 -fflags +bitexact -flags:a +bitexact -c:a libvorbis -q:a $quality "$out\$part\$($file.BaseName).ogg"
        if ($LASTEXITCODE -ne 0) { throw "ffmpeg не смог сжать $($file.Name)" }
    }
}
$size = (Get-ChildItem -Recurse -File $out | Measure-Object Length -Sum).Sum / 1MB
'Готово: {0} ({1:N1} МБ)' -f $out, $size
