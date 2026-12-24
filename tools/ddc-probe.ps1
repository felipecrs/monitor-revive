# Read-only DDC/CI probe: VCP Get requests only, never a Set.
# -DelayMs: pause between requests. Some firmware refuses a request that follows a reply too closely.
param([int]$DelayMs = 50)
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Ddc {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct PHYSICAL_MONITOR { public IntPtr Handle; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description; }

    public delegate bool MonitorEnumProc(IntPtr hMon, IntPtr hdc, IntPtr rect, IntPtr data);
    [DllImport("user32.dll")] public static extern bool EnumDisplayMonitors(IntPtr hdc, IntPtr clip, MonitorEnumProc cb, IntPtr data);
    [DllImport("dxva2.dll", SetLastError = true)] public static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(IntPtr h, out uint n);
    [DllImport("dxva2.dll", SetLastError = true, CharSet = CharSet.Unicode)] public static extern bool GetPhysicalMonitorsFromHMONITOR(IntPtr h, uint n, [Out] PHYSICAL_MONITOR[] a);
    [DllImport("dxva2.dll", SetLastError = true)] public static extern bool DestroyPhysicalMonitors(uint n, PHYSICAL_MONITOR[] a);
    [DllImport("dxva2.dll", SetLastError = true)] public static extern bool GetVCPFeatureAndVCPFeatureReply(IntPtr h, byte code, IntPtr type, out uint cur, out uint max);
    [DllImport("dxva2.dll", SetLastError = true)] public static extern bool GetCapabilitiesStringLength(IntPtr h, out uint len);
    [DllImport("dxva2.dll", SetLastError = true)] public static extern bool CapabilitiesRequestAndCapabilitiesReply(IntPtr h, StringBuilder s, uint len);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct MONITORINFOEX { public int cbSize; public int l,t,r,b,wl,wt,wr,wb; public uint flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct DISPLAY_DEVICE { public int cb; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Str; public int Flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Id; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool GetMonitorInfo(IntPtr h, ref MONITORINFOEX mi);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool EnumDisplayDevices(string dev, uint i, ref DISPLAY_DEVICE dd, uint flags);
    public static string Model(IntPtr h) {
        var mi = new MONITORINFOEX(); mi.cbSize = Marshal.SizeOf(mi); GetMonitorInfo(h, ref mi);
        var dd = new DISPLAY_DEVICE(); dd.cb = Marshal.SizeOf(dd); EnumDisplayDevices(mi.Device, 0, ref dd, 0);
        var parts = (dd.Id ?? "").Split('\\'); return mi.Device + " " + (parts.Length > 1 ? parts[1] : "?");
    }
    public static List<IntPtr> Monitors() {
        var l = new List<IntPtr>();
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (m, d, r, x) => { l.Add(m); return true; }, IntPtr.Zero);
        return l;
    }
}
'@

Get-CimInstance -Namespace root\wmi -ClassName WmiMonitorID | ForEach-Object {
    'EDID: {0} {1} (name "{2}", made week {3}/{4})' -f `
        (-join [char[]]($_.ManufacturerName -ne 0)), (-join [char[]]($_.ProductCodeID -ne 0)),
        (-join [char[]]($_.UserFriendlyName -ne 0)), $_.WeekOfManufacture, $_.YearOfManufacture
}
Get-CimInstance Win32_VideoController | ForEach-Object { 'GPU: {0}, driver {1}' -f $_.Name, $_.DriverVersion }
'DDC apps running: ' + ((Get-Process | Where-Object Name -Match 'PowerDisplay|TwinkleTray|Twinkle Tray|Monitorian|ClickMonitor|EasySetting|MagicTune' | ForEach-Object Name | Sort-Object -Unique) -join ', ')

foreach ($hm in [Ddc]::Monitors()) {
    $n = 0u
    if (-not [Ddc]::GetNumberOfPhysicalMonitorsFromHMONITOR($hm, [ref]$n)) { "monitor ${hm}: no physical monitor"; continue }
    $pm = [Ddc+PHYSICAL_MONITOR[]]::new($n)
    [void][Ddc]::GetPhysicalMonitorsFromHMONITOR($hm, $n, $pm)
    foreach ($p in $pm) {
        "--- physical monitor: $([Ddc]::Model($hm))"
        $answered = $false
        foreach ($code in 0x10, 0x12, 0x60, 0x62, 0xC9, 0xD6) {
            $cur = 0u; $max = 0u
            $sw = [Diagnostics.Stopwatch]::StartNew()
            $ok = [Ddc]::GetVCPFeatureAndVCPFeatureReply($p.Handle, $code, [IntPtr]::Zero, [ref]$cur, [ref]$max)
            $err = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
            if ($ok) { $answered = $true; 'VCP 0x{0:X2}: current=0x{1:X} max=0x{2:X} ({3} ms)' -f $code, $cur, $max, $sw.ElapsedMilliseconds }
            else { 'VCP 0x{0:X2}: FAILED error=0x{1:X8} ({2} ms)' -f $code, $err, $sw.ElapsedMilliseconds }
            Start-Sleep -Milliseconds $DelayMs
        }
        if ($answered) {
            $len = 0u
            if ([Ddc]::GetCapabilitiesStringLength($p.Handle, [ref]$len)) {
                $s = [Text.StringBuilder]::new([int]$len)
                if ([Ddc]::CapabilitiesRequestAndCapabilitiesReply($p.Handle, $s, $len)) { "caps: $s" }
            } else { 'caps: FAILED error=0x{0:X8}' -f [Runtime.InteropServices.Marshal]::GetLastWin32Error() }
        }
    }
    [void][Ddc]::DestroyPhysicalMonitors($n, $pm)
}

