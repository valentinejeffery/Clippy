param(
    [switch]$Remove
)

$ErrorActionPreference = "Stop"

$RegPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$AppName = "PersonalClippy"

if ($Remove) {
    if (Get-ItemProperty -Path $RegPath -Name $AppName -ErrorAction SilentlyContinue) {
        Remove-ItemProperty -Path $RegPath -Name $AppName
        Write-Host "Removed Personal Clippy from Windows startup." -ForegroundColor Yellow
    } else {
        Write-Host "Personal Clippy was not registered in Windows startup." -ForegroundColor Gray
    }
    exit 0
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Candidates = @(
    (Join-Path $RepoRoot "target\release\personal-clippy.exe"),
    (Join-Path $RepoRoot "target\x86_64-pc-windows-gnu\release\personal-clippy.exe")
)

$ExePath = $Candidates | Where-Object { Test-Path $_ } | Select-Object -First 1

if (-not $ExePath) {
    Write-Error "Could not find personal-clippy.exe. Build it first with: cargo build --release"
    exit 1
}

Set-ItemProperty -Path $RegPath -Name $AppName -Value "`"$ExePath`""
Write-Host "Enabled Personal Clippy auto-start: $ExePath" -ForegroundColor Green
