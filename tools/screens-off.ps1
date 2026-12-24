# Turns every screen off from Windows, waits, wakes them, then probes DDC/CI. For reproducing hangs.
#   pwsh -File tools/screens-off.ps1 -Seconds 30
param([int]$Seconds = 30, [int]$SettleSeconds = 20)
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Screens {
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
}
'@
'off at {0:HH:mm:ss}' -f (Get-Date)
# WM_SYSCOMMAND, SC_MONITORPOWER, 2 = off; broadcast to every top-level window
[void][Screens]::PostMessage([IntPtr]0xFFFF, 0x112, [IntPtr]0xF170, [IntPtr]2)
Start-Sleep $Seconds
foreach ($d in 1, -1, 1, -1) { [Screens]::mouse_event(1, $d, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 200 }
'woken at {0:HH:mm:ss}' -f (Get-Date)
Start-Sleep $SettleSeconds
pwsh -NoProfile -File (Join-Path $PSScriptRoot ddc-probe.ps1)
