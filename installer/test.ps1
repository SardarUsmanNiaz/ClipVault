# Installs, updates and removes a copy named "Pastejay Test", and checks each step.
# It has its own name, folder and history, so the real Pastejay is left alone.
# Run build.ps1 first: this uses the program it built.
$ErrorActionPreference = 'Stop'
$name = 'Pastejay Test'
$id = '{AF0CAF39-B17D-4AAC-A01B-33C2027BA69D}'
$oldName = 'ClipVault Test'
$oldApp = "$env:LOCALAPPDATA\Programs\$oldName"
$oldShortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\$oldName.lnk"
$app = "$env:LOCALAPPDATA\Programs\$name"
$program = "$app\pastejay.exe"
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\$name.lnk"
$apps = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\${id}_is1"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$history = "$env:LOCALAPPDATA\$name"
# Which shortcuts Windows leaves alone. Put back at the end of the test.
$explorer = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$windowsList = (Get-ItemProperty $explorer).DisabledHotkeys
$ours = 'HKCU:\Software\Pastejay'
$copy = "Pastejay clipboard $history"
$setup = "$(Split-Path $PSScriptRoot)\target\installer\Pastejay-Test-Setup.exe"
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
$script:failed = 0

function Test-That($what, $result) {
    if ($result) { "ok      $what" } else { "FAILED  $what"; $script:failed++ }
}
# Not "Start-Process -Wait": that also waits for the Pastejay an update reopens.
function Invoke-Setup {
    $process = Start-Process $setup $quiet -PassThru
    $null = $process.Handle
    if (-not $process.WaitForExit(60000)) { throw 'The installer took longer than a minute.' }
    $process.ExitCode
}
function Get-Copy { Get-Process pastejay -ErrorAction SilentlyContinue | Where-Object Path -eq $program }
function Get-Startup { (Get-ItemProperty $run).$name }
function Wait-For([scriptblock]$condition) {
    for ($i = 0; $i -lt 50; $i++) { if (& $condition) { return $true }; Start-Sleep -Milliseconds 100 }
    $false
}

foreach ($place in $app, $history, $oldApp) { if (Test-Path $place) { throw "Left over from an earlier test: $place" } }
& "$PSScriptRoot\build.ps1" -SkipProgram -Define "Name=$name", "Id=$id", "HistoryFolder={localappdata}\$name", "OldName=$oldName", 'Output=Pastejay-Test-Setup'

# Everything started from here uses this history, including the installer's --quit.
$before = $env:PASTEJAY_DATA
$env:PASTEJAY_DATA = $history
try {
    '-- install'
    Test-That 'the installer finishes' ((Invoke-Setup) -eq 0)
    Test-That 'the program is there' (Test-Path $program)
    Test-That 'it is in the Start menu' (Test-Path $shortcut)
    Test-That 'it is in the list of installed apps' ((Get-ItemProperty $apps).DisplayName -eq $name)
    Test-That 'it does not start with Windows unasked' (-not (Get-Startup))
    Test-That 'a silent install does not open it' (-not (Get-Copy))

    '-- update while it is running'
    $old = Start-Process $program '--hidden' -PassThru
    $null = $old.Handle
    Test-That 'it starts and makes a history' (Wait-For { Test-Path "$history\history.db" })
    Set-ItemProperty $run $name '"C:\old folder\pastejay.exe" --hidden'
    Test-That 'the update finishes' ((Invoke-Setup) -eq 0)
    Test-That 'the old copy was closed' $old.HasExited
    Test-That 'it stopped by itself, without an error' ($old.ExitCode -eq 0)
    Test-That 'it is running again' (Wait-For { Get-Copy })
    Test-That 'starting with Windows uses the new place' ((Get-Startup) -eq "`"$program`" --hidden")

    '-- replace a version that was still called ClipVault'
    New-Item -ItemType Directory $oldApp | Out-Null
    'clipvault.exe', 'unins000.exe', 'unins000.dat' | ForEach-Object { Set-Content "$oldApp\$_" 'old' }
    Set-Content $oldShortcut 'old'
    Remove-ItemProperty $run $name
    Set-ItemProperty $run $oldName "`"$oldApp\clipvault.exe`" --hidden"
    Test-That 'the update finishes' ((Invoke-Setup) -eq 0)
    Test-That 'the old program is gone' (-not (Test-Path $oldApp))
    Test-That 'the old name is gone from the Start menu' (-not (Test-Path $oldShortcut))
    Test-That 'the old name no longer starts with Windows' (-not (Get-ItemProperty $run).$oldName)
    Test-That 'the new name starts with Windows instead' ((Get-Startup) -eq "`"$program`" --hidden")

    '-- remove while it is running'
    # As if Win+V had been chosen in Pastejay.
    New-Item $ours -Force | Out-Null
    Set-ItemProperty $ours $copy 'test'
    Set-ItemProperty $explorer DisabledHotkeys "$($windowsList -replace 'V')QV"
    Start-Process "$app\unins000.exe" $quiet -Wait
    Test-That 'it was closed' (Wait-For { -not (Get-Copy) })
    Test-That 'the program is gone' (Wait-For { -not (Test-Path $app) })
    Test-That 'it is gone from the Start menu' (-not (Test-Path $shortcut))
    Test-That 'it is gone from the list of installed apps' (-not (Test-Path $apps))
    Test-That 'it no longer starts with Windows' (-not (Get-Startup))
    Test-That 'Win+V was given back to Windows' ((Get-ItemProperty $explorer).DisabledHotkeys -eq "$($windowsList -replace 'V')Q")
    Test-That 'nothing is remembered about it' (-not (Get-ItemProperty $ours -ErrorAction SilentlyContinue).$copy)
    Test-That 'the history was kept' (Test-Path "$history\history.db")
} finally {
    $env:PASTEJAY_DATA = $before
    Get-Copy | Stop-Process
    Remove-ItemProperty $run $name, $oldName -ErrorAction SilentlyContinue
    Remove-ItemProperty $ours $copy -ErrorAction SilentlyContinue
    if ($null -eq $windowsList) { Remove-ItemProperty $explorer DisabledHotkeys -ErrorAction SilentlyContinue }
    else { Set-ItemProperty $explorer DisabledHotkeys $windowsList }
    foreach ($place in $oldApp, $oldShortcut) { if (Test-Path $place) { Remove-Item $place -Recurse -Force } }
    if (Test-Path $history) { Remove-Item $history -Recurse -Force }
    Remove-Item $setup -ErrorAction SilentlyContinue
}
if ($script:failed) { throw "$($script:failed) checks failed" }
'Everything works.'
