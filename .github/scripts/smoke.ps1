# Idle smoke test: runs EzDesk.exe untouched and checks that it costs nothing while nothing happens.
#   CPU over the window      < MaxCpuPercent of one core (no timer should tick at rest)
#   Working set              < MaxWorkingSetMB
#   Handles, GDI and USER objects do not grow while idle
# EzDesk closes any other running copy when it starts, so this refuses to run next to one.
# Usage: .\.github\scripts\smoke.ps1 [-Exe target\release\EzDesk.exe] [-Seconds 45] [-Out dist\smoke.json]
param(
    [string]$Exe,
    [int]$Seconds = 45,
    [int]$WarmupSeconds = 10,
    [double]$MaxCpuPercent = 1.0,
    [int]$MaxWorkingSetMB = 60,
    [string]$Out
)
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot)
if (-not $Exe) { $Exe = Join-Path $root 'target\release\EzDesk.exe' }
if (-not (Test-Path $Exe)) { throw "$Exe not found: run cargo build --release first" }
if (Get-Process EzDesk -ErrorAction SilentlyContinue) { throw 'EzDesk is already running here. Exit it first: starting another copy closes it.' }

Add-Type -Namespace Smoke -Name Gui -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetGuiResources(System.IntPtr process, uint flags);'
$log = Join-Path $env:TEMP 'EzDesk-debug.log'
Remove-Item $log -ErrorAction SilentlyContinue

function Sample($p) {
    $p.Refresh()
    [pscustomobject]@{
        Cpu     = $p.TotalProcessorTime.TotalSeconds
        WsMB    = [math]::Round($p.WorkingSet64 / 1MB, 1)
        Handles = $p.HandleCount
        Gdi     = [Smoke.Gui]::GetGuiResources($p.Handle, 0)
        User    = [Smoke.Gui]::GetGuiResources($p.Handle, 1)
    }
}

$p = Start-Process $Exe -ArgumentList '--startup' -PassThru
try {
    Start-Sleep -Seconds $WarmupSeconds
    if ($p.HasExited) { throw "EzDesk exited during warm-up (code $($p.ExitCode))" }
    $logText = if (Test-Path $log) { Get-Content $log -Raw } else { '' }
    if ($logText -notmatch 'tray icon added') { throw "EzDesk did not reach 'tray icon added'. Log:`n$logText" }
    $a = Sample $p
    Start-Sleep -Seconds $Seconds
    if ($p.HasExited) { throw "EzDesk exited while idle (code $($p.ExitCode))" }
    $b = Sample $p
} finally {
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
}

$cpuPercent = [math]::Round(100 * ($b.Cpu - $a.Cpu) / $Seconds, 3)
$result = [ordered]@{
    seconds        = $Seconds
    cpuPercent     = $cpuPercent
    workingSetMB   = $b.WsMB
    handles        = @($a.Handles, $b.Handles)
    gdiObjects     = @($a.Gdi, $b.Gdi)
    userObjects    = @($a.User, $b.User)
    log            = @(($logText -split "`r?`n") | Where-Object { $_ } | Select-Object -First 8)
}
$result | ConvertTo-Json | Write-Host
if ($Out) { New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null; $result | ConvertTo-Json | Set-Content $Out -Encoding UTF8 }

$fail = @()
if ($cpuPercent -gt $MaxCpuPercent) { $fail += "CPU $cpuPercent% while idle (max $MaxCpuPercent%)" }
if ($b.WsMB -gt $MaxWorkingSetMB) { $fail += "working set $($b.WsMB) MB (max $MaxWorkingSetMB MB)" }
if ($b.Handles -gt $a.Handles + 10) { $fail += "handles grew $($a.Handles) -> $($b.Handles)" }
if ($b.Gdi -gt $a.Gdi + 2) { $fail += "GDI objects grew $($a.Gdi) -> $($b.Gdi)" }
if ($b.User -gt $a.User + 2) { $fail += "USER objects grew $($a.User) -> $($b.User)" }
if ($fail) { throw ("Idle smoke failed:`n  " + ($fail -join "`n  ")) }
Write-Host "Idle smoke passed: $cpuPercent% CPU, $($b.WsMB) MB, no handle growth over $Seconds s."
