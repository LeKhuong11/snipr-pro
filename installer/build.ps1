# Packs target\release\snipr-pro.exe into target\release\snipr-pro.msi.
# Runs on GitHub, whose Windows machines come with WiX 3.14.
param([string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Version) {
    $Version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "(.+?)"').Groups[1].Value
}
$out = "$root\target\release"
Push-Location $root
try {
    & "$env:WIX\bin\candle.exe" -nologo -arch x64 "-dVersion=$Version" -ext WixUtilExtension `
        -out "$out\snipr-pro.wixobj" installer\snipr-pro.wxs
    if ($LASTEXITCODE -ne 0) { throw 'candle failed.' }
    # ICE91 only says that a file in the user's profile is not shared, which is intended.
    & "$env:WIX\bin\light.exe" -nologo -spdb -sice:ICE91 -ext WixUIExtension -ext WixUtilExtension `
        -out "$out\snipr-pro.msi" "$out\snipr-pro.wixobj"
    if ($LASTEXITCODE -ne 0) { throw 'light failed.' }
} finally { Pop-Location }
