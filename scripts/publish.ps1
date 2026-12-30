# Publishes a release on GitHub, after checking that installed copies will accept it.
# The build workflow runs this for a tag. With -CheckOnly nothing is published.
param([Parameter(Mandatory)][string]$Tag, [Parameter(Mandatory)][string]$Built, [switch]$CheckOnly)
$ErrorActionPreference = 'Stop'
# Shows the reason on the page of the run, which needs no login, unlike the log.
trap {
    "::error::$_"
    exit 1
}
$root = Split-Path $PSScriptRoot
$manifest = "$root\target\release\update.txt"
$Built = (Resolve-Path $Built).Path
$exe = "$Built\snipr-pro.exe"
$msi = "$Built\snipr-pro.msi"

function Get-Sha256([string]$path) { (Get-FileHash $path -Algorithm SHA256).Hash.ToLower() }

$lines = [IO.File]::ReadAllText($manifest).Trim() -split "`n"
$version, $hash = $lines[0..1]
if ($Tag -cne "v$version") { throw "The tag is $Tag, but update.txt is for $version. Run scripts\release.ps1 and commit." }
if ((Get-Sha256 $exe) -cne $hash) { throw 'GitHub built a different exe than the signed one. Run scripts\release.ps1 on the tagged code and commit.' }

$key = [Security.Cryptography.CngKey]::Import([IO.File]::ReadAllBytes("$root\src\update.pub"),
    [Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
function Test-Signature([string]$text, [string]$signature) {
    $signed = [Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($text))
    $bytes = [byte[]]@(for ($i = 0; $i -lt $signature.Length; $i += 2) { [Convert]::ToByte($signature.Substring($i, 2), 16) })
    (New-Object Security.Cryptography.ECDsaCng $key).VerifyHash($signed, $bytes)
}
if (-not (Test-Signature "$version`n$hash" $lines[2])) { throw 'The signature in update.txt is wrong.' }
$notes = $lines[4..($lines.Count - 1)] -join "`n"
if ($lines.Count -lt 5 -or -not (Test-Signature "$version`n$hash`n$notes" $lines[3])) { throw 'The notes in update.txt are missing or their signature is wrong.' }

$changes = [regex]::Match([IO.File]::ReadAllText("$root\CHANGELOG.md"),
    "(?ms)^## $([regex]::Escape($version)) - \d{4}-\d\d-\d\d\s*?\n(.*?)(?=^## |\z)")
if (-not $changes.Success) { throw "CHANGELOG.md has no dated section for $version." }
$notes = @"
**Download ``snipr-pro.msi``** and open it to install. The other two files are for updates from within the app.

$($changes.Groups[1].Value.Trim())

SHA-256:
``````
$(Get-Sha256 $msi)  snipr-pro.msi
$hash  snipr-pro.exe
``````
"@
if ($CheckOnly) { return $notes }

$notesFile = "$Built\notes.md"
[IO.File]::WriteAllText($notesFile, $notes)
gh release create $Tag $msi $exe $manifest --verify-tag --latest --title $Tag --notes-file $notesFile
if ($LASTEXITCODE -ne 0) { throw 'GitHub did not create the release.' }
