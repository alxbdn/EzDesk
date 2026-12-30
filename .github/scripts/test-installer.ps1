# Clicks through EzDesk-setup.exe on a throwaway Windows (a GitHub Actions runner) and checks what it leaves:
# normal mode, then admin mode over it, then uninstall. Saves pictures of each page in light and dark.
param([Parameter(Mandatory)] [string]$Setup, [string]$Shots = 'dist\installer-shots')
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'test-installer.ps1 changes Windows settings: it only runs on GitHub Actions' }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e); }
'@
[void][Win]::SetProcessDPIAware()
$Setup = (Resolve-Path $Setup).Path
New-Item -ItemType Directory -Force $Shots | Out-Null
$Shots = (Resolve-Path $Shots).Path
$A = [Windows.Automation.AutomationElement]
$True_ = [Windows.Automation.Condition]::TrueCondition
$normalDir = "$env:LOCALAPPDATA\Programs\EzDesk"
$adminDir = "$env:ProgramFiles\EzDesk"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$advanced = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$uninstall = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\EzDesk_is1'

function Assert([bool]$ok, [string]$what) { if (-not $ok) { throw "FAIL: $what" }; Write-Host "ok: $what" }
function Wait-For([scriptblock]$check, [string]$what, [int]$seconds = 40) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { $r = & $check; if ($r) { return $r }; Start-Sleep -Milliseconds 300 }
    Save-Screen 'timeout'
    throw "timed out waiting for $what"
}
function Save-Screen([string]$name) {
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $i = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen(0, 0, 0, 0, $i.Size); $g.Dispose()
    $i.Save("$Shots\$name.png"); $i.Dispose()
}
function Get-Wizard { $A::RootElement.FindAll('Children', $True_) | Where-Object { $_.Current.Name -eq 'EzDesk Setup' -and $_.Current.ClassName -eq 'TWizardForm' -and -not $_.Current.IsOffscreen } | Select-Object -First 1 }
function Get-Control([string]$name) {
    $w = Get-Wizard
    if ($w) { $w.FindAll('Descendants', $True_) | Where-Object { $_.Current.Name -replace '&' -eq $name -and -not $_.Current.IsOffscreen } | Select-Object -First 1 }
}
function Save-Wizard([string]$name) {
    $w = Get-Wizard
    [void][Win]::SetCursorPos(0, 0)
    [void][Win]::SetForegroundWindow([IntPtr]$w.Current.NativeWindowHandle); Start-Sleep -Milliseconds 700
    $r = $w.Current.BoundingRectangle
    $i = New-Object Drawing.Bitmap ([int]$r.Width), ([int]$r.Height)
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen([int]$r.X, [int]$r.Y, 0, 0, $i.Size); $g.Dispose()
    $i.Save("$Shots\$name.png"); $i.Dispose()
}
function Click([string]$name) {
    $c = Wait-For { Get-Control $name } "'$name'"
    [void][Win]::SetForegroundWindow([IntPtr](Get-Wizard).Current.NativeWindowHandle)
    $r = $c.Current.BoundingRectangle
    [void][Win]::SetCursorPos([int]($r.X + 12), [int]($r.Y + $r.Height / 2)); Start-Sleep -Milliseconds 150
    [Win]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); [Win]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 300
}
# Start-Process -Wait also waits for the EzDesk that the installer starts.
function Start-Silently([string]$exe) {
    $s = Start-Process $exe -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES' -PassThru
    if (-not $s.WaitForExit(90000)) { throw "$exe did not finish in 90 s" }
}
function Test-InstallEnabled { (Get-Control 'Install').Current.IsEnabled }
function Set-Theme([int]$light) {
    $k = 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize'
    if (-not (Test-Path $k)) { New-Item $k -Force | Out-Null }
    Set-ItemProperty $k AppsUseLightTheme $light -Type DWord
}
$settings = 'Start with Windows', 'Show the desktop number near the clock', 'Show apps from all desktops on the taskbar'

try {
    Set-Theme 0
    $p = Start-Process $Setup -PassThru
    [void](Wait-For { Get-Control 'Install' } 'the dark first page')
    Save-Wizard 'dark-1-start'
    Click 'Cancel'
    Assert ($p.WaitForExit(20000)) 'the installer closes'

    Set-Theme 1
    $p = Start-Process $Setup -PassThru
    [void](Wait-For { Get-Control 'Install' } 'the first page')
    Save-Wizard 'light-1-start'
    Assert (-not (Test-InstallEnabled)) 'Install is off at the start'
    Click $settings[0]; Click $settings[1]
    Assert (-not (Test-InstallEnabled)) 'Install stays off with two settings'
    Click $settings[2]
    Assert (Test-InstallEnabled) 'Install is on with all three settings'
    Save-Wizard 'light-2-ready'
    Click $settings[1]
    Assert (-not (Test-InstallEnabled)) 'Install goes off again when a setting is cleared'
    Click $settings[1]
    Click 'Install'
    [void](Wait-For { Get-Control 'Finish' } 'the last page' 90)
    Save-Wizard 'light-3-done'
    Click 'Finish'
    Assert ($p.WaitForExit(20000)) 'the installer closes'

    foreach ($f in 'EzDesk.exe', 'VirtualDesktopAccessor.dll', 'VirtualDesktopAccessor-win10.dll', 'LICENSE.txt') { Assert (Test-Path "$normalDir\$f") "normal mode has $f" }
    Assert ((Get-ItemProperty $run).EzDesk -eq "`"$normalDir\EzDesk.exe`" --startup") 'normal mode starts with Windows'
    Assert ((Get-ItemProperty $advanced).VirtualDesktopTaskbarFilter -eq 0) 'the taskbar shows apps from all desktops'
    Assert (Test-Path "HKCU:\$uninstall") 'normal mode is in the installed apps'
    Assert ([bool](Wait-For { Get-Process EzDesk -ErrorAction SilentlyContinue | Where-Object Path -eq "$normalDir\EzDesk.exe" } 'EzDesk from the normal folder')) 'EzDesk runs in normal mode'
    Assert ([bool](Wait-For { Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' | ForEach-Object { Get-ItemProperty $_.PSPath } | Where-Object { $_.ExecutablePath -like '*EzDesk.exe' -and $_.IsPromoted -eq 1 } } 'the number near the clock')) 'Windows shows the number near the clock'
    Save-Screen 'desktop-normal'

    Start-Silently $Setup
    Assert ([bool](Wait-For { Get-Process EzDesk -ErrorAction SilentlyContinue } 'EzDesk after an update')) 'an update restarts EzDesk'
    Assert (Wait-For { @(Get-Process EzDesk -ErrorAction SilentlyContinue).Count -eq 1 } 'a single EzDesk (its short --probe copy is gone)') 'an update leaves one EzDesk'

    Set-Theme 0
    $p = Start-Process $Setup -ArgumentList "/LOG=`"$Shots\setup.txt`"" -PassThru
    [void](Wait-For { Get-Control 'Install' } 'the first page again')
    Assert (Test-InstallEnabled) 'an update keeps the three settings'
    Click 'Admin mode'
    Assert (-not (Get-Control $settings[0]).Current.IsEnabled) 'admin mode always starts with Windows'
    Save-Wizard 'dark-2-admin'
    Click 'Install'
    [void](Wait-For { Get-Control 'Finish' } 'the last page of admin mode' 120)
    Save-Wizard 'dark-3-done'
    Click 'Finish'
    Assert ($p.WaitForExit(60000)) 'the installer closes'

    foreach ($f in 'EzDesk.exe', 'VirtualDesktopAccessor.dll', 'VirtualDesktopAccessor-win10.dll') { Assert (Test-Path "$adminDir\$f") "admin mode has $f" }
    $task = Get-ScheduledTask -TaskName EzDesk
    Assert ($task.Principal.RunLevel -eq 'Highest') 'the EzDesk task has admin rights'
    Assert ($task.Principal.UserId -like "*$env:USERNAME") 'the EzDesk task is for the person who installed it'
    $users = (Get-Acl $adminDir).Access | Where-Object { $_.IdentityReference -like '*\Users' -and $_.AccessControlType -eq 'Allow' -and $_.FileSystemRights -match 'Write|Modify|FullControl' }
    Assert (-not $users) 'only administrators write to the admin folder'
    Assert (Test-Path "HKLM:\$uninstall") 'admin mode is in the installed apps'
    Assert (-not (Test-Path "$normalDir\EzDesk.exe")) 'admin mode replaces normal mode'
    Assert (-not (Test-Path "HKCU:\$uninstall")) 'normal mode is no longer in the installed apps'
    Assert (-not (Get-ItemProperty $run).EzDesk) 'only the task starts EzDesk'
    [void](Wait-For { Get-Process EzDesk -ErrorAction SilentlyContinue | Where-Object Path -eq "$adminDir\EzDesk.exe" } 'EzDesk in admin mode')
    Assert (Wait-For { @(Get-Process EzDesk -ErrorAction SilentlyContinue).Count -eq 1 } 'a single EzDesk (its short --probe copy is gone)') 'one EzDesk runs in admin mode'

    Start-Silently "$adminDir\unins000.exe"
    [void](Wait-For { -not (Test-Path $adminDir) } 'the admin folder to go')
    Assert (-not (Get-ScheduledTask -TaskName EzDesk -ErrorAction SilentlyContinue)) 'uninstall removes the task'
    Assert (-not (Get-Process EzDesk -ErrorAction SilentlyContinue)) 'uninstall stops EzDesk'

    Start-Silently $Setup
    Assert (Test-Path "$normalDir\EzDesk.exe") 'a silent installation works'
    [void](Wait-For { Get-Process EzDesk -ErrorAction SilentlyContinue } 'EzDesk after a silent installation')
    Start-Silently "$normalDir\unins000.exe"
    [void](Wait-For { -not (Test-Path "$normalDir\EzDesk.exe") } 'the normal folder to go')
    Assert (-not (Get-ItemProperty $run).EzDesk) 'uninstall removes the startup entry'
    Assert (-not (Get-Process EzDesk -ErrorAction SilentlyContinue)) 'uninstall stops EzDesk in normal mode'
    Write-Host 'Installer OK'
} catch {
    Save-Screen 'failure'
    throw
}
