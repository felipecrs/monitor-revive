//! I2C through NVIDIA's NVAPI. Declarations follow nvapi.h and nvapi_interface.h
//! (https://github.com/NVIDIA/nvapi).
//!
//! NVAPI cannot send a START-STOP with no address, cannot put a repeated START between two
//! addresses and cannot ignore a NAK. Whether it sends an address with no data at all is not
//! documented.

use crate::isp::Bus;
use std::ffi::{CString, c_char, c_void};
use std::mem::transmute;
use std::ptr::null_mut;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *const c_void;
}

const INVALID_ARGUMENT: i32 = -5;

/// NV_I2C_INFO_V3.
#[repr(C)]
struct I2cInfo {
    version: u32,
    display_mask: u32,
    is_ddc_port: u8,
    dev_address: u8,
    reg_address: *mut u8,
    reg_address_size: u32,
    data: *mut u8,
    size: u32,
    speed_deprecated: u32,
    speed_khz: u32,
    port_id: u8,
    is_port_id_set: u32,
}

type I2cFn = unsafe extern "C" fn(*mut c_void, *mut I2cInfo) -> i32;
type MessageFn = unsafe extern "C" fn(i32, *mut [u8; 64]) -> i32;

pub struct NvapiBus {
    gpu: *mut c_void,
    mask: u32,
    speed: u32,
    write: I2cFn,
    read: I2cFn,
    message: MessageFn,
}

impl NvapiBus {
    /// `display` is a Windows display name such as `\\.\DISPLAY1`.
    pub fn open(display: &str, khz: u32) -> Result<Self, String> {
        // NV_I2C_SPEED.
        let speed = 1 + [3, 10, 33, 100, 200, 400]
            .iter()
            .position(|&k| k == khz)
            .ok_or("nvapi_speed_khz must be 3, 10, 33, 100, 200 or 400")?
            as u32;
        let dll = if cfg!(target_pointer_width = "64") {
            "nvapi64.dll"
        } else {
            "nvapi.dll"
        };
        let dll: Vec<u16> = dll.encode_utf16().chain([0]).collect();
        let name = CString::new(display).map_err(|_| "bad display name")?;
        // SAFETY: every signature below is the one nvapi.h declares for that interface id, the
        // pointers passed are to live locals of the declared size, and null results are rejected.
        unsafe {
            // 0x800: search System32 only.
            let module = LoadLibraryExW(dll.as_ptr(), null_mut(), 0x800);
            if module.is_null() {
                return Err("no NVAPI: is an NVIDIA driver installed?".into());
            }
            let query = GetProcAddress(module, c"nvapi_QueryInterface".as_ptr());
            if query.is_null() {
                return Err("nvapi_QueryInterface is missing".into());
            }
            let query: unsafe extern "C" fn(u32) -> *const c_void = transmute(query);
            let find = |id: u32| {
                let f = query(id);
                if f.is_null() {
                    Err(format!("NVAPI function {id:08X} is missing"))
                } else {
                    Ok(f)
                }
            };
            let initialize: unsafe extern "C" fn() -> i32 = transmute(find(0x0150_E828)?);
            let handle_of: unsafe extern "C" fn(*const c_char, *mut *mut c_void) -> i32 =
                transmute(find(0x35C2_9134)?);
            let output_of: unsafe extern "C" fn(*mut c_void, *mut u32) -> i32 =
                transmute(find(0xD995_937E)?);
            let gpus_of: unsafe extern "C" fn(
                *mut c_void,
                *mut [*mut c_void; 64],
                *mut u32,
            ) -> i32 = transmute(find(0x34EF_9506)?);
            let mut bus = NvapiBus {
                gpu: null_mut(),
                mask: 0,
                speed,
                write: transmute::<*const c_void, I2cFn>(find(0xE812_EB07)?),
                read: transmute::<*const c_void, I2cFn>(find(0x2FDE_12C5)?),
                message: transmute::<*const c_void, MessageFn>(find(0x6C2D_048C)?),
            };
            let check = |status: i32, what: &str| match status {
                0 => Ok(()),
                s => Err(format!("{what} {display}: {}", bus.describe(s))),
            };
            check(initialize(), "initialising NVAPI for")?;
            let (mut handle, mut mask, mut gpus, mut count) = (null_mut(), 0, [null_mut(); 64], 0);
            check(handle_of(name.as_ptr(), &mut handle), "finding")?;
            check(output_of(handle, &mut mask), "finding the output of")?;
            check(gpus_of(handle, &mut gpus, &mut count), "finding the GPU of")?;
            if count != 1 {
                return Err(format!("{display} is driven by {count} GPUs, expected 1"));
            }
            bus.gpu = gpus[0];
            bus.mask = mask;
            Ok(bus)
        }
    }

    fn describe(&self, status: i32) -> String {
        let mut text = [0; 64];
        // SAFETY: NvAPI_GetErrorMessage fills a 64-byte NvAPI_ShortString.
        unsafe { (self.message)(status, &mut text) };
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        format!("{} ({status})", String::from_utf8_lossy(&text[..end]))
    }

    fn call(&self, function: I2cFn, address: u8, data: &mut [u8]) -> i32 {
        // Address-only writes have no data, but the driver still wants a pointer.
        let mut nothing = 0u8;
        let mut info = I2cInfo {
            version: size_of::<I2cInfo>() as u32 | 3 << 16,
            display_mask: self.mask,
            is_ddc_port: 1,
            dev_address: address,
            reg_address: null_mut(),
            reg_address_size: 0,
            data: if data.is_empty() {
                &mut nothing
            } else {
                data.as_mut_ptr()
            },
            size: data.len() as u32,
            speed_deprecated: 0xFFFF,
            speed_khz: self.speed,
            port_id: 0,
            is_port_id_set: 0,
        };
        // SAFETY: `info` and the buffers it points to live across the call, with matching sizes.
        unsafe { function(self.gpu, &mut info) }
    }
}

impl Bus for NvapiBus {
    fn transfer(&mut self, addr: u8, write: &[u8], read: &mut [u8]) -> Result<(), String> {
        let mut write = write.to_vec();
        // A write and then a plain read, with a STOP between. NVAPI's read with a register address
        // did not send it over DisplayPort: the data came from wherever the last read stopped
        // (2026-12-24, one monitor).
        let mut status = 0;
        if !write.is_empty() || read.is_empty() {
            status = self.call(self.write, addr, &mut write);
        }
        if status == 0 && !read.is_empty() {
            // A plain read takes the read address, as in NVIDIA's i2c sample.
            status = self.call(self.read, addr | 1, read);
        }
        match status {
            0 => Ok(()),
            s => Err(format!("I2C at {addr:02X}: {}", self.describe(s))),
        }
    }

    fn start_stop(&mut self) -> Result<bool, String> {
        Ok(false)
    }

    fn address_chain(&mut self, addrs: &[u8]) -> Result<String, String> {
        let mut report = Vec::new();
        for &addr in addrs {
            match self.call(self.write, addr, &mut []) {
                // Only the first address: after that, something already went out.
                INVALID_ARGUMENT if report.is_empty() => {
                    return Err(format!(
                        "NVAPI refused an address with no data ({addr:02X})"
                    ));
                }
                0 => report.push(format!("{addr:02X} ACK")),
                s => report.push(format!("{addr:02X} {}", self.describe(s))),
            }
        }
        Ok(format!("NVAPI, a STOP after each: {}", report.join(", ")))
    }
}

#[cfg(all(test, target_pointer_width = "64"))]
mod tests {
    #[test]
    fn struct_matches_the_header() {
        assert_eq!(size_of::<super::I2cInfo>(), 64);
        assert_eq!(std::mem::offset_of!(super::I2cInfo, data), 32);
        assert_eq!(std::mem::offset_of!(super::I2cInfo, is_port_id_set), 56);
    }
}
