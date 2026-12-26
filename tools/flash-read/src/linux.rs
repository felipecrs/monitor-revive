//! I2C through `/dev/i2c-*` (linux/i2c.h, linux/i2c-dev.h).
//!
//! A bit-banging adapter (i2c-algo-bit, which includes i2c-gpio) can send the coprocessor's bytes
//! exactly: `I2C_M_NOSTART` on an empty message is a START-STOP with no address, and
//! `I2C_M_IGNORE_NAK` carries on after a NAK with a repeated START.

use crate::isp::Bus;
use std::ffi::{c_int, c_ulong};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;

unsafe extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
}

const I2C_FUNCS: c_ulong = 0x0705;
const I2C_RDWR: c_ulong = 0x0707;
const M_RD: u16 = 0x0001;
const M_IGNORE_NAK: u16 = 0x1000;
const M_NOSTART: u16 = 0x4000;
const FUNC_PROTOCOL_MANGLING: c_ulong = 0x0004;
const FUNC_NOSTART: c_ulong = 0x0010;
const EINVAL: i32 = 22;
const EOPNOTSUPP: i32 = 95;

#[repr(C)]
struct Msg {
    addr: u16,
    flags: u16,
    len: u16,
    buf: *mut u8,
}

#[repr(C)]
struct Rdwr {
    msgs: *mut Msg,
    nmsgs: u32,
}

pub struct LinuxBus {
    file: File,
    funcs: c_ulong,
}

/// A message for the 8-bit write address `addr`.
fn msg(addr: u8, flags: u16, buf: &mut [u8]) -> Msg {
    Msg {
        addr: u16::from(addr >> 1),
        flags,
        len: buf.len() as u16,
        buf: buf.as_mut_ptr(),
    }
}

impl LinuxBus {
    pub fn open(path: &str) -> Result<Self, String> {
        let file = File::options()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("{path}: {e}"))?;
        let mut funcs: c_ulong = 0;
        // SAFETY: I2C_FUNCS stores one unsigned long.
        if unsafe { ioctl(file.as_raw_fd(), I2C_FUNCS, &mut funcs as *mut c_ulong) } < 0 {
            return Err(format!(
                "{path} is not an I2C bus: {}",
                io::Error::last_os_error()
            ));
        }
        Ok(LinuxBus { file, funcs })
    }

    fn rdwr(&mut self, msgs: &mut [Msg]) -> io::Result<()> {
        let mut data = Rdwr {
            msgs: msgs.as_mut_ptr(),
            nmsgs: msgs.len() as u32,
        };
        // SAFETY: every message points to a live buffer of its `len`, for the whole call.
        match unsafe { ioctl(self.file.as_raw_fd(), I2C_RDWR, &mut data as *mut Rdwr) } {
            n if n < 0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }
}

/// Errors that mean the adapter cannot send this at all, as opposed to a NAK.
fn unsupported(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(EINVAL | EOPNOTSUPP))
}

impl Bus for LinuxBus {
    fn transfer(&mut self, addr: u8, write: &[u8], read: &mut [u8]) -> Result<(), String> {
        let mut write = write.to_vec();
        let mut msgs = Vec::new();
        if !write.is_empty() {
            msgs.push(msg(addr, 0, &mut write));
        }
        if !read.is_empty() {
            msgs.push(msg(addr, M_RD, read));
        }
        self.rdwr(&mut msgs)
            .map_err(|e| format!("I2C at {addr:02X}: {e}"))
    }

    fn start_stop(&mut self) -> Result<bool, String> {
        if self.funcs & FUNC_NOSTART == 0 {
            return Ok(false);
        }
        Ok(self.rdwr(&mut [msg(0, M_NOSTART, &mut [])]).is_ok())
    }

    fn address_chain(&mut self, addrs: &[u8]) -> Result<String, String> {
        let ignore = if self.funcs & FUNC_PROTOCOL_MANGLING != 0 {
            M_IGNORE_NAK
        } else {
            0
        };
        let mut msgs: Vec<Msg> = addrs.iter().map(|&a| msg(a, ignore, &mut [])).collect();
        match self.rdwr(&mut msgs) {
            Ok(()) => return Ok("one transfer, repeated START between".into()),
            Err(e) if unsupported(&e) => {
                return Err(format!("this adapter cannot send an address alone: {e}"));
            }
            Err(_) if ignore == 0 => {}
            Err(e) => return Ok(format!("the transfer failed partway: {e}")),
        }
        // A NAK ended the transfer early. Send each byte alone, with a STOP after it.
        for msg in &mut msgs {
            if let Err(e) = self.rdwr(std::slice::from_mut(msg))
                && unsupported(&e)
            {
                return Err(format!("this adapter cannot send an address alone: {e}"));
            }
        }
        Ok("NAKed, so sent one by one with a STOP after each".into())
    }
}
