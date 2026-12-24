# Notes when a monitor stops answering DDC/CI and what the PC was doing. Never writes. Ends at the first hang.
# Nothing is read once the PC has been idle long enough for the screens to be off, so that case stays natural.
#   pwsh -File tools/ddc-watch.ps1
param([int]$Every = 60, [int]$ScreenOffAfter = 300, [byte]$Code = 0x10, [string]$Model = 'SAM101')
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Idle {
    [StructLayout(LayoutKind.Sequential)] struct Info { public uint size, time; }
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref Info i);
    [DllImport("kernel32.dll")] static extern uint GetTickCount();
    // not Environment.TickCount: since .NET 9 it skips sleep, and the input time does not
    public static uint Seconds() { var i = new Info { size = 8 }; GetLastInputInfo(ref i); return unchecked(GetTickCount() - i.time) / 1000; }
}
'@
# three in a row: two failed reads have been seen on a monitor that was not hung
$state = ''; $fails = 0; $last = Get-Date
while ($fails -lt 3) {
    $gap = (Get-Date) - $last; $last = Get-Date
    if ($gap.TotalSeconds -gt 3 * $Every) { '{0:dd HH:mm:ss} the PC slept or the watch stalled for {1:N0} min' -f $last, $gap.TotalMinutes }
    $idle = [Idle]::Seconds()
    if ($idle -ge $ScreenOffAfter) { $new = 'PC idle, not reading' }
    else {
        try { $out = & "$PSScriptRoot\ddc-set.ps1" $Code -Model $Model } catch { $out = $null }
        $new = if (-not $out) { 'monitor not there' } elseif ($out -match 'unreadable') { 'NOT answering' } else { 'answering' }
    }
    $fails = $new -eq 'NOT answering' ? $fails + 1 : 0
    if ($new -ne $state) { '{0:dd HH:mm:ss} {1} (idle {2} s)' -f $last, $new, $idle; $state = $new }
    if ($fails -lt 3) { Start-Sleep $Every }
}
'{0:dd HH:mm:ss} hung' -f (Get-Date)
