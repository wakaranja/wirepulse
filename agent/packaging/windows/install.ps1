# Installs the WirePulse agent on this PC and starts it now and at every boot.
# Run install.cmd (it asks for administrator rights), or run this in an elevated PowerShell:
#   .\install.ps1 -Server http://192.168.1.10:8000 -Key <agent key> [-Name "Office PC"]
param(
    [string] $Server,
    [string] $Key,
    [string] $Name = $env:COMPUTERNAME
)

$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$taskName = 'WirePulse Agent'
$target = Join-Path $env:ProgramFiles 'WirePulse'
$data = Join-Path $env:ProgramData 'WirePulse'

$identity = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $identity.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this as Administrator (double-click install.cmd).'
}

Write-Host ''
Write-Host '  WirePulse agent setup' -ForegroundColor Green
Write-Host '  The hub address and agent key are on the dashboard, under "Add device".'
Write-Host ''

if (-not $Server) { $Server = Read-Host '  Hub address (for example http://192.168.1.10:8000)' }
$Server = $Server.Trim().TrimEnd('/')
if ($Server -notmatch '^https?://') { $Server = "http://$Server" }
if (-not $Key) { $Key = Read-Host '  Agent key' }
$Key = $Key.Trim()
$typed = Read-Host "  Name for this PC on the dashboard [$Name]"
if ($typed) { $Name = $typed.Trim() }

try {
    Invoke-WebRequest "$Server/api/version" -UseBasicParsing -TimeoutSec 5 | Out-Null
    Write-Host "  Hub reachable at $Server" -ForegroundColor Green
} catch {
    Write-Warning "Cannot reach $Server right now. The agent keeps retrying, so you can continue."
}

if (-not (Test-Path (Join-Path $env:SystemRoot 'System32\Npcap\wpcap.dll'))) {
    Write-Warning 'Npcap is not installed. Without it the agent lists connections but cannot count bytes.'
    Write-Host '  Opening the Npcap download page. Install it with the default options, then come back.'
    Start-Process 'https://npcap.com/#download'
    Read-Host '  Press Enter when Npcap is installed (or to continue without it)'
}

if (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) {
    Stop-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
    Get-Process wirepulse-agent -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 1
}

New-Item -ItemType Directory -Force -Path $target, $data | Out-Null
Copy-Item -Force (Join-Path $here 'wirepulse-agent.exe') (Join-Path $target 'wirepulse-agent.exe')
Copy-Item -Force (Join-Path $here 'uninstall.ps1') (Join-Path $target 'uninstall.ps1')

# Only administrators and SYSTEM can read the task, which holds the agent key.
$arguments = "--server $Server --key $Key --name `"$Name`" --id-file `"$data\device-id`""
$action = New-ScheduledTaskAction -Execute (Join-Path $target 'wirepulse-agent.exe') -Argument $arguments
$trigger = New-ScheduledTaskTrigger -AtStartup
$settings = New-ScheduledTaskSettingsSet `
    -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) `
    -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable
$principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest

Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Force | Out-Null
Start-ScheduledTask -TaskName $taskName

Write-Host ''
Write-Host "  Installed. $Name should appear on the dashboard within a few seconds." -ForegroundColor Green
Write-Host "  To remove it later: run $target\uninstall.ps1 as Administrator."
