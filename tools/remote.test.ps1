# Checks remote.ps1 without a monitor: what each key writes, and that a hung monitor gets nothing.
#   pwsh -File tools/remote.test.ps1
. "$PSScriptRoot\remote.ps1"
$sent = [Collections.Generic.List[string]]::new()
$answer = '50 of 100'
function Read-Vcp($h, $code) { $answer }
function Write-Vcp($h, $value) { $sent.Add('{0:X4}' -f $value); $true }

foreach ($key in 'UpArrow', 'DownArrow', 'LeftArrow', 'RightArrow', 'Enter', 'Spacebar', 'Backspace', 'A', 'NumPad5') { $null = Send-Key 0 $key }
if (($sent -join ' ') -ne '2B08 2B02 2B04 2B06 2B05') { throw "wrong writes: $sent" }
if ($remote.Code -ne 0xE7 -or $remote.Unlock -ne 0x0A01) { throw 'wrong code or unlock value' }

$sent.Clear(); $answer = 'unreadable'
$said = Send-Key 0 'Enter'
if ($sent.Count -or $said -notmatch 'nothing sent') { throw "a hung monitor was written to: $sent $said" }
'ok'
