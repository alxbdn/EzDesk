# Runs inside Windows Sandbox (see start.ps1). Drives EzDesk with the mouse only, like a user, and
# checks each step with the public IVirtualDesktopManager API, independently of EzDesk's own code.
#   1. Hold window B by its title bar at the right screen edge: EzDesk makes desktop 2 and carries B there.
#   2. Wheel up on the taskbar: back to desktop 1, where window A stayed.
#   3. Wheel down on the taskbar: desktop 2 again, with B.
param([string]$App = 'C:\EzDesk', [string]$Results = 'C:\results', [switch]$KeepOpen)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Results | Out-Null
$steps = [System.Collections.Generic.List[object]]::new()
function Step($name, [scriptblock]$check) {
    try { $ok = [bool](& $check); $err = $null } catch { $ok = $false; $err = $_.Exception.Message }
    $steps.Add([pscustomobject]@{ step = $name; pass = $ok; error = $err })
    $line = "[{0}] {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $err
    Write-Host $line
    Add-Content (Join-Path $Results 'progress.txt') $line
    $ok
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class E2E {
    [ComImport, Guid("a5cd92ff-29be-454c-8d04-d82879fb3f1b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IVirtualDesktopManager {
        [PreserveSig] int IsWindowOnCurrentVirtualDesktop(IntPtr hwnd, out bool onCurrent);
        [PreserveSig] int GetWindowDesktopId(IntPtr hwnd, out Guid desktop);
        [PreserveSig] int MoveWindowToDesktop(IntPtr hwnd, ref Guid desktop);
    }
    static readonly IVirtualDesktopManager Vdm = (IVirtualDesktopManager)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("aa509086-5ca9-4c25-8f95-589d3c07b48a")));
    public static bool OnCurrent(IntPtr h) { bool b; Marshal.ThrowExceptionForHR(Vdm.IsWindowOnCurrentVirtualDesktop(h, out b)); return b; }
    public static Guid Desktop(IntPtr h) { Guid g; Marshal.ThrowExceptionForHR(Vdm.GetWindowDesktopId(h, out g)); return g; }

    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, int dx, int dy, int data, IntPtr extra);
    public static void Down() { mouse_event(0x0002, 0, 0, 0, IntPtr.Zero); }
    public static void Up() { mouse_event(0x0004, 0, 0, 0, IntPtr.Zero); }
    public static void Wheel(int delta) { mouse_event(0x0800, 0, 0, delta, IntPtr.Zero); }
}
'@

function Wait-Until([scriptblock]$cond, [int]$seconds, [string]$what) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { if (& $cond) { return } ; Start-Sleep -Milliseconds 250 }
    throw "timed out after $seconds s waiting for $what"
}

function New-TestWindow([string]$title, [int]$x) {
    $code = "Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object Windows.Forms.Form; `$f.Text = '$title'; " +
            "`$f.StartPosition = 'Manual'; `$f.Location = New-Object Drawing.Point($x, 120); `$f.Size = New-Object Drawing.Size(520, 360); [Windows.Forms.Application]::Run(`$f)"
    Start-Process powershell -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-Command', $code | Out-Null
    Wait-Until { [E2E]::FindWindow($null, $title) -ne [IntPtr]::Zero } 30 "window '$title'"
    [E2E]::FindWindow($null, $title)
}

function Glide([int]$x0, [int]$y0, [int]$x1, [int]$y1, [int]$steps = 30) {
    for ($i = 1; $i -le $steps; $i++) {
        [void][E2E]::SetCursorPos([int]($x0 + ($x1 - $x0) * $i / $steps), [int]($y0 + ($y1 - $y0) * $i / $steps))
        Start-Sleep -Milliseconds 15
    }
}

New-Item -ItemType Directory -Force $Results | Out-Null
Add-Content (Join-Path $Results 'progress.txt') "scenario started $(Get-Date -Format s)"
$log = Join-Path $env:TEMP 'EzDesk-debug.log'
try {
    $null = Step 'taskbar is up' { Wait-Until { [E2E]::FindWindow('Shell_TrayWnd', $null) -ne [IntPtr]::Zero } 120 'the taskbar'; $true }
    $local = Join-Path $env:LOCALAPPDATA 'EzDesk-e2e'
    Copy-Item $App $local -Recurse -Force
    Start-Process (Join-Path $local 'EzDesk.exe')
    $null = Step 'EzDesk starts and adds its tray icon' { Wait-Until { (Test-Path $log) -and ((Get-Content $log -Raw) -match 'tray icon added') } 60 'tray icon added'; $true }
    Start-Sleep -Seconds 3

    $a = New-TestWindow 'EzDesk E2E A' 80
    $b = New-TestWindow 'EzDesk E2E B' 700
    $deskA = [E2E]::Desktop($a)

    $r = New-Object E2E+RECT; [void][E2E]::GetWindowRect($b, [ref]$r)
    $grabX = $r.Left + 160; $grabY = $r.Top + 14
    $sw = [E2E]::GetSystemMetrics(0); $sh = [E2E]::GetSystemMetrics(1)
    [void][E2E]::SetForegroundWindow($b)
    [void][E2E]::SetCursorPos($grabX, $grabY); Start-Sleep -Milliseconds 300
    [E2E]::Down(); Start-Sleep -Milliseconds 400
    Glide $grabX $grabY ($grabX + 40) ($grabY + 10) 10
    Glide ($grabX + 40) ($grabY + 10) ($sw - 2) ([int]($sh / 2)) 40
    Start-Sleep -Milliseconds 2500
    [E2E]::Up(); Start-Sleep -Seconds 2
    $null = Step 'holding B at the right edge carries it to a new desktop' {
        ([E2E]::Desktop($b) -ne $deskA) -and [E2E]::OnCurrent($b) -and -not [E2E]::OnCurrent($a)
    }

    $tb = [E2E]::FindWindow('Shell_TrayWnd', $null)
    $t = New-Object E2E+RECT; [void][E2E]::GetWindowRect($tb, [ref]$t)
    [void][E2E]::SetCursorPos([int]($t.Left + ($t.Right - $t.Left) * 0.2), [int](($t.Top + $t.Bottom) / 2)); Start-Sleep -Milliseconds 300
    [E2E]::Wheel(120); Start-Sleep -Seconds 2
    $null = Step 'wheel up on the taskbar goes back to desktop 1' { [E2E]::OnCurrent($a) -and -not [E2E]::OnCurrent($b) }

    [E2E]::Wheel(-120); Start-Sleep -Seconds 2
    $null = Step 'wheel down on the taskbar goes to desktop 2' { [E2E]::OnCurrent($b) -and -not [E2E]::OnCurrent($a) }
} catch {
    $steps.Add([pscustomobject]@{ step = 'scenario'; pass = $false; error = $_.Exception.Message })
    Write-Host "[FAIL] scenario $($_.Exception.Message)"
} finally {
    if (Test-Path $log) { Copy-Item $log (Join-Path $Results 'EzDesk-debug.log') -Force }
    $passed = -not ($steps | Where-Object { -not $_.pass })
    [ordered]@{ passed = $passed; windowsBuild = [Environment]::OSVersion.Version.Build; steps = $steps } |
        ConvertTo-Json -Depth 4 | Set-Content (Join-Path $Results 'result.json') -Encoding UTF8
    if (-not $KeepOpen) { Start-Sleep -Seconds 2; Stop-Computer -Force }
}
