# Reads one VCP code from one monitor and, when a value is given, writes it. See AGENTS.md before writing anything
# but brightness (0x10) or contrast (0x12). The write is tried even when reads fail.
#   pwsh -File tools/ddc-set.ps1 0x10 40
#   pwsh -File tools/ddc-set.ps1 0x10
# shortcut: Windows only, like ddc-probe.ps1; move both into the cross-platform tool once there is one.
param([Parameter(Mandatory)][byte]$Code, [Nullable[uint32]]$Value, [string]$Model = 'SAM101')
. "$PSScriptRoot\ddc-monitor.ps1"
$found = @(Get-DdcMonitor $Model)
if (-not $found.Count) { throw "no monitor matching '$Model'" }
foreach ($pm in $found) {
    $h = $pm[0].Handle
    'before: ' + (Read-Vcp $h $Code)
    if ($null -ne $Value) {
        Start-Sleep -Milliseconds 150
        foreach ($try in 1..5) {
            $ok = [DdcSet]::SetVCPFeature($h, $Code, $Value)
            if ($ok) { break }
            Start-Sleep -Milliseconds 150
        }
        'write 0x{0:X2} = {1}: {2}' -f $Code, $Value, ($ok ? 'sent' : ('failed 0x{0:X8}' -f [Runtime.InteropServices.Marshal]::GetLastWin32Error()))
        Start-Sleep -Milliseconds 300
        'after:  ' + (Read-Vcp $h $Code)
    }
    [void][DdcSet]::DestroyPhysicalMonitors($pm.Count, $pm)
}
