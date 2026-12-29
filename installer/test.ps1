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
$product = (Get-ItemProperty 'HKCU:\Software\Snipr Pro').ProductCode
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$product"
Assert (Test-Path $entry) 'Windows Settings lists the app'
$installed = (Get-ItemProperty $entry).DisplayVersion
Set-ItemProperty $entry DisplayVersion '0.0.1'
$app.Kill()
$app.WaitForExit()
$app = Start-Process $exe '--updated' -PassThru
Start-Sleep 3
Assert (-not $app.HasExited) 'the updated app runs'
Assert ((Get-ItemProperty $entry).DisplayVersion -ceq $installed) 'Windows Settings shows the version after an update'

& "$PSScriptRoot\build.ps1" -Version '99.0.0' | Out-Null
Invoke-Msi '/i', "`"$msi`""
Assert ($app.WaitForExit(1000)) 'an upgrade closes the running app'
Assert (Test-Path $exe) 'the exe is there after an upgrade'
Assert ((Get-Autostart) -ceq "`"$exe`"") 'an upgrade keeps starting with Windows'

Remove-ItemProperty "Registry::$runKey" 'Snipr Pro'
& "$PSScriptRoot\build.ps1" -Version '99.1.0' | Out-Null
Invoke-Msi '/i', "`"$msi`""
Assert ($null -eq (Get-Autostart)) 'an upgrade does not switch it on again'

# As if switched on from the tray menu, and updated from within the app.
[Microsoft.Win32.Registry]::SetValue($runKey, 'Snipr Pro', "`"$exe`"")
Copy-Item $exe "$exe.old"
Invoke-Msi '/x', "`"$msi`""
Assert (-not (Test-Path $folder)) 'removing it leaves no folder'
Assert (-not (Test-Path $shortcut)) 'removing it leaves no shortcut'
Assert ($null -eq (Get-Autostart)) 'removing it leaves no autostart entry'
Assert (-not (Test-Path 'HKCU:\Software\Snipr Pro')) 'removing it leaves no registry key'
