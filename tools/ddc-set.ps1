# Reads one VCP code from one monitor and, when a value is given, writes it. See AGENTS.md before writing anything
# but brightness (0x10) or contrast (0x12). The write is tried even when reads fail.
#   pwsh -File tools/ddc-set.ps1 0x10 40
#   pwsh -File tools/ddc-set.ps1 0x10
# shortcut: Windows only, like ddc-probe.ps1; move both into the cross-platform tool once there is one.
param([Parameter(Mandatory)][byte]$Code, [Nullable[uint32]]$Value, [string]$Model = 'SAM101')
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class DdcSet {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct PHYSICAL_MONITOR { public IntPtr Handle; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct MONITORINFOEX { public int cbSize; public int l,t,r,b,wl,wt,wr,wb; public uint flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct DISPLAY_DEVICE { public int cb; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Str; public int Flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Id; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key; }
    public delegate bool MonitorEnumProc(IntPtr hMon, IntPtr hdc, IntPtr rect, IntPtr data);
    [DllImport("user32.dll")] public static extern bool EnumDisplayMonitors(IntPtr hdc, IntPtr clip, MonitorEnumProc cb, IntPtr data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool GetMonitorInfo(IntPtr h, ref MONITORINFOEX mi);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool EnumDisplayDevices(string dev, uint i, ref DISPLAY_DEVICE dd, uint flags);
    [DllImport("dxva2.dll")] public static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(IntPtr h, out uint n);
    [DllImport("dxva2.dll", CharSet = CharSet.Unicode)] public static extern bool GetPhysicalMonitorsFromHMONITOR(IntPtr h, uint n, [Out] PHYSICAL_MONITOR[] a);
    [DllImport("dxva2.dll")] public static extern bool DestroyPhysicalMonitors(uint n, PHYSICAL_MONITOR[] a);
    [DllImport("dxva2.dll", SetLastError = true)] public static extern bool GetVCPFeatureAndVCPFeatureReply(IntPtr h, byte code, IntPtr type, out uint cur, out uint max);
    [DllImport("dxva2.dll", SetLastError = true)] public static extern bool SetVCPFeature(IntPtr h, byte code, uint value);

    public static List<IntPtr> Monitors(string model) {
        var l = new List<IntPtr>();
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (m, d, r, x) => {
            var mi = new MONITORINFOEX(); mi.cbSize = Marshal.SizeOf(mi); GetMonitorInfo(m, ref mi);
            var dd = new DISPLAY_DEVICE(); dd.cb = Marshal.SizeOf(dd); EnumDisplayDevices(mi.Device, 0, ref dd, 0);
            if ((dd.Id ?? "").Contains(model)) l.Add(m);
            return true;
        }, IntPtr.Zero);
        return l;
    }
}
'@
function Read-Vcp($h) {
    foreach ($try in 1..5) {
        $cur = 0u; $max = 0u
        if ([DdcSet]::GetVCPFeatureAndVCPFeatureReply($h, $Code, [IntPtr]::Zero, [ref]$cur, [ref]$max)) { return "$cur of $max" }
        Start-Sleep -Milliseconds 150
    }
    'unreadable'
}
$found = [DdcSet]::Monitors($Model)
if (-not $found.Count) { throw "no monitor matching '$Model'" }
foreach ($hm in $found) {
    $n = 0u; [void][DdcSet]::GetNumberOfPhysicalMonitorsFromHMONITOR($hm, [ref]$n)
    $pm = [DdcSet+PHYSICAL_MONITOR[]]::new($n); [void][DdcSet]::GetPhysicalMonitorsFromHMONITOR($hm, $n, $pm)
    $h = $pm[0].Handle
    'before: ' + (Read-Vcp $h)
    if ($null -ne $Value) {
        Start-Sleep -Milliseconds 150
        foreach ($try in 1..5) {
            $ok = [DdcSet]::SetVCPFeature($h, $Code, $Value)
            if ($ok) { break }
            Start-Sleep -Milliseconds 150
        }
        'write 0x{0:X2} = {1}: {2}' -f $Code, $Value, ($ok ? 'sent' : ('failed 0x{0:X8}' -f [Runtime.InteropServices.Marshal]::GetLastWin32Error()))
        Start-Sleep -Milliseconds 300
        'after:  ' + (Read-Vcp $h)
    }
    [void][DdcSet]::DestroyPhysicalMonitors($n, $pm)
}
