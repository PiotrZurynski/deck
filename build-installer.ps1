# Buduje deck.exe (release), potem instalator DeckSetup.exe (jeden plik z deck.exe, softcam.dll i bibliotekami C++).
# Uzycie (z glownego folderu repozytorium):  powershell -ExecutionPolicy Bypass -File .\build-installer.ps1
# Wymaga softcam.dll (zbudowanej z third_party\softcam) w third_party\softcam\bin\ albo w installer\payload\.
# (Komunikaty bez polskich znakow: PowerShell 5.1 czyta pliki .ps1 bez BOM jako ANSI.)
$ErrorActionPreference = 'Stop'
$deck = $PSScriptRoot
$inst = Join-Path $deck 'installer'
$payload = Join-Path $inst 'payload'

# Czyste binarki: ukryj sciezki z Twojego dysku (nazwa uzytkownika, foldery) w komunikatach panik i symbolach.
# CARGO_ENCODED_RUSTFLAGS zastepuje rustflags z .cargo\config.toml, dlatego crt-static podajemy tu jeszcze raz.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
$flags = @(
    '-C', 'target-feature=+crt-static',
    "--remap-path-prefix=$env:USERPROFILE=~",
    "--remap-path-prefix=$cargoHome=~cargo",
    "--remap-path-prefix=$rustupHome=~rustup",
    "--remap-path-prefix=$deck=."
)
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f

Write-Host '== 1/3 deck.exe (cargo build --release)'
Push-Location $deck
try { cargo build --release; if ($LASTEXITCODE -ne 0) { throw 'build deck.exe nieudany' } } finally { Pop-Location }

Write-Host '== 2/3 payload (softcam.dll + biblioteki Visual C++)'
New-Item -ItemType Directory -Force $payload | Out-Null
if (-not (Test-Path "$payload\softcam.dll")) {
    $src = @("$deck\third_party\softcam\bin\softcam.dll") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $src) { throw 'brak softcam.dll (zbuduj third_party\softcam w Visual Studio i skopiuj do third_party\softcam\bin\ albo do installer\payload\)' }
    Copy-Item $src $payload
}
if (-not (Test-Path "$payload\LICENSE-softcam.txt")) {
    Copy-Item "$deck\third_party\softcam\LICENSE" "$payload\LICENSE-softcam.txt"
}
$crt = 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll'
if ($crt | Where-Object { -not (Test-Path "$payload\$_") }) {
    # oficjalne pliki do redystrybucji z Visual Studio (VC\Redist\MSVC\<wersja>\x64\Microsoft.VC*.CRT)
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $vs = & $vswhere -products * -latest -property installationPath
    $dir = Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
    if (-not $dir) { throw 'brak VC\Redist w Visual Studio Build Tools' }
    foreach ($f in $crt) { Copy-Item (Join-Path $dir.FullName $f) $payload }
}

Write-Host '== 3/3 DeckSetup.exe'
Push-Location $inst
try {
    cargo test --release; if ($LASTEXITCODE -ne 0) { throw 'testy instalatora nieudane' }
    cargo build --release; if ($LASTEXITCODE -ne 0) { throw 'build instalatora nieudany' }
} finally { Pop-Location }

$out = Join-Path $inst 'target\release\DeckSetup.exe'
$item = Get-Item $out
$hash = (Get-FileHash $out -Algorithm SHA256).Hash
Write-Host ''
Write-Host "Instalator: $out"
Write-Host ("Rozmiar:    {0:N1} MB ({1} B)" -f ($item.Length / 1MB), $item.Length)
Write-Host "SHA-256:    $hash"
