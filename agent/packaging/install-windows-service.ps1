# Installs the WirePulse agent so it starts with Windows, as a startup task running as SYSTEM.
# Run in PowerShell as Administrator, from the folder that holds wirepulse-agent.exe.
# Npcap must be installed first (https://npcap.com, tick "WinPcap API-compatible mode").
param(
    [Parameter(Mandatory = $true)] [string] $Server,
    [Parameter(Mandatory = $true)] [string] $Key,
    [string] $Name = $env:COMPUTERNAME
)

$target = "$env:ProgramFiles\WirePulse"
New-Item -ItemType Directory -Force -Path $target | Out-Null
Copy-Item -Force .\wirepulse-agent.exe "$target\wirepulse-agent.exe"

$arguments = "--server $Server --key $Key --name `"$Name`" --id-file `"$env:ProgramData\WirePulse\device-id`""
$action = New-ScheduledTaskAction -Execute "$target\wirepulse-agent.exe" -Argument $arguments
$trigger = New-ScheduledTaskTrigger -AtStartup
$settings = New-ScheduledTaskSettingsSet `
    -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) `
    -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries

Register-ScheduledTask -TaskName "WirePulse Agent" -Action $action -Trigger $trigger -Settings $settings `
    -User "SYSTEM" -RunLevel Highest -Force | Out-Null
Start-ScheduledTask -TaskName "WirePulse Agent"

Write-Host "WirePulse agent installed. It starts with Windows as the 'WirePulse Agent' task."
Write-Host "To remove it: Unregister-ScheduledTask -TaskName 'WirePulse Agent' -Confirm:`$false"
