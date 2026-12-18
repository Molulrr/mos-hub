# Richtet den Hintergrund-Dienst ein: startet bei jeder Anmeldung unsichtbar und läuft ab sofort.
# Keine Adminrechte nötig. Entfernen: installer\Hintergrund-Bauen entfernen.cmd
$watcher = Join-Path $PSScriptRoot 'build-watcher.ps1'
$name = 'MoS Hub Hintergrund-Bauen'
# conhost --headless startet PowerShell ganz ohne Fenster (kein kurzes Aufblitzen).
$action = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$watcher`""
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskName $name -Action $action -Trigger $trigger -Settings $settings -Description 'Baut MoS Hub, wenn build-request.txt im Projektordner liegt.' -Force | Out-Null
Start-ScheduledTask -TaskName $name
Write-Host ''
Write-Host 'Fertig. Der Hintergrund-Dienst läuft jetzt und startet bei jeder Anmeldung von selbst.' -ForegroundColor Cyan
Write-Host 'Claude kann ab jetzt ohne Maus und Fenster bauen und installieren.'
Write-Host ''
Write-Host 'Fenster mit einer Taste schließen.' -ForegroundColor Yellow
[void][System.Console]::ReadKey($true)
