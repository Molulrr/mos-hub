# MoS Hub bauen, installieren und starten.
# Wird von "MoS Hub installieren.cmd" aufgerufen. Fortschritt steht in install.log.
# Mit -Background (vom Hintergrund-Dienst): kein Warten auf Tastendruck, App startet unsichtbar im Tray.
param([switch]$Background)
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$log = Join-Path $root 'install.log'
$status = Join-Path $root 'install-status.txt'
Set-Content -Path $log -Value "MoS Hub Installation $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')" -Encoding UTF8
Set-Content -Path $status -Value 'LAEUFT' -Encoding ASCII

function Log($text) {
    Write-Host $text
    Add-Content -Path $log -Value $text -Encoding UTF8
}
function Step($text) {
    Write-Host ''
    Write-Host "=== $text ===" -ForegroundColor Cyan
    Add-Content -Path $log -Value "`n=== $text ===" -Encoding UTF8
}
function Run($cmdline) {
    # cmd fasst stdout und stderr zusammen, Tee schreibt alles ins Log
    cmd /c "$cmdline 2>&1" | ForEach-Object { Write-Host $_; Add-Content -Path $log -Value $_ -Encoding UTF8 }
    return $LASTEXITCODE
}
function Fail($text) {
    Log "FEHLER: $text"
    Set-Content -Path $status -Value "FEHLER: $text" -Encoding UTF8
    if (-not $Background) {
        Write-Host ''
        Write-Host 'Fenster mit einer Taste schließen.' -ForegroundColor Yellow
        [void][System.Console]::ReadKey($true)
    }
    exit 1
}

Step 'Werkzeuge prüfen'
foreach ($c in 'cargo', 'rustc', 'node', 'npm') {
    $p = Get-Command $c -ErrorAction SilentlyContinue
    if ($p) { $v = (& $c --version 2>$null | Select-Object -First 1); Log "$c  $v" } else { Log "$c  FEHLT" }
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Fail 'Rust (cargo) ist nicht installiert: https://rustup.rs' }
if (-not (Get-Command npm -ErrorAction SilentlyContinue)) { Fail 'Node.js ist nicht installiert: https://nodejs.org' }

Step 'Laufende MoS Hub schließen'
Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -in @('MoS Hub', 'mos-hub') } | ForEach-Object { Log "beende $($_.ProcessName)"; Stop-Process -Id $_.Id -Force }

Step 'Tauri-CLI holen (npm install)'
if ((Run 'npm install --no-audit --no-fund') -ne 0) { Fail 'npm install fehlgeschlagen' }

Step 'Signierschlüssel für Auto-Updates'
# Der private Schlüssel bleibt auf diesem PC (und als Secret auf GitHub). Nie ins Repository legen.
$keyDir = Join-Path $env:USERPROFILE '.tauri'
$key = Join-Path $keyDir 'moshub.key'
if (-not (Test-Path $key)) {
    New-Item -ItemType Directory -Force -Path $keyDir | Out-Null
    Log "Erzeuge neuen Schlüssel: $key"
    if ((Run "npx tauri signer generate --ci -w `"$key`"") -ne 0) { Fail 'Signierschlüssel konnte nicht erzeugt werden' }
}
if (-not (Test-Path "$key.pub")) { Fail "Öffentlicher Schlüssel fehlt: $key.pub" }
$pub = (Get-Content "$key.pub" -Raw).Trim()
$conf = Join-Path $root 'app\tauri.conf.json'
$text = [IO.File]::ReadAllText($conf)
$newText = [regex]::Replace($text, '"pubkey":\s*"[^"]*"', ('"pubkey": "' + $pub + '"'))
if ($newText -ne $text) {
    [IO.File]::WriteAllText($conf, $newText, (New-Object System.Text.UTF8Encoding $false))
    Log 'Öffentlicher Schlüssel in app\tauri.conf.json eingetragen'
} else { Log 'Öffentlicher Schlüssel ist schon eingetragen' }
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $key -Raw).Trim()

Step 'App bauen (beim ersten Mal 5 bis 10 Minuten)'
if ((Run 'npx tauri build --ci') -ne 0) { Fail 'Build fehlgeschlagen, Details stehen in install.log' }
$sig = Get-ChildItem -Path (Join-Path $root 'target\release\bundle\nsis') -Filter '*-setup.exe.sig' -ErrorAction SilentlyContinue | Select-Object -First 1
if ($sig) { Log "Signatur: $($sig.Name)" } else { Log 'Hinweis: keine .sig-Datei entstanden' }

Step 'Installer suchen'
$setup = Get-ChildItem -Path (Join-Path $root 'target\release\bundle\nsis') -Filter '*-setup.exe' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup) { Fail 'Kein Installer gefunden' }
Log "Installer: $($setup.FullName)"

Step 'Installieren'
$p = Start-Process -FilePath $setup.FullName -ArgumentList '/S' -Wait -PassThru
Log "Installer beendet mit Code $($p.ExitCode)"
if ($p.ExitCode -ne 0) { Fail "Installer meldet Code $($p.ExitCode)" }

Step 'Starten'
$dir = Join-Path $env:LOCALAPPDATA 'MoS Hub'
$exe = Get-ChildItem -Path $dir -Filter '*.exe' -ErrorAction SilentlyContinue | Where-Object { $_.Name -notlike 'uninstall*' } | Select-Object -First 1
if (-not $exe) { Fail "App nicht in $dir gefunden" }
Log "Starte $($exe.FullName)"
if ($Background) { Start-Process -FilePath $exe.FullName -ArgumentList '--minimized' } else { Start-Process -FilePath $exe.FullName }

Set-Content -Path $status -Value "FERTIG: $($exe.FullName)" -Encoding UTF8
Log ''
Log 'FERTIG. MoS Hub ist installiert und gestartet.'
if (-not $Background) { Start-Sleep -Seconds 4 }
