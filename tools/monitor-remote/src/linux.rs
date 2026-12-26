//! DDC/CI through `/dev/i2c-*` (load the `i2c-dev` module and allow the user to open it).
//! Not tried on a monitor.

use crate::ddcci;
use crate::remote::{Fault, Monitor};
use std::ffi::{c_int, c_ulong};
use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::thread;
use std::time::Duration;

unsafe extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
}

const I2C_RDWR: c_ulong = 0x0707;
const M_RD: u16 = 0x0001;
/// The display's 7-bit I2C address for DDC/CI.
const ADDRESS: u16 = 0x37;
const ENOENT: i32 = 2;
const ENODEV: i32 = 19;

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

struct Bus(File);

/// The I2C bus of the one connector whose monitor's EDID ID starts with `model`.
fn bus(model: &str) -> Result<String, String> {
    let mut found = Vec::new();
    let drm = Path::new("/sys/class/drm");
    for connector in fs::read_dir(drm).map_err(|e| format!("{}: {e}", drm.display()))? {
        let dir = connector.map_err(|e| e.to_string())?.path();
        let Ok(edid) = fs::read(dir.join("edid")) else {
            continue;
        };
        if !ddcci::edid_id(&edid).is_some_and(|id| id.starts_with(model)) {
            continue;
        }
        // HDMI links to its bus as `ddc`; DisplayPort has the AUX bus as a subfolder
        let linked = fs::read_link(dir.join("ddc")).ok();
        let name = linked
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .or_else(|| {
                fs::read_dir(&dir).ok()?.flatten().find_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    name.starts_with("i2c-").then_some(name)
                })
            });
        // shortcut: the proprietary NVIDIA driver lists no bus here; match by reading the EDID on
        // each bus if someone needs that
        found.push(name.ok_or_else(|| format!("{}: no I2C bus listed", dir.display()))?);
    }
    match found.as_slice() {
        [name] => Ok(format!("/dev/{name}")),
        _ => Err(format!(
            "expected one monitor matching '{model}', found {}",
            found.len()
        )),
    }
}

pub fn open(model: &str) -> Result<Box<dyn Monitor>, String> {
    let path = bus(model)?;
    let file = File::options()
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|e| format!("{path}: {e}"))?;
    Ok(Box::new(Bus(file)))
}

fn fault(e: io::Error) -> Fault {
    Fault {
        gone: matches!(e.raw_os_error(), Some(ENOENT | ENODEV)),
        what: e.to_string(),
    }
}

impl Bus {
    fn transfer(&mut self, flags: u16, buf: &mut [u8]) -> Result<(), Fault> {
        let mut msg = Msg {
            addr: ADDRESS,
            flags,
            len: buf.len() as u16,
            buf: buf.as_mut_ptr(),
        };
        let mut data = Rdwr {
            msgs: &mut msg,
            nmsgs: 1,
        };
        // SAFETY: the one message points to a live buffer of its `len`, for the whole call.
        match unsafe { ioctl(self.0.as_raw_fd(), I2C_RDWR, &mut data as *mut Rdwr) } {
            n if n < 0 => Err(fault(io::Error::last_os_error())),
            _ => Ok(()),
        }
    }
}

impl Monitor for Bus {
    fn brightness(&mut self) -> Result<(u32, u32), Fault> {
        self.transfer(0, &mut ddcci::get(0x10))?;
        thread::sleep(Duration::from_millis(40)); // the standard's wait before the reply
        let mut reply = [0; 11];
        self.transfer(M_RD, &mut reply)?;
        ddcci::reply(0x10, &reply).map_err(|why| Fault {
            what: why.into(),
            gone: false,
        })
    }

    fn write(&mut self, code: u8, value: u16) -> Result<(), Fault> {
        self.transfer(0, &mut ddcci::set(code, value))?;
        thread::sleep(Duration::from_millis(50)); // the standard's wait after a set
        Ok(())
    }
}
