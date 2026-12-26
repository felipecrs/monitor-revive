//! DDC/CI through the Windows monitor configuration API, the calls `tools/ddc-monitor.ps1` makes.

use crate::remote::{Fault, Monitor};
use std::{mem, ptr};
use windows_sys::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR,
    SetVCPFeature,
};
use windows_sys::Win32::Foundation::{self as error, GetLastError, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR,
    MONITORINFOEXW,
};
use windows_sys::core::BOOL;

unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the vector `matching` passed in, alive for the whole enumeration.
    unsafe { &mut *(list as *mut Vec<HMONITOR>) }.push(monitor);
    1
}

/// The displays whose device ID contains `model`. Asks Windows only, nothing goes to a monitor.
fn matching(model: &str) -> Vec<HMONITOR> {
    let mut all: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback gets the pointer to `all` and runs before the call returns.
    unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(collect),
            &raw mut all as LPARAM,
        );
    }
    all.retain(|&monitor| {
        // SAFETY: both structures are plain data, sized before Windows fills them.
        unsafe {
            let mut info: MONITORINFOEXW = mem::zeroed();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let mut device: DISPLAY_DEVICEW = mem::zeroed();
            device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            GetMonitorInfoW(monitor, &raw mut info.monitorInfo) != 0
                && EnumDisplayDevicesW(info.szDevice.as_ptr(), 0, &mut device, 0) != 0
                && String::from_utf16_lossy(&device.DeviceID).contains(model)
        }
    });
    all
}

struct Physical(Vec<PHYSICAL_MONITOR>);

impl Drop for Physical {
    fn drop(&mut self) {
        // SAFETY: the handles Windows gave us, destroyed once.
        unsafe { DestroyPhysicalMonitors(self.0.len() as u32, self.0.as_ptr()) };
    }
}

pub fn open(model: &str) -> Result<Box<dyn Monitor>, String> {
    let found = matching(model);
    let [display] = found[..] else {
        return Err(format!(
            "expected one monitor matching '{model}', found {}",
            found.len()
        ));
    };
    let mut count = 0;
    // SAFETY: `display` was just enumerated; the array has the size Windows asked for.
    unsafe {
        if GetNumberOfPhysicalMonitorsFromHMONITOR(display, &mut count) == 0 || count == 0 {
            return Err(format!("no physical monitor: {}", fault().what));
        }
        let mut monitors = vec![mem::zeroed::<PHYSICAL_MONITOR>(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(display, count, monitors.as_mut_ptr()) == 0 {
            return Err(format!("cannot open the monitor: {}", fault().what));
        }
        Ok(Box::new(Physical(monitors)))
    }
}

/// The error of the call that just failed, with its code.
fn fault() -> Fault {
    // SAFETY: no preconditions.
    let code = unsafe { GetLastError() };
    let is = |known: i32| code == known as u32;
    let names = [
        (
            error::ERROR_GRAPHICS_I2C_DEVICE_DOES_NOT_EXIST,
            "no I2C device",
        ),
        (
            error::ERROR_GRAPHICS_I2C_ERROR_TRANSMITTING_DATA,
            "I2C error sending",
        ),
        (
            error::ERROR_GRAPHICS_I2C_ERROR_RECEIVING_DATA,
            "I2C error receiving",
        ),
        (
            error::ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_COMMAND,
            "invalid reply command",
        ),
        (
            error::ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_LENGTH,
            "invalid reply length",
        ),
        (
            error::ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_CHECKSUM,
            "bad reply checksum",
        ),
        (
            error::ERROR_GRAPHICS_INVALID_PHYSICAL_MONITOR_HANDLE,
            "monitor handle no longer valid",
        ),
        (
            error::ERROR_GRAPHICS_MONITOR_NO_LONGER_EXISTS,
            "monitor gone",
        ),
    ];
    let name = names.iter().find(|(known, _)| is(*known));
    Fault {
        what: match name {
            Some((_, name)) => format!("0x{code:08X} {name}"),
            None => format!("0x{code:08X}"),
        },
        gone: is(error::ERROR_GRAPHICS_INVALID_PHYSICAL_MONITOR_HANDLE)
            || is(error::ERROR_GRAPHICS_MONITOR_NO_LONGER_EXISTS)
            || is(error::ERROR_GRAPHICS_I2C_DEVICE_DOES_NOT_EXIST),
    }
}

impl Monitor for Physical {
    fn brightness(&mut self) -> Result<(u32, u32), Fault> {
        let (mut current, mut max) = (0, 0);
        // SAFETY: an open handle and two places for the answer.
        let ok = unsafe {
            GetVCPFeatureAndVCPFeatureReply(
                self.0[0].hPhysicalMonitor,
                0x10,
                ptr::null_mut(),
                &mut current,
                &mut max,
            )
        };
        if ok == 0 {
            return Err(fault());
        }
        Ok((current, max))
    }

    fn write(&mut self, code: u8, value: u16) -> Result<(), Fault> {
        // SAFETY: an open handle.
        if unsafe { SetVCPFeature(self.0[0].hPhysicalMonitor, code, u32::from(value)) } == 0 {
            return Err(fault());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    /// Needs the real monitor plugged in. Only asks Windows which displays there are.
    #[test]
    #[ignore = "needs the monitor"]
    fn finds_the_samsung() {
        assert_eq!(super::matching("SAM101").len(), 1);
        assert!(super::matching("NOPE000").is_empty());
    }
}
