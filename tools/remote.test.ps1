# Checks remote.ps1 without a monitor: what each key writes, that a missed read is retried,
# and that a monitor that stays silent gets nothing.
#   pwsh -File tools/remote.test.ps1
. "$PSScriptRoot\remote.ps1"
$sent = [Collections.Generic.List[string]]::new()
$misses = 0   # reads that go unanswered before the monitor answers again
function Read-Vcp($h, $code) { if ($script:misses -gt 0) { $script:misses--; 'unreadable' } else { '50 of 100' } }
function Write-Vcp($h, $value) { $sent.Add('{0:X4}' -f $value); $true }
function Start-Sleep { }   # no waiting here

foreach ($key in 'UpArrow', 'DownArrow', 'LeftArrow', 'RightArrow', 'Enter', 'Spacebar', 'Backspace', 'A', 'NumPad5') { $null = Send-Key 0 $key }
if (($sent -join ' ') -ne '2B08 2B02 2B04 2B06 2B05') { throw "wrong writes: $sent" }
if ($remote.Code -ne 0xE7 -or $remote.Unlock -ne 0x0A01) { throw 'wrong code or unlock value' }

$sent.Clear(); $misses = 3
$said = Send-Key 0 'Enter'
if ($sent.Count -ne 1) { throw "gave up on a monitor that answered the 4th read: $said" }

$sent.Clear(); $misses = 100
$said = Send-Key 0 'Enter'
if ($sent.Count -or $said -notmatch 'nothing was sent') { throw "a silent monitor was written to: $sent $said" }
'ok'
