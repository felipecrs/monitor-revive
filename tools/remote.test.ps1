# Checks remote.ps1 without a monitor: what each key writes, that missed reads are retried,
# that a monitor that stays silent gets nothing, and that only one waiting press is kept.
#   pwsh -File tools/remote.test.ps1
. "$PSScriptRoot\remote.ps1"
$sent = [Collections.Generic.List[string]]::new()
$misses = 0   # reads that go unanswered before the monitor answers again
function Read-Vcp($h, $code, $tries) {
    if ($tries -ne 1) { throw 'the remote must ask once per read' }
    if ($script:misses -gt 0) { $script:misses--; 'unreadable' } else { '50 of 100' }
}
function Write-Vcp($h, $value) { $sent.Add('{0:X4}' -f $value); foreach ($k in $during) { $presses.Enqueue($k) }; $during.Clear(); $true }
$presses = [Collections.Generic.Queue[ConsoleKey]]::new()
$during = [Collections.Generic.List[ConsoleKey]]::new()   # pressed while the next write goes out
function Test-Press { $presses.Count -gt 0 }
function Read-Press { if ($presses.Count) { $presses.Dequeue() } else { [ConsoleKey]'Escape' } }

foreach ($key in 'UpArrow', 'DownArrow', 'LeftArrow', 'RightArrow', 'Enter', 'Spacebar', 'Backspace', 'A', 'NumPad5') { $null = Send-Key 0 $key }
if (($sent -join ' ') -ne '2B08 2B02 2B04 2B06 2B05') { throw "wrong writes: $sent" }
if ($remote.Code -ne 0xE7 -or $remote.Unlock -ne 0x0A01) { throw 'wrong code or unlock value' }

$sent.Clear(); $misses = 10
$said = Send-Key 0 'Enter'
if ($sent.Count -ne 1) { throw "gave up on a monitor that answered the 11th read: $said" }

$sent.Clear(); $misses = 1000
$clock = [Diagnostics.Stopwatch]::StartNew()
$said = Send-Key 0 'Enter'
if ($sent.Count -or $said -notmatch 'nothing was sent') { throw "a silent monitor was written to: $sent $said" }
if ($clock.Elapsed.TotalSeconds -lt 4.9 -or $clock.Elapsed.TotalSeconds -gt 7) { throw "gave up after $($clock.Elapsed.TotalSeconds) s, not 5" }

$sent.Clear(); $misses = 0
$presses.Enqueue('Enter')
$during.AddRange([ConsoleKey[]]('DownArrow', 'DownArrow', 'UpArrow'))
$null = Invoke-Remote 0
if (($sent -join ' ') -ne '2B05 2B08') { throw "kept the wrong presses: $sent" }
'ok'
