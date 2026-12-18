# MoS Hub: Hintergrund-Dienst zum Bauen.
# Läuft unsichtbar. Liegt im Projektordner eine Datei "build-request.txt", wird sie gelöscht und
# installer\build-install.ps1 -Background gestartet. Der Inhalt der Datei wird nicht ausgeführt.
$root = Split-Path -Parent $PSScriptRoot
$trigger = Join-Path $root 'build-request.txt'
$script = Join-Path $PSScriptRoot 'build-install.ps1'
$alive = Join-Path $root 'build-watcher.txt'

# Nur ein Dienst gleichzeitig.
$mutex = New-Object System.Threading.Mutex($false, 'Local\MoSHubBuildWatcher')
if (-not $mutex.WaitOne(0)) { exit 0 }

while ($true) {
    Set-Content -Path $alive -Value "aktiv $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')" -Encoding ASCII
    if (Test-Path $trigger) {
        Remove-Item $trigger -Force -ErrorAction SilentlyContinue
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $script -Background *> $null
    }
    Start-Sleep -Seconds 5
}
