# Builds Tesseract from source without the parts Snipr Pro does not need, and puts it
# in $Out together with the language data. Needs Visual Studio, so it runs on GitHub.
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
# Shows the reason on the page of the run, which needs no login, unlike the log.
trap {
    "::error::$("$_ (line $($_.InvocationInfo.ScriptLineNumber))" -replace "`r?`n", '%0A')"
    exit 1
}
$leptonica = '13275a278eb55b5746e33f95fbf5a2c8f604b3ab' # 1.87.0
$tesseract = 'fd17c671c51d6f752f5497345b8cd789297042a6' # 5.5.6
$languageData = '87416418657359cb625c412a48b6e1d6d41c29bd'
# Parts of Windows. Anything else would have to be shipped along.
$allowedLibraries = 'KERNEL32.dll', 'USER32.dll', 'ADVAPI32.dll', 'WS2_32.dll', 'bcrypt.dll'
$work = "$(Split-Path $PSScriptRoot)\target\ocr"
$installed = "$work\installed"

function Invoke-Checked([string]$program, [string[]]$arguments) {
    $output = & $program @arguments 2>&1 | ForEach-Object { "$_"; Write-Host $_ }
    if ($LASTEXITCODE -ne 0) {
        throw "$program $arguments ended with $LASTEXITCODE.`n$(($output | Select-Object -Last 15) -join "`n")"
    }
}
function Get-Source([string]$repository, [string]$commit) {
    $folder = "$work\$(Split-Path $repository -Leaf)"
    Invoke-Checked git 'init', '-q', $folder
    Invoke-Checked git '-C', $folder, 'fetch', '-q', '--depth', '1', "https://github.com/$repository", $commit
    Invoke-Checked git '-C', $folder, 'checkout', '-q', 'FETCH_HEAD'
    $actual = git -C $folder rev-parse HEAD
    if ($actual -cne $commit) { throw "$repository is at $actual, not at $commit." }
    $folder
}
function Install-Source([string]$folder, [string[]]$options) {
    $common = '-A', 'x64', "-DCMAKE_INSTALL_PREFIX=$installed", "-DCMAKE_PREFIX_PATH=$installed",
        '-DBUILD_SHARED_LIBS=OFF', '-DSW_BUILD=OFF', '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded',
        # Without this, projects made for an old CMake ignore the runtime library above.
        '-DCMAKE_POLICY_DEFAULT_CMP0091=NEW'
    Invoke-Checked cmake (@('-S', $folder, '-B', "$folder\build") + $common + $options)
    Invoke-Checked cmake '--build', "$folder\build", '--config', 'Release', '--target', 'install', '--parallel'
}

Install-Source (Get-Source 'DanBloomberg/leptonica' $leptonica) @(
    'ZLIB', 'PNG', 'GIF', 'JPEG', 'TIFF', 'WEBP', 'OPENJPEG' | ForEach-Object { "-DENABLE_$_=OFF" })
Install-Source (Get-Source 'tesseract-ocr/tesseract' $tesseract) @(
    '-DBUILD_TRAINING_TOOLS=OFF', '-DDISABLED_LEGACY_ENGINE=ON', '-DGRAPHICS_DISABLED=ON', '-DDISABLE_TIFF=ON',
    '-DDISABLE_ARCHIVE=ON', '-DDISABLE_CURL=ON', '-DOPENMP_BUILD=OFF', '-DENABLE_CCACHE=OFF')

New-Item $Out -ItemType Directory -Force | Out-Null
Copy-Item "$installed\bin\tesseract.exe" $Out
# Tesseract fails in a folder whose path does not fit the code page of the system, such
# as one with a Vietnamese user name on an English Windows. UTF-8 fits every path.
$manifestTool = Get-Item "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\mt.exe" | Select-Object -Last 1
Invoke-Checked $manifestTool.FullName '-nologo', "-inputresource:$Out\tesseract.exe;#1", '-manifest',
    "$PSScriptRoot\utf8.manifest", "-outputresource:$Out\tesseract.exe;#1"
foreach ($language in 'eng', 'vie', 'jpn') {
    Invoke-WebRequest "https://github.com/tesseract-ocr/tessdata_fast/raw/$languageData/$language.traineddata" -OutFile "$Out\$language.traineddata"
}

# It loads the languages before it looks for the picture, so this tells whether it can.
Push-Location -LiteralPath $Out
$output = & .\tesseract.exe missing.bmp stdout --tessdata-dir . -l eng+vie+jpn 2>&1 | Out-String
Pop-Location
if ($output -notmatch 'cannot read input file') { throw "tesseract.exe cannot load the languages in ${Out}: $output" }

$visualStudio = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
$dumpbin = Get-Item "$visualStudio\VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe" | Select-Object -Last 1
$libraries = & $dumpbin.FullName /nologo /dependents "$Out\tesseract.exe" |
    ForEach-Object { if ($_ -match '^\s+(\S+\.dll)\s*$') { $Matches[1] } }
if (-not $libraries) { throw 'dumpbin listed no libraries.' }
"::notice title=libraries::$($libraries -join ', ')"
$others = $libraries | Where-Object { $_ -notin $allowedLibraries }
if ($others) { throw "tesseract.exe needs $($others -join ', ')." }
if ($libraries -contains 'WS2_32.dll') {
    # The design says that the engine has no network part.
    $functions = & $dumpbin.FullName /nologo /imports:WS2_32.dll "$Out\tesseract.exe" | Where-Object { $_ -match '^\s+(\S+\s+)?(Ordinal|\w+)' }
    "::warning title=network functions::$(($functions | ForEach-Object { $_.Trim() }) -join '%0A')"
}
