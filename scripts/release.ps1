# Builds the exe and signs update.txt, which installed copies check for updates.
# Usage: raise the version in Cargo.toml, describe it in CHANGELOG.md, run this
# script, then publish a GitHub release tagged v<version> with both files from
# target\release attached.
# GitHub builds with -BuildOnly, because the signing key never leaves the author's computer.
param([switch]$NewKey, [switch]$BuildOnly)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$keyFile = Join-Path $env:USERPROFILE '.snipr-pro\signing.key'
$private = [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob

function ConvertTo-Hex([byte[]]$bytes) { -join ($bytes | ForEach-Object { $_.ToString('x2') }) }

function New-Manifest([string]$version, [byte[]]$exe) {
    $sha = [Security.Cryptography.SHA256]::Create()
    $signed = "$version`n$(ConvertTo-Hex $sha.ComputeHash($exe))"
    $key = [Security.Cryptography.CngKey]::Import([Convert]::FromBase64String([IO.File]::ReadAllText($keyFile)), $private)
    $hash = $sha.ComputeHash([Text.Encoding]::ASCII.GetBytes($signed))
    $signature = (New-Object Security.Cryptography.ECDsaCng $key).SignHash($hash)
    "$signed`n$(ConvertTo-Hex $signature)`n"
}

if ($NewKey) {
    # Copies already installed only trust the old key, so it must never be replaced.
    if (Test-Path $keyFile) { throw "$keyFile already exists." }
    # NullString: PowerShell turns $null into '', which would store the key in Windows.
    $options = New-Object Security.Cryptography.CngKeyCreationParameters
    $options.ExportPolicy = 'AllowPlaintextExport'
    $key = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, [NullString]::Value, $options)
    New-Item -ItemType Directory -Force (Split-Path $keyFile) | Out-Null
    [IO.File]::WriteAllText($keyFile, [Convert]::ToBase64String($key.Export($private)))
    [IO.File]::WriteAllBytes("$root\src\update.pub", $key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob))
    [IO.File]::WriteAllText("$root\src\update_test.txt", (New-Manifest '0.0.1' ([Text.Encoding]::ASCII.GetBytes('test'))))
    "Created $keyFile. Back it up: without it no update can be released."
    return
}

$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "(.+?)"').Groups[1].Value
$changes = [regex]::Match([IO.File]::ReadAllText("$root\CHANGELOG.md"), "(?ms)^## $([regex]::Escape($version))\b.*?\n(.*?)(?=^## |\z)")
if (-not $changes.Success) { throw "CHANGELOG.md has no section for $version." }
$exe = "$root\target\release\snipr-pro.exe"
# A running exe cannot be overwritten; the app deletes the .old file when it starts.
if (Test-Path $exe) { Move-Item -Force $exe "$exe.old" }

# Keeps this computer's folder names out of the exe.
$flags = @("--remap-path-prefix=$env:USERPROFILE\.cargo=cargo", "--remap-path-prefix=$root=.") |
    ForEach-Object { "'$_'" }
$config = "target.x86_64-pc-windows-gnu.rustflags=[$($flags -join ',')]"
Push-Location $root
try { cargo build --release --config $config } finally { Pop-Location }
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }

$bytes = [IO.File]::ReadAllBytes($exe)
if ([Text.Encoding]::ASCII.GetString($bytes).Contains($env:USERPROFILE)) { throw 'The exe contains your user folder.' }
if ($BuildOnly) { return }
[IO.File]::WriteAllText("$root\target\release\update.txt", (New-Manifest $version $bytes))
"Version $version is ready in target\release: attach snipr-pro.exe and update.txt to the release v$version."
"Release notes:`n$($changes.Groups[1].Value.Trim())"
