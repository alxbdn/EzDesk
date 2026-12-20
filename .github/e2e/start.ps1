# End-to-end test in Windows Sandbox: a throwaway Windows with no network, so your own desktops
# and windows are never touched. Builds the release folder, starts the sandbox, runs scenario.ps1
# inside it, and prints the result (also in dist\e2e\results\result.json).
# Needs the Windows Sandbox feature (Windows 10/11 Pro or Enterprise).
# Usage: powershell -ExecutionPolicy Bypass -File .\.github\e2e\start.ps1 [-SkipBuild] [-KeepOpen]
param([switch]$SkipBuild, [switch]$KeepOpen, [int]$TimeoutSeconds = 300)
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot)
$sandbox = Join-Path $env:WINDIR 'System32\WindowsSandbox.exe'
if (-not (Test-Path $sandbox)) { throw 'Windows Sandbox is not installed: turn on the "Windows Sandbox" optional feature.' }
if (Get-Process WindowsSandbox, WindowsSandboxClient, WindowsSandboxRemoteSession -ErrorAction SilentlyContinue) { throw 'A Windows Sandbox is already open. Close it first: only one can run at a time.' }

$app = Join-Path $root 'dist\EzDesk'
if (-not $SkipBuild -or -not (Test-Path "$app\EzDesk.exe")) {
    & (Join-Path $root '.github\scripts\build-release.ps1') -Version 0.0.1
}
$work = Join-Path $root 'dist\e2e'
$results = Join-Path $work 'results'
if (Test-Path $results) { Remove-Item $results -Recurse -Force }
New-Item -ItemType Directory -Force $results | Out-Null

$keep = if ($KeepOpen) { ' -KeepOpen' } else { '' }
$wsb = @"
<Configuration>
  <Networking>Disable</Networking>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <MappedFolders>
    <MappedFolder><HostFolder>$app</HostFolder><SandboxFolder>C:\EzDesk</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$PSScriptRoot</HostFolder><SandboxFolder>C:\e2e</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$results</HostFolder><SandboxFolder>C:\results</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand>
    <Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\e2e\scenario.ps1$keep</Command>
  </LogonCommand>
</Configuration>
"@
$wsbPath = Join-Path $work 'ezdesk-e2e.wsb'
Set-Content $wsbPath $wsb -Encoding UTF8
Write-Host 'Starting Windows Sandbox... (do not use the mouse inside it while the test runs)'
Start-Process $sandbox -ArgumentList "`"$wsbPath`""

$resultFile = Join-Path $results 'result.json'
$end = (Get-Date).AddSeconds($TimeoutSeconds)
while (-not (Test-Path $resultFile) -and (Get-Date) -lt $end) { Start-Sleep -Seconds 2 }
if (-not (Test-Path $resultFile)) { throw "No result after $TimeoutSeconds s. Look inside the sandbox window." }
Start-Sleep -Seconds 1
$r = Get-Content $resultFile -Raw | ConvertFrom-Json
foreach ($s in $r.steps) { Write-Host ("[{0}] {1} {2}" -f ($(if ($s.pass) { 'PASS' } else { 'FAIL' })), $s.step, $s.error) }
if (-not $r.passed) { Write-Host "EzDesk log: $results\EzDesk-debug.log"; exit 1 }
Write-Host "End-to-end passed on Windows build $($r.windowsBuild)."
