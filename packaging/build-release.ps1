[CmdletBinding()]
param(
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$cargoToml = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw -Encoding UTF8
$versionMatch = [regex]::Match($cargoToml, '(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"')
if (-not $versionMatch.Success) {
    throw 'Cannot read [package] version from Cargo.toml'
}
$version = $versionMatch.Groups[1].Value

$issPath = Join-Path $PSScriptRoot 'Taskly.iss'
$issVersion = [regex]::Match((Get-Content -LiteralPath $issPath -Raw -Encoding UTF8), '(?m)^#define\s+MyAppVersion\s+"([^"]+)"').Groups[1].Value
if ($issVersion -ne $version) {
    throw "packaging/Taskly.iss MyAppVersion ($issVersion) does not match Cargo.toml version ($version)"
}

$isccCandidates = @(
    $env:ISCC,
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
)
if (${env:ProgramFiles(x86)}) {
    $isccCandidates += (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
}
if ($env:ProgramFiles) {
    $isccCandidates += (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
}
$iscc = $isccCandidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $iscc) {
    throw 'Inno Setup 6 (ISCC.exe) not found. Set the ISCC environment variable to its full path.'
}

function Invoke-Checked {
    param([string]$FilePath, [string[]]$Arguments)
    & $FilePath @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$FilePath $($Arguments -join ' ') failed with exit code $LASTEXITCODE"
    }
}

Push-Location $root
try {
    if (-not $SkipTests) {
        Invoke-Checked 'cargo' @('test')
    }
    Invoke-Checked 'cargo' @('build', '--release')
} finally {
    Pop-Location
}

$exe = Join-Path $root 'target\release\taskly.exe'
if (-not (Test-Path -LiteralPath $exe)) {
    throw "Release executable not found: $exe"
}

$dist = Join-Path $root "dist\v$version"
if (Test-Path -LiteralPath $dist) {
    Remove-Item -LiteralPath $dist -Recurse -Force
}
New-Item -ItemType Directory -Path $dist -Force | Out-Null

$portableDirName = "Taskly-$version-windows-x64-portable"
$stage = Join-Path $root "target\package\$portableDirName"
if (Test-Path -LiteralPath $stage) {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
New-Item -ItemType Directory -Path $stage -Force | Out-Null
Copy-Item -LiteralPath $exe -Destination (Join-Path $stage 'Taskly.exe')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'README.txt') -Destination (Join-Path $stage 'README.txt')

$portableZip = Join-Path $dist "$portableDirName.zip"
[System.IO.Compression.ZipFile]::CreateFromDirectory(
    $stage,
    $portableZip,
    [System.IO.Compression.CompressionLevel]::Optimal,
    $true
)

Invoke-Checked $iscc @($issPath)

$installer = Join-Path $dist "Taskly-$version-windows-x64-setup.exe"
if (-not (Test-Path -LiteralPath $installer)) {
    throw "Inno Setup did not produce the expected installer: $installer"
}

$artifacts = Get-ChildItem -LiteralPath $dist -File |
    Where-Object { $_.Name -ne 'SHA256SUMS.txt' } |
    Sort-Object Name
$hashLines = foreach ($artifact in $artifacts) {
    $hash = (Get-FileHash -LiteralPath $artifact.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $($artifact.Name)"
}
$hashFile = Join-Path $dist 'SHA256SUMS.txt'
[System.IO.File]::WriteAllText($hashFile, (($hashLines -join "`n") + "`n"), [System.Text.Encoding]::ASCII)

Write-Host ''
Write-Host "Taskly v$version release artifacts:"
Get-ChildItem -LiteralPath $dist -File | Sort-Object Name | ForEach-Object {
    '{0,10:N0} bytes  {1}' -f $_.Length, $_.FullName
}
