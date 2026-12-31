# Installs, upgrades and removes the MSI for real, so it only runs on GitHub.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This changes the installed copy of Snipr Pro. Run it on GitHub.' }
# Shows the reason on the page of the run, which needs no login, unlike the log.
trap {
    "::error::$("$_ (line $($_.InvocationInfo.ScriptLineNumber))" -replace "`r?`n", '%0A')"
    exit 1
}
$out = "$(Split-Path $PSScriptRoot)\target\release"
$msi = "$out\snipr-pro.msi"
$folder = "$env:LOCALAPPDATA\Programs\Snipr Pro"
$exe = "$folder\snipr-pro.exe"
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Snipr Pro.lnk"
# May not exist on a new machine, which the registry provider treats as an error.
$runKey = 'HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run'

function Invoke-Msi([string[]]$arguments) {
    $log = "$out\msi.log"
    $process = Start-Process msiexec -ArgumentList ($arguments + '/qn', '/norestart', '/l*v', "`"$log`"") -PassThru -Wait
    if ($process.ExitCode -ne 0) {
        $reason = Select-String $log -Pattern 'return value 3|error \d{4}' -Context 6, 0 | Select-Object -First 2
        throw "msiexec $arguments ended with $($process.ExitCode).`n$($reason | Out-String)"
    }
}
function Get-Autostart { [Microsoft.Win32.Registry]::GetValue($runKey, 'Snipr Pro', $null) }
# What Windows Settings shows.
function Get-Listed {
    foreach ($hive in 'HKCU:\Software', 'HKLM:\Software', 'HKLM:\Software\WOW6432Node') {
        $key = "$hive\Microsoft\Windows\CurrentVersion\Uninstall"
        if (Test-Path $key) {
            Get-ChildItem $key | Get-ItemProperty | Where-Object { $_.DisplayName -eq 'Snipr Pro' -and $_.SystemComponent -ne 1 }
        }
    }
}
function Assert([bool]$ok, [string]$what) {
    if (-not $ok) { throw "FAILED: $what" }
    "ok: $what"
}

Invoke-Msi '/i', "`"$msi`""
Assert (Test-Path $exe) 'the exe is installed'
Assert (Test-Path $shortcut) 'the Start menu has a shortcut'
Assert ($null -eq (Get-Autostart)) 'a silent install does not start with Windows unasked'
Invoke-Msi '/x', "`"$msi`""

Invoke-Msi '/i', "`"$msi`"", 'AUTOSTART=1'
# The app compares this text exactly to show the check mark in its menu.
Assert ((Get-Autostart) -ceq "`"$exe`"") 'it starts with Windows when asked to'

$app = Start-Process $exe -PassThru
Start-Sleep 3
Assert (-not $app.HasExited) 'the installed app runs'

# As if an older version had been installed and then updated from within the app.
$listed = @(Get-Listed)
Assert ($listed.Count -eq 1) "Windows Settings lists the app once, not $($listed.Count) times"
$installed = $listed[0].DisplayVersion
Set-ItemProperty $listed[0].PSPath DisplayVersion '0.0.1'
$app.Kill()
$app.WaitForExit()
$app = Start-Process $exe '--updated' -PassThru
Start-Sleep 3
Assert (-not $app.HasExited) 'the updated app runs'
Assert (@(Get-Listed)[0].DisplayVersion -ceq $installed) 'Windows Settings shows the version after an update'

$ocr = "$env:LOCALAPPDATA\snipr-pro\ocr"
New-Item -ItemType Directory -Force $ocr | Out-Null
Set-Content "$ocr\tesseract.exe" "test engine"
& "$PSScriptRoot\build.ps1" -Version '99.0.0' | Out-Null
Invoke-Msi '/i', "`"$msi`""
Assert ((Get-Content "$ocr\tesseract.exe") -ceq "test engine") 'an upgrade preserves OCR data'
Assert ($app.WaitForExit(1000)) 'an upgrade closes the running app'
Assert (Test-Path $exe) 'the exe is there after an upgrade'
$listed = @(Get-Listed)
Assert ($listed.Count -eq 1 -and $listed[0].DisplayVersion -ceq '99.0.0') 'an upgrade replaces the entry in Windows Settings'
Assert ((Get-Autostart) -ceq "`"$exe`"") 'an upgrade keeps starting with Windows'

Remove-ItemProperty "Registry::$runKey" 'Snipr Pro'
& "$PSScriptRoot\build.ps1" -Version '99.1.0' | Out-Null
Invoke-Msi '/i', "`"$msi`""
Assert ($null -eq (Get-Autostart)) 'an upgrade does not switch it on again'

# As if switched on from the tray menu, and updated from within the app.
[Microsoft.Win32.Registry]::SetValue($runKey, 'Snipr Pro', "`"$exe`"")
Copy-Item $exe "$exe.old"
# The way Windows Settings removes it, but without its questions.
$file, $arguments = @(Get-Listed)[0].QuietUninstallString -split ' ', 2
$removal = Start-Process $file $arguments -PassThru -Wait
Assert (-not (Test-Path $ocr)) 'uninstall removes OCR data'
Assert ($removal.ExitCode -eq 0) 'Windows Settings can remove it'
Assert (@(Get-Listed).Count -eq 0) 'removing it leaves nothing in Windows Settings'
Assert (-not (Test-Path $folder)) 'removing it leaves no folder'
Assert (-not (Test-Path $shortcut)) 'removing it leaves no shortcut'
Assert ($null -eq (Get-Autostart)) 'removing it leaves no autostart entry'
Assert (-not (Test-Path 'HKCU:\Software\Snipr Pro')) 'removing it leaves no registry key'
