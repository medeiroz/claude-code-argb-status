<#
  Installs, upgrades and uninstalls silently, failing on any broken expectation.
  Made for the release runner. On a real machine pass -Local: it refuses to run
  over an existing installation and puts "start with Windows", with its Task
  Manager switch, back afterwards, but it does stop a running copy of the app.

  The program's own data folder and the plugin registrations are kept apart from
  the real ones (ARGB_STATUS_HOME, ARGB_STATUS_SETUP_DRY), so a test never touches
  the Claude Code or SignalRGB of the machine it runs on.

  Usage:  ./installer/test.ps1 -Setup target/installer/ClaudeCodeArgbStatus-Setup-0.4.0.exe
#>
param([Parameter(Mandatory)][string]$Setup, [switch]$Local)

$ErrorActionPreference = 'Stop'
if (-not $env:CI -and -not $Local) { throw 'this installs and uninstalls the app here; pass -Local' }

$Setup = (Resolve-Path $Setup).Path
$name = 'argb-status'
$dir = "$env:LOCALAPPDATA\Programs\Claude Code ARGB Status"
$exe = "$dir\$name.exe"
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Claude Code ARGB Status.lnk"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
# Where Task Manager marks an entry as switched off.
$approved = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
$value = 'ClaudeCodeArgbStatus'
$command = "`"$exe`" --tray"
$data = Join-Path ([IO.Path]::GetTempPath()) "argb-installer-test-$PID"
$marker = "$data\installer-test.tmp"
[byte[]]$off = @(3) + @(0) * 11

function Get-Autostart { (Get-ItemProperty $run -Name $value -ErrorAction SilentlyContinue).$value }
function Set-Autostart($text) { Set-ItemProperty $run -Name $value -Value $text }
function Remove-Autostart { Remove-ItemProperty $run -Name $value -ErrorAction SilentlyContinue }
function Get-Mark { (Get-ItemProperty $approved -Name $value -ErrorAction SilentlyContinue).$value }
function Set-Mark([byte[]]$bytes) {
    if (-not (Test-Path $approved)) { New-Item $approved -Force | Out-Null }
    New-ItemProperty $approved -Name $value -Value $bytes -PropertyType Binary -Force | Out-Null
}
function Remove-Mark { Remove-ItemProperty $approved -Name $value -ErrorAction SilentlyContinue }
function Get-Installed { Get-Process $name -ErrorAction SilentlyContinue | Where-Object Path -eq $exe }
function Assert-That($condition, $what) {
    if (-not $condition) { throw "FAILED: $what" }
    Write-Host "ok: $what"
}
function Install-App([string[]]$Extra = @()) {
    $p = Start-Process $Setup -ArgumentList (@('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') + $Extra) -PassThru
    if (-not $p.WaitForExit(120000)) { throw 'the installer did not finish' }
    Assert-That ($p.ExitCode -eq 0) "installer exit code $($p.ExitCode)"
}
# Starts the installed app. A runner without a desktop may not keep it alive.
function Start-App {
    Start-Process $exe -ArgumentList '--tray'
    Start-Sleep -Seconds 3
    if (Get-Installed) { return $true }
    Write-Warning 'the app does not stay running here; the running-app checks prove less'
    return $false
}

if (Test-Path $exe) { throw "already installed in $dir; uninstall it first" }
$before = Get-Autostart
$markBefore = Get-Mark
New-Item -ItemType Directory -Force $data | Out-Null
$env:ARGB_STATUS_HOME = $data
$env:ARGB_STATUS_SETUP_DRY = '1'
# Other ports, so a running copy of the real app is left alone.
$env:ARGB_STATUS_HTTP_PORT = '18917'
$env:ARGB_STATUS_UDP_PORT = '18916'
try {
    Remove-Autostart
    # Left behind by an earlier installation that Task Manager had switched off.
    Set-Mark $off
    Write-Host '--- fresh install'
    Install-App
    Assert-That (Test-Path $exe) 'the program is installed'
    Assert-That (Test-Path $shortcut) 'the Start menu shortcut exists'
    Assert-That ((Get-Autostart) -eq $command) 'start with Windows is on and points to it'
    Assert-That ($null -eq (Get-Mark)) 'an old switch-off is cleared'
    $hooks = "$data\claude\plugin\hooks\hooks.json"
    Assert-That (Test-Path $hooks) 'the Claude Code plugin was written'
    Assert-That ((Get-Content $hooks -Raw).Replace('\\', '\').Contains($exe)) 'its hooks call the installed program'

    Write-Host '--- upgrade with start with Windows switched off in Task Manager'
    Set-Mark $off
    Install-App
    Assert-That ((Get-Mark)[0] -eq 3) 'it stays switched off'

    Write-Host '--- upgrade with start with Windows switched off'
    Remove-Autostart
    Install-App
    Assert-That ($null -eq (Get-Autostart)) 'it stays off'

    Write-Host '--- upgrade with start with Windows pointing elsewhere'
    Set-Autostart '"C:\old\place.exe" --tray'
    Install-App
    Assert-That ((Get-Autostart) -eq $command) 'it now points to the installed program'

    Write-Host '--- upgrade while the app runs'
    $canRun = Start-App
    Install-App
    Assert-That (-not (Get-Installed)) 'the running app was closed'
    Assert-That (Test-Path $exe) 'the program is in place'

    Write-Host '--- silent upgrade with /RELAUNCH=1'
    if ($canRun) {
        # Running first, so the install has to close it before opening it again.
        [void](Start-App)
        $old = @(Get-Installed | ForEach-Object Id)
        Install-App -Extra '/RELAUNCH=1'
        $clock = [Diagnostics.Stopwatch]::StartNew()
        do {
            $new = @(Get-Installed | Where-Object { $_.Id -notin $old })
            if ($new) { break }
            Start-Sleep -Milliseconds 500
        } while ($clock.Elapsed.TotalSeconds -lt 15)
        Assert-That (-not (Get-Installed | Where-Object { $_.Id -in $old })) 'the running app was closed'
        Assert-That ($new.Count -gt 0) 'the app was opened again'
    } else {
        Install-App -Extra '/RELAUNCH=1'
        Write-Warning 'the app does not stay running here; the reopen check is skipped'
    }
    # The later scenarios start from a closed app.
    Get-Installed | Stop-Process -Force -Confirm:$false
    Start-Sleep -Milliseconds 500

    Write-Host '--- uninstall while the app runs'
    Set-Content $marker 'user data'
    [void](Start-App)
    Start-Process "$dir\unins000.exe" -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ((Test-Path $exe) -and $clock.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 500 }
    Assert-That (-not (Test-Path $exe)) 'the program is gone'
    Assert-That (-not (Get-Installed)) 'no process is left'
    Assert-That ($null -eq (Get-Autostart)) 'start with Windows is removed'
    Assert-That ($null -eq (Get-Mark)) 'the Task Manager switch-off is removed'
    Assert-That (-not (Test-Path $shortcut)) 'the shortcut is gone'
    Assert-That (-not (Test-Path "$data\claude")) 'the Claude Code plugin folder is gone'
    Assert-That (Test-Path $marker) 'user data is kept'
    Write-Host 'installer: all checks passed'
} finally {
    # Leave nothing installed behind, even after a failure.
    if (Test-Path "$dir\unins000.exe") {
        Get-Installed | Stop-Process -Force -Confirm:$false
        Start-Process "$dir\unins000.exe" -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait
    }
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
    if ($before) { Set-Autostart $before } else { Remove-Autostart }
    if ($markBefore) { Set-Mark $markBefore } else { Remove-Mark }
}
