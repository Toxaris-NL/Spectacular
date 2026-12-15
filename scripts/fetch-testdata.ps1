<#
.SYNOPSIS
  Downloads test oracles and (optionally) tools. Safe to re-run; existing downloads are skipped.
.EXAMPLE
  scripts\fetch-testdata.ps1
  scripts\fetch-testdata.ps1 -Z88dk -Docs
  scripts\fetch-testdata.ps1 -SkipSst
.NOTES
  Requires git. Uses Invoke-WebRequest and Expand-Archive (PowerShell 5.1+ or pwsh 7).
#>
param([switch]$Z88dk, [switch]$Docs, [switch]$SkipSst)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # much faster downloads on Windows PowerShell 5.1

$Root = Resolve-Path (Join-Path $PSScriptRoot '..')
$TD = Join-Path $Root 'testdata'
New-Item -ItemType Directory -Force -Path $TD | Out-Null
if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw 'git is required' }

# 1. SingleStepTests/z80: the main CPU oracle (large, several hundred MB)
if (-not $SkipSst) {
  $sst = Join-Path $TD 'singlesteptests'
  if (Test-Path (Join-Path $sst 'v1')) { Write-Host '[sst] already present' }
  else {
    Write-Host '[sst] cloning SingleStepTests/z80 ...'
    git clone --depth 1 https://github.com/SingleStepTests/z80 $sst
    if ($LASTEXITCODE -ne 0) { throw 'git clone failed' }
  }
}

# 2. z80test 1.2a: prebuilt .tap files from the release zip
$zt = Join-Path $TD 'z80test'
if ((Test-Path $zt) -and (Get-ChildItem $zt -Filter *.tap -ErrorAction SilentlyContinue)) { Write-Host '[z80test] already present' }
else {
  Write-Host '[z80test] downloading ...'
  New-Item -ItemType Directory -Force -Path $zt | Out-Null
  $zip = Join-Path $TD 'z80test.zip'
  $ex = Join-Path $TD 'z80test-extract'
  Invoke-WebRequest -Uri 'https://github.com/raxoft/z80test/releases/download/v1.2a/z80test-1.2a.zip' -OutFile $zip
  Expand-Archive -Path $zip -DestinationPath $ex -Force
  Get-ChildItem $ex -Recurse -File | Where-Object { $_.Extension -in '.tap', '.txt' } | Copy-Item -Destination $zt -Force
  Remove-Item $ex -Recurse -Force; Remove-Item $zip -Force
}

# 3. Fuse Z80 core test vectors
$fz = Join-Path $TD 'fuse'
New-Item -ItemType Directory -Force -Path $fz | Out-Null
foreach ($f in 'tests.in', 'tests.expected') {
  $p = Join-Path $fz $f
  if ((Test-Path $p) -and ((Get-Item $p).Length -gt 0)) { Write-Host "[fuse] $f already present" }
  else {
    Write-Host "[fuse] downloading $f"
    Invoke-WebRequest -Uri "https://raw.githubusercontent.com/fuse-emulator/fuse/master/z80/tests/$f" -OutFile $p
  }
}

# 4. zexdoc/zexall are supplied by you. Expected in testdata\zex\
$zx = Join-Path $TD 'zex'
New-Item -ItemType Directory -Force -Path $zx | Out-Null
foreach ($f in 'zexdoc.com', 'zexall.com') {
  $old = Join-Path $TD $f; $new = Join-Path $zx $f
  if ((Test-Path $old) -and -not (Test-Path $new)) { Move-Item $old $new; Write-Host "[zex] moved $f into testdata\zex\" }
  if (Test-Path $new) { Write-Host "[zex] $f OK" } else { Write-Host "[zex] MISSING: put $f in testdata\zex\" -ForegroundColor Yellow }
}

# 5. Optional: z88dk
if ($Z88dk) {
  $zd = Join-Path $Root 'tools\z88dk'
  if (Test-Path $zd) { Write-Host '[z88dk] already present' }
  else {
    Write-Host '[z88dk] querying latest release ...'
    $rel = Invoke-RestMethod -Uri 'https://api.github.com/repos/z88dk/z88dk/releases/latest' -Headers @{ 'User-Agent' = 'spectacular-fetch' }
    $asset = $rel.assets | Where-Object { $_.name -match 'win32|win64' } | Select-Object -First 1
    if (-not $asset) {
      Write-Host '[z88dk] no Windows asset found. Download manually from https://github.com/z88dk/z88dk/releases and extract into tools\z88dk' -ForegroundColor Yellow
    } else {
      $arc = Join-Path $Root 'tools\z88dk-download.zip'
      Write-Host "[z88dk] downloading $($asset.browser_download_url)"
      Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $arc
      Expand-Archive -Path $arc -DestinationPath (Join-Path $Root 'tools') -Force
      Remove-Item $arc -Force
      Write-Host '[z88dk] extracted under tools\ (set ZCCCFG and add bin to PATH, see docs\TESTING.md)'
    }
  }
}

# 6. Optional: reference PDFs (not redistributed in the repo)
if ($Docs) {
  $ext = Join-Path $Root 'docs\reference\external'
  New-Item -ItemType Directory -Force -Path $ext | Out-Null
  $out = Join-Path $ext 'z80-documented.pdf'
  if ((Test-Path $out) -and ((Get-Item $out).Length -gt 0)) { Write-Host '[docs] already present' }
  else {
    try { Invoke-WebRequest -Uri 'http://www.z80.info/zip/z80-documented.pdf' -OutFile $out }
    catch {
      try { Invoke-WebRequest -Uri 'http://datasheets.chipdb.org/Zilog/Z80/z80-documented-0.90.pdf' -OutFile $out }
      catch { Write-Host '[docs] could not download Z80 Documented; get it manually' -ForegroundColor Yellow }
    }
  }
}
Write-Host 'done.'
