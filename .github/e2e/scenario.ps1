# Runs on a throwaway Windows only: Windows Sandbox (see start.ps1) or a GitHub Actions runner.
# Drives EzDesk with the mouse only, like a user, and checks each step with the public
# IVirtualDesktopManager API and Explorer's registry state, independently of EzDesk's own code.
#   1. Hold window B 2.6 s at the right screen edge: EzDesk makes desktop 2, carries B there, and
#      makes no more desktops however long B stays at the edge (one new desktop per hold).
#   2. Wheel up on the taskbar: back to desktop 1, where window A stayed.
#   3. Wheel down on the taskbar: desktop 2 again, with B.
param([string]$App = 'C:\EzDesk', [string]$Results = 'C:\results', [switch]$KeepOpen)
$ErrorActionPreference = 'Stop'
$inSandbox = $env:USERNAME -eq 'WDAGUtilityAccount'
if (-not $inSandbox -and $env:GITHUB_ACTIONS -ne 'true') { throw 'scenario.ps1 only runs on a throwaway Windows: use start.ps1 (Windows Sandbox) or CI' }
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
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string cls, string title);
    public static IntPtr ByClass(string cls) { return FindWindow(cls, null); }
    public static IntPtr ByTitle(string title) { return FindWindow(null, title); }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, int dx, int dy, int data, IntPtr extra);
    public static void Down() { mouse_event(0x0002, 0, 0, 0, IntPtr.Zero); }
    public static void Up() { mouse_event(0x0004, 0, 0, 0, IntPtr.Zero); }
    public static void Wheel(int delta) { mouse_event(0x0800, 0, 0, delta, IntPtr.Zero); }

    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    public static string RootClassAt(int x, int y) {
        var p = new POINT { X = x, Y = y };
        var sb = new StringBuilder(256);
        GetClassName(GetAncestor(WindowFromPoint(p), 2), sb, 256);
        return sb.ToString();
    }
}
'@

function Note([string]$text) {
    Write-Host "  $text"
    Add-Content (Join-Path $Results 'progress.txt') "  $text"
}

# Index of the current desktop and the desktop count, straight from Explorer's registry state.
function Desk {
    $k = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops' -ErrorAction SilentlyContinue
    if (-not $k -or -not $k.VirtualDesktopIDs) { return 'desktops: n/a' }
    $ids = $k.VirtualDesktopIDs; $n = $ids.Length / 16
    $cur = $k.CurrentVirtualDesktop
    $i = if ($cur) { (0..($n - 1) | Where-Object { -not (Compare-Object $ids[($_ * 16)..($_ * 16 + 15)] $cur) } | Select-Object -First 1) } else { $null }
    "desktop $(if ($null -ne $i) { $i + 1 } else { '?' }) of $n"
}

function Wait-Until([scriptblock]$cond, [int]$seconds, [string]$what) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { if (& $cond) { return } ; Start-Sleep -Milliseconds 250 }
    throw "timed out after $seconds s waiting for $what"
}

function New-TestWindow([string]$title, [int]$x) {
    $script = Join-Path $env:TEMP "window-$x.ps1"
    Set-Content $script @"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
`$f = New-Object Windows.Forms.Form
`$f.Text = '$title'
`$f.StartPosition = 'Manual'
`$f.Location = New-Object Drawing.Point($x, 120)
`$f.Size = New-Object Drawing.Size(520, 360)
[Windows.Forms.Application]::Run(`$f)
"@
    Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', "`"$script`"" | Out-Null
    Wait-Until { [E2E]::ByTitle($title) -ne [IntPtr]::Zero } 90 "window '$title'"
    [E2E]::ByTitle($title)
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
    $null = Step 'taskbar is up' { Wait-Until { [E2E]::ByClass('Shell_TrayWnd') -ne [IntPtr]::Zero } 120 'the taskbar'; $true }
    $local = Join-Path $env:LOCALAPPDATA 'EzDesk-e2e'
    Copy-Item $App $local -Recurse -Force
    # The sandbox inherits Smart App Control, which blocks the unsigned EzDesk.exe. The sandbox is
    # thrown away at the end, so turn it off here only, never on a real machine.
    $ci = 'HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy'
    if ($inSandbox -and (Get-ItemProperty $ci -ErrorAction SilentlyContinue).VerifiedAndReputablePolicyState -ne 0) {
        Set-ItemProperty $ci VerifiedAndReputablePolicyState 0 -Type DWord
        & CiTool.exe --refresh --json | Out-Null
    }
    $null = Step 'EzDesk.exe is allowed to run' { Start-Process (Join-Path $local 'EzDesk.exe'); $true }
    $null = Step 'EzDesk starts and adds its tray icon' { Wait-Until { (Test-Path $log) -and ((Get-Content $log -Raw) -match 'tray icon added') } 60 'tray icon added'; $true }
    Start-Sleep -Seconds 3

    $a = New-TestWindow 'EzDesk E2E A' 80
    $b = New-TestWindow 'EzDesk E2E B' 700
    $deskA = [E2E]::Desktop($a)
    Note "before the drag: $(Desk)"

    $r = New-Object E2E+RECT; [void][E2E]::GetWindowRect($b, [ref]$r)
    $grabX = $r.Left + 160; $grabY = $r.Top + 14
    $sw = [E2E]::GetSystemMetrics(0); $sh = [E2E]::GetSystemMetrics(1)
    [void][E2E]::SetForegroundWindow($b)
    [void][E2E]::SetCursorPos($grabX, $grabY); Start-Sleep -Milliseconds 300
    [E2E]::Down(); Start-Sleep -Milliseconds 400
    Glide $grabX $grabY ($grabX + 40) ($grabY + 10) 10
    Glide ($grabX + 40) ($grabY + 10) ($sw - 2) ([int]($sh / 2)) 40
    Start-Sleep -Milliseconds 2600   # long enough for 3 switches: only the first may make a desktop
    [E2E]::Up(); Start-Sleep -Seconds 2
    Note "after the drop: $(Desk)"
    $null = Step 'holding B 2.6 s at the right edge makes exactly one new desktop and carries B there' {
        ((Desk) -eq 'desktop 2 of 2') -and ([E2E]::Desktop($b) -ne $deskA) -and [E2E]::OnCurrent($b) -and -not [E2E]::OnCurrent($a)
    }

    $tb = [E2E]::ByClass('Shell_TrayWnd')
    $t = New-Object E2E+RECT; [void][E2E]::GetWindowRect($tb, [ref]$t)
    $wx = [int]($t.Left + ($t.Right - $t.Left) * 0.2); $wy = [int](($t.Top + $t.Bottom) / 2)
    [void][E2E]::SetCursorPos($wx, $wy); Start-Sleep -Milliseconds 300
    Note "wheel at ($wx, $wy) over '$([E2E]::RootClassAt($wx, $wy))'"
    [E2E]::Wheel(120); Start-Sleep -Seconds 2
    Note "after wheel up: $(Desk)"
    $null = Step 'wheel up on the taskbar goes back to desktop 1' { ((Desk) -eq 'desktop 1 of 2') -and [E2E]::OnCurrent($a) -and -not [E2E]::OnCurrent($b) }

    [E2E]::Wheel(-120); Start-Sleep -Seconds 2
    Note "after wheel down: $(Desk)"
    $null = Step 'wheel down on the taskbar goes to desktop 2' { ((Desk) -eq 'desktop 2 of 2') -and [E2E]::OnCurrent($b) -and -not [E2E]::OnCurrent($a) }
} catch {
    $steps.Add([pscustomobject]@{ step = 'scenario'; pass = $false; error = $_.Exception.Message })
    Write-Host "[FAIL] scenario $($_.Exception.Message)"
} finally {
    if (Test-Path $log) { Copy-Item $log (Join-Path $Results 'EzDesk-debug.log') -Force }
    $passed = -not ($steps | Where-Object { -not $_.pass })
    [ordered]@{ passed = $passed; windowsBuild = [Environment]::OSVersion.Version.Build; steps = $steps } |
        ConvertTo-Json -Depth 4 | Set-Content (Join-Path $Results 'result.json') -Encoding UTF8
    if ($inSandbox -and -not $KeepOpen) { Start-Sleep -Seconds 2; Stop-Computer -Force }
    if (-not $passed) { exit 1 }
}
