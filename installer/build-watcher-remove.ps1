$name = 'MoS Hub Hintergrund-Bauen'
Stop-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -like '*build-watcher.ps1*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Remove-Item (Join-Path (Split-Path -Parent $PSScriptRoot) 'build-watcher.txt') -ErrorAction SilentlyContinue
Write-Host 'Hintergrund-Dienst entfernt.' -ForegroundColor Cyan
Write-Host 'Fenster mit einer Taste schließen.' -ForegroundColor Yellow
[void][System.Console]::ReadKey($true)
