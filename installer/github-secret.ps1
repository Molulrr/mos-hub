# Legt den privaten Update-Schlüssel in die Zwischenablage und öffnet die Secret-Seite auf GitHub.
$k = Join-Path $env:USERPROFILE '.tauri\moshub.key'
if (-not (Test-Path $k)) {
    Write-Host 'Kein Schlüssel gefunden. Erst "MoS Hub installieren.cmd" ausführen.' -ForegroundColor Yellow
} else {
    Get-Content $k -Raw | Set-Clipboard
    Start-Process 'https://github.com/Molulrr/mos-hub/settings/secrets/actions/new'
    Write-Host ''
    Write-Host 'Der private Update-Schlüssel liegt jetzt in der Zwischenablage.' -ForegroundColor Cyan
    Write-Host 'Auf GitHub: Name  TAURI_SIGNING_PRIVATE_KEY  eintragen, bei Secret Strg+V, dann "Add secret".'
    Write-Host 'Danach irgendein Wort kopieren, damit der Schlüssel nicht in der Zwischenablage bleibt.'
}
Write-Host ''
Write-Host 'Fenster mit einer Taste schließen.' -ForegroundColor Yellow
[void][System.Console]::ReadKey($true)
