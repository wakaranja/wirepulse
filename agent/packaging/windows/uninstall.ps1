# Stops and removes the WirePulse agent. Run in an elevated PowerShell.
$ErrorActionPreference = 'SilentlyContinue'
$taskName = 'WirePulse Agent'

Stop-ScheduledTask -TaskName $taskName
Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
Get-Process wirepulse-agent | Stop-Process -Force
Start-Sleep -Seconds 1
Remove-Item -Recurse -Force (Join-Path $env:ProgramFiles 'WirePulse')
Remove-Item -Recurse -Force (Join-Path $env:ProgramData 'WirePulse')

Write-Host 'WirePulse agent removed. Forget the device on the dashboard to remove it there too.'
