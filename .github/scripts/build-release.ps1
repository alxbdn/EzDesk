# Builds the installer: dist\EzDesk-setup.exe (its files are also in dist\EzDesk)
# Builds EzDesk.exe with cargo (or takes a prebuilt one), and downloads VirtualDesktopAccessor (pinned
# versions, SHA256-checked) unless local copies are given.
# Usage:  powershell -ExecutionPolicy Bypass -File .\.github\scripts\build-release.ps1 -Version 1.4.0 [-Exe <path>] [-Dll <path>] [-Dll10 <path>]
param(
    [Parameter(Mandatory)] [string]$Version,
    [string]$Exe, [string]$Dll, [string]$Dll10,
    [string]$OutDir
)
$ErrorActionPreference = 'Stop'
$root  = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $OutDir) { $OutDir = Join-Path $root 'dist' }   # PS 5.1: $PSScriptRoot is empty inside param defaults
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$DllUrl       = 'https://github.com/Ciantic/VirtualDesktopAccessor/releases/download/2024-12-16-windows11/VirtualDesktopAccessor.dll'
$DllSha256    = '8740C572A1C000E3B87FFEB1E4C397EAE9AF3BD4A2ABDC3BCFFACAB4493F8FF5'
$Dll10Url     = 'https://github.com/Ciantic/VirtualDesktopAccessor/releases/download/2019-windows10/VirtualDesktopAccessor.dll'
$Dll10Sha256  = '145431BC2090281838DE31824BC829DD35688B13488F4850F4BC5F25F5E599DA'
$InnoVersion  = '6.7.4'
$InnoUrl      = 'https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe'
$InnoSha256   = 'A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C'

function Get-Verified($url, $sha, $dest) {
    Invoke-WebRequest -UseBasicParsing $url -OutFile $dest
    $h = (Get-FileHash $dest).Hash
    if ($h -ne $sha) { throw "SHA256 mismatch for $url`n  expected $sha`n  got      $h" }
}

$stage = Join-Path $OutDir 'EzDesk'
if (Test-Path $OutDir) { Remove-Item $OutDir -Recurse -Force }
New-Item -ItemType Directory -Force "$stage\admin" | Out-Null

# --- EzDesk.exe ----------------------------------------------------------------------------------
if (-not $Exe) {
    $env:EZDESK_VERSION = $Version                                   # shown in the exe's properties
    Push-Location $root
    try { cargo build --release; if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" } } finally { Pop-Location }
    $Exe = Join-Path $root 'target\release\EzDesk.exe'
}
Copy-Item $Exe "$stage\EzDesk.exe"

# --- VirtualDesktopAccessor ----------------------------------------------------------------------
if ($Dll) {
    if ((Get-FileHash $Dll).Hash -ne $DllSha256) { throw "Local DLL $Dll does not match the pinned SHA256" }
    Copy-Item $Dll "$stage\VirtualDesktopAccessor.dll"
} else { Get-Verified $DllUrl $DllSha256 "$stage\VirtualDesktopAccessor.dll" }
if ($Dll10) {
    if ((Get-FileHash $Dll10).Hash -ne $Dll10Sha256) { throw "Local DLL $Dll10 does not match the pinned SHA256" }
    Copy-Item $Dll10 "$stage\VirtualDesktopAccessor-win10.dll"
} else { Get-Verified $Dll10Url $Dll10Sha256 "$stage\VirtualDesktopAccessor-win10.dll" }   # Windows 10 build

# --- App files -----------------------------------------------------------------------------------
Copy-Item "$root\admin\*.ps1" "$stage\admin"
Copy-Item "$root\LICENSE" "$stage\LICENSE.txt"
Copy-Item "$root\THIRD-PARTY-NOTICES.md" "$stage\THIRD-PARTY-NOTICES.txt"

# --- Installer -----------------------------------------------------------------------------------
$inno = Join-Path $env:TEMP "ezdesk-innosetup-$InnoVersion"
$iscc = "$inno\ISCC.exe"
if (-not (Test-Path $iscc)) {
    Get-Verified $InnoUrl $InnoSha256 "$inno-setup.exe"
    $p = Start-Process "$inno-setup.exe" -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/CURRENTUSER', '/PORTABLE=1', "/DIR=`"$inno`"" -Wait -PassThru
    if ($p.ExitCode -ne 0 -or -not (Test-Path $iscc)) { throw "Inno Setup did not unpack ($($p.ExitCode))" }
}
$numeric = [regex]::Match($Version, '^\d+(\.\d+){0,3}').Value
& $iscc /Q "/DAppVersion=$Version" "/DNumericVersion=$numeric" "/O$OutDir" "$root\installer\EzDesk.iss" | Out-Host
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed ($LASTEXITCODE)" }
$setup = Join-Path $OutDir 'EzDesk-setup.exe'
$sha = (Get-FileHash $setup).Hash
Set-Content "$setup.sha256" -Encoding ASCII -Value "$sha  EzDesk-setup.exe"
Write-Host "Built $setup  ($([math]::Round((Get-Item $setup).Length / 1MB, 2)) MB)  SHA256 $sha"
