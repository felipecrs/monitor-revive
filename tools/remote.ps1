# The monitor's joystick on the keyboard: arrows and Enter drive the on-screen menu, Esc or q quits.
#   pwsh -File tools/remote.ps1
# Writes only the values in the device file, one press per key, and never reads that code (a read resets the menu).
# Reads brightness before each write, because a write to a hung monitor is reported as sent.
# shortcut: Windows only, like ddc-set.ps1; move both into the cross-platform tool once there is one.
param([string]$Device = "$PSScriptRoot\..\devices\samsung-lu28r550uql\remote.psd1")
. "$PSScriptRoot\ddc-monitor.ps1"
$remote = Import-PowerShellDataFile $Device

function Write-Vcp($h, [uint32]$value) { [DdcSet]::SetVCPFeature($h, $remote.Code, $value) }

# Some reads go unanswered on a working monitor, so keep asking for a few seconds before giving up.
function Wait-Answer($h) {
    foreach ($try in 1..4) {
        if ((Read-Vcp $h 0x10) -ne 'unreadable') { return $true }
        if ($try -eq 1) { Write-Host 'no answer yet, asking again for a few seconds...' }
        Start-Sleep -Seconds 1
    }
    $false
}

# Writes one value, only if the monitor answers. Returns what happened.
function Send-Remote($h, [uint32]$value) {
    if (-not (Wait-Answer $h)) { return 'no answer, so nothing was sent. Try again; if it keeps failing, replug the cable and start the remote again.' }
    Start-Sleep -Milliseconds 100
    if (Write-Vcp $h $value) { 'sent' } else { 'the write failed, try again' }
}

function Send-Key($h, [ConsoleKey]$key) {
    $value = $remote.Buttons["$key"]
    if ($value) { "${key}: $(Send-Remote $h $value)" }
}

if ($MyInvocation.InvocationName -eq '.') { return }   # remote.test.ps1 loads the functions only

$found = @(Get-DdcMonitor $remote.Model)
if ($found.Count -ne 1) { throw "expected one monitor matching '$($remote.Model)', found $($found.Count)" }
$h = $found[0][0].Handle
$unlock = Send-Remote $h $remote.Unlock
if ($unlock -ne 'sent') { "unlock: $unlock"; exit 1 }
'Arrows and Enter drive the menu. Esc or q quits.'
while (($key = [Console]::ReadKey($true).Key) -notin 'Escape', 'Q') {
    Send-Key $h $key
    while ([Console]::KeyAvailable) { $null = [Console]::ReadKey($true) }   # a held key must not queue presses
}
[void][DdcSet]::DestroyPhysicalMonitors($found[0].Count, $found[0])
