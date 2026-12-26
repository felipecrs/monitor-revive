//! Novatek ISP over I2C, as the monitor's coprocessor speaks it, read side only.
//!
//! `cop:XXXX` is an offset in the coprocessor program. Everything that can reach the scaler goes
//! through [`Cmd::packet`], which is where read-only is enforced.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Set by Ctrl+C. The next command fails, so the session unwinds and sends the exit sequence.
pub static INTERRUPTED: AtomicBool = AtomicBool::new(false);

pub trait Bus {
    /// With the 8-bit write address `addr`: write `write`, then read into `read`. Either may be
    /// empty, not both. Linux joins them with a repeated START, NVAPI puts a STOP between.
    fn transfer(&mut self, addr: u8, write: &[u8], read: &mut [u8]) -> Result<(), String>;
    /// START then STOP with no address byte. `Ok(false)`: this bus cannot do that.
    fn start_stop(&mut self) -> Result<bool, String>;
    /// Address bytes only, ACKs ignored. `Ok` says how it went, `Err` that the bus cannot send it
    /// and nothing went out.
    fn address_chain(&mut self, addrs: &[u8]) -> Result<String, String>;
}

/// Read the EDID on the chosen bus and stop unless it is a monitor the device file names.
pub fn check_monitor(bus: &mut dyn Bus, dev: &Device) -> Result<(), String> {
    let mut edid = [0; 12];
    bus.transfer(0xA0, &[0], &mut edid)?;
    if edid[..8] != [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0] {
        return Err("no EDID on this bus: the header does not match".into());
    }
    let vendor = u16::from_be_bytes([edid[8], edid[9]]);
    let letters: String = [10, 5, 0]
        .iter()
        .map(|s| char::from(b'@' + (vendor >> s & 31) as u8))
        .collect();
    let id = format!("{letters}{:04X}", u16::from_le_bytes([edid[10], edid[11]]));
    if !dev.edid.contains(&id) {
        return Err(format!(
            "the monitor on this bus is {id}, not {:?}; nothing else was sent",
            dev.edid
        ));
    }
    println!("monitor: {id}");
    Ok(())
}

/// The values of one monitor, read from its `flash-read.conf`.
pub struct Device {
    pub edid: Vec<String>,
    pub isp_address: u8,
    pub entry_start_stops: u32,
    pub entry: Vec<u8>,
    pub entry_repeats: u32,
    pub exit: Vec<u8>,
    pub flash_size: u32,
    pub jedec: Vec<[u8; 3]>,
    pub flash_select_register: u16,
    /// Linux has no way to set the speed of a bus.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub nvapi_speed_khz: u32,
    pub reply_wait_ms: u64,
    pub spi_wait_ms: u64,
}

impl Device {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut map = std::collections::HashMap::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("no '=' in: {line}"))?;
            if map.insert(key.trim(), value.trim()).is_some() {
                return Err(format!("{} is set twice", key.trim()));
            }
        }
        let mut take = |key: &str| map.remove(key).ok_or_else(|| format!("{key} is missing"));
        let num =
            |s: &str, radix| u32::from_str_radix(s, radix).map_err(|_| format!("bad number: {s}"));
        let byte = |s: &str| u8::from_str_radix(s, 16).map_err(|_| format!("bad byte: {s}"));
        // Address-only entry bytes must be writes, so bit 0 is clear.
        let addresses = |s: &str| {
            s.split_whitespace()
                .map(|a| {
                    byte(a).and_then(|a| {
                        if a & 1 == 0 {
                            Ok(a)
                        } else {
                            Err(format!("odd address {a:02X}"))
                        }
                    })
                })
                .collect::<Result<Vec<u8>, String>>()
        };
        let device = Device {
            edid: take("edid")?.split_whitespace().map(String::from).collect(),
            isp_address: addresses(take("isp_address")?)?
                .first()
                .copied()
                .ok_or("isp_address is empty")?,
            entry_start_stops: num(take("entry_start_stops")?, 10)?,
            entry: addresses(take("entry")?)?,
            entry_repeats: num(take("entry_repeats")?, 10)?,
            exit: addresses(take("exit")?)?,
            flash_size: num(take("flash_size")?, 16)?,
            jedec: take("jedec")?
                .split_whitespace()
                .map(|id| {
                    let [_, a, b, c] = num(id, 16)?.to_be_bytes();
                    Ok([a, b, c])
                })
                .collect::<Result<_, String>>()?,
            flash_select_register: num(take("flash_select_register")?, 16)? as u16,
            nvapi_speed_khz: num(take("nvapi_speed_khz")?, 10)?,
            reply_wait_ms: num(take("reply_wait_ms")?, 10)?.into(),
            spi_wait_ms: num(take("spi_wait_ms")?, 10)?.into(),
        };
        if let Some(key) = map.keys().next() {
            return Err(format!("unknown setting: {key}"));
        }
        // Read data takes a 24-bit address.
        if device.flash_size == 0 || device.flash_size > 0x0100_0000 {
            return Err("flash_size must be 1 to 1000000 (hex)".into());
        }
        Ok(device)
    }
}

/// The only SPI opcodes this tool can put on the flash.
pub const SPI_READ: u8 = 0x03;
pub const SPI_STATUS: u8 = 0x05;
pub const SPI_JEDEC: u8 = 0x9F;

/// SPI controller registers (cop:0029..0070) and its transfer buffer in the scaler's XDATA.
const CONTROLLER: u16 = 0xF0C0;
const BUFFER: u16 = 0xA800;

/// Data bytes per transfer. The coprocessor only ever uses A800..A80F (cop:00CA), and a read needs
/// 2 length bytes, the opcode and 3 address bytes in front.
pub const CHUNK: u32 = 16 - 6;

/// Every register write this tool can make, with the values it may take.
fn writable(reg: u16, value: u8) -> bool {
    match reg {
        0xF0C0 => value == 0x13, // controller mode (cop:0021..002E)
        0xF0C1 | 0xF0C3 | 0xF0C5 => value == 0xA8, // high bytes of the three buffer pointers
        0xF0C2 => value == 0x00, // lengths are at A800
        0xF0C4 => value == 0x02, // bytes to send start at A802
        0xF0C6 => value == 0x03 || value == 0x06, // bytes received go after 1 or 4 sent
        0xA800 => value == 1 || value == 4, // how many bytes to send
        0xA801 => (1..=CHUNK as u8).contains(&value), // how many to receive
        0xA802 => matches!(value, SPI_READ | SPI_STATUS | SPI_JEDEC),
        0xA803..=0xA805 => true, // flash address of a read
        _ => false,
    }
}

/// The three ISP commands this tool can send. Erase (0x2D, 0x1E) and raw SPI (0x53) are not here.
#[derive(Clone, Copy)]
pub enum Cmd {
    WriteReg(u16, u8),
    ReadReg(u16),
    /// Run the SPI transfer set up in the registers (cop:794D).
    RunSpi,
}

impl Cmd {
    /// `length, opcode, arguments, XOR of the I2C address and all of those` (cop:662A).
    pub fn packet(self, isp_address: u8) -> Result<Vec<u8>, String> {
        let mut packet = match self {
            Cmd::WriteReg(reg, value) => {
                if !writable(reg, value) {
                    return Err(format!("refused: write {value:02X} to register {reg:04X}"));
                }
                let [hi, lo] = reg.to_be_bytes();
                vec![0x04, 0x78, hi, lo, value] // cop:732A
            }
            Cmd::ReadReg(reg) => {
                let [hi, lo] = reg.to_be_bytes();
                vec![0x03, 0x87, hi, lo] // cop:778F
            }
            Cmd::RunSpi => vec![0x01, 0x25],
        };
        packet.push(packet.iter().fold(isp_address, |x, b| x ^ b));
        Ok(packet)
    }
}

/// What can be asked of the flash. All of them only read.
#[derive(Clone, Copy)]
pub enum SpiRead {
    JedecId,
    Status,
    Data { addr: u32, len: u8 },
}

impl SpiRead {
    /// The bytes sent to the flash, and how many come back.
    fn parts(self) -> (Vec<u8>, u8) {
        match self {
            SpiRead::JedecId => (vec![SPI_JEDEC], 3),
            SpiRead::Status => (vec![SPI_STATUS], 1),
            SpiRead::Data { addr, len } => {
                let [_, a, b, c] = addr.to_be_bytes();
                (vec![SPI_READ, a, b, c], len)
            }
        }
    }
}

/// The scaler in ISP mode. Dropping it sends the exit sequence, so every path out of it does.
pub struct Session<'a> {
    bus: &'a mut dyn Bus,
    dev: &'a Device,
    open: bool,
    /// The running firmware answered, so sending anything more is pointless.
    lost: bool,
}

impl<'a> Session<'a> {
    /// cop:7156 and cop:75FE. Returns the reply the ISP offers right after entry.
    pub fn enter(bus: &'a mut dyn Bus, dev: &'a Device) -> Result<(Self, [u8; 3]), String> {
        let mut session = Session {
            bus,
            dev,
            open: false,
            lost: false,
        };
        sleep(Duration::from_millis(2));
        for _ in 0..dev.entry_start_stops {
            if !session.bus.start_stop()? {
                break;
            }
            session.open = true; // something went out, so leaving must send the exit
        }
        for _ in 0..dev.entry_repeats {
            if let Err(e) = session.bus.address_chain(&dev.entry) {
                return Err(if session.open {
                    e
                } else {
                    format!("{e}\nNo ISP traffic reached the monitor.")
                });
            }
            session.open = true;
        }
        sleep(Duration::from_millis(5)); // cop:7177
        let reply = session.reply()?; // cop:717C
        if reply[0] == 0 {
            return Err(format!("not an ISP reply: {reply:02X?}"));
        }
        Ok((session, reply))
    }

    /// Leave ISP mode (cop:75FE with 0: the four bytes once, no pulses).
    pub fn close(mut self) -> Result<(), String> {
        self.leave()
    }

    fn leave(&mut self) -> Result<(), String> {
        if !std::mem::take(&mut self.open) {
            return Ok(());
        }
        self.bus
            .address_chain(&self.dev.exit)
            .map(drop)
            .map_err(|e| {
                format!(
                    "THE EXIT SEQUENCE WAS NOT SENT ({e}). Unplug the monitor's power for 10 s."
                )
            })
    }

    /// cop:6418: a length of 10 or less, one byte, then the data. The running firmware answers
    /// DDC/CI instead (6E 80 BE).
    fn reply(&mut self) -> Result<[u8; 3], String> {
        let mut reply = [0; 3];
        self.bus.transfer(self.dev.isp_address, &[], &mut reply)?;
        self.lost |= reply[0] == self.dev.isp_address;
        if reply[0] > 10 {
            return Err(format!("not an ISP reply: {reply:02X?}"));
        }
        Ok(reply)
    }

    fn command(&mut self, cmd: Cmd) -> Result<[u8; 3], String> {
        if INTERRUPTED.load(Ordering::Relaxed) {
            return Err("interrupted".into());
        }
        let packet = cmd.packet(self.dev.isp_address)?;
        let wait = Duration::from_millis(self.dev.reply_wait_ms);
        self.bus.transfer(self.dev.isp_address, &packet, &mut [])?;
        sleep(wait);
        let reply = self.reply();
        sleep(wait);
        reply
    }

    pub fn read_reg(&mut self, reg: u16) -> Result<u8, String> {
        match self.command(Cmd::ReadReg(reg))? {
            [0, ..] => Err(format!("no data for register {reg:04X}")),
            [_, _, value] => Ok(value),
        }
    }

    /// One SPI transfer, set up in the order of cop:0013..00BD.
    fn spi_once(&mut self, op: SpiRead) -> Result<Vec<u8>, String> {
        let (send, receive) = op.parts();
        let sent = send.len() as u8;
        let controller = [0x13, 0xA8, 0x00, 0xA8, 0x02, 0xA8, sent + 2];
        for (reg, value) in (CONTROLLER..).zip(controller) {
            self.command(Cmd::WriteReg(reg, value))?;
        }
        let buffer: Vec<u8> = [sent, receive].into_iter().chain(send).collect();
        for (reg, &value) in (BUFFER..).zip(&buffer) {
            self.command(Cmd::WriteReg(reg, value))?;
        }
        // The lengths and the opcode decide what the flash is told: read them back before running.
        for (reg, &value) in (BUFFER..).zip(&buffer[..3]) {
            let got = self.read_reg(reg)?;
            if got != value {
                return Err(format!(
                    "register {reg:04X} holds {got:02X}, not {value:02X}: not run"
                ));
            }
        }
        self.command(Cmd::RunSpi)?;
        sleep(Duration::from_millis(self.dev.spi_wait_ms));
        let first = BUFFER + 2 + u16::from(sent);
        (first..first + u16::from(receive))
            .map(|reg| self.read_reg(reg))
            .collect()
    }

    /// Reading has no side effect on the flash, so a failed transfer is simply done again.
    pub fn spi(&mut self, op: SpiRead) -> Result<Vec<u8>, String> {
        let mut tries = 1;
        loop {
            match self.spi_once(op) {
                Err(e) if tries < 3 && !self.lost && !INTERRUPTED.load(Ordering::Relaxed) => {
                    eprintln!("retrying after: {e}");
                    tries += 1;
                }
                result => return result,
            }
        }
    }

    /// Read `size` bytes from 0, writing them to `out` as they arrive. `first` is the length of the
    /// first transfer: two passes with different values put the transfer boundaries elsewhere, so a
    /// controller that returns stale bytes cannot give the same result twice.
    // shortcut: an interrupted dump starts over; add resuming if a pass proves too long to redo.
    pub fn read_flash(
        &mut self,
        size: u32,
        first: u32,
        out: &mut dyn Write,
    ) -> Result<Vec<u8>, String> {
        let mut data = Vec::with_capacity(size as usize);
        let started = Instant::now();
        while (data.len() as u32) < size {
            let addr = data.len() as u32;
            let len = if addr == 0 { first } else { CHUNK }.min(size - addr) as u8;
            let bytes = self.spi(SpiRead::Data { addr, len })?;
            out.write_all(&bytes)
                .map_err(|e| format!("writing the dump: {e}"))?;
            // A wrong start shows here, not hours later.
            if addr == 0 {
                eprintln!("first bytes: {bytes:02X?}");
            }
            data.extend(bytes);
            let done = data.len() as u32;
            if done / 0x1000 != addr / 0x1000 {
                let left =
                    started.elapsed().as_secs_f64() / f64::from(done) * f64::from(size - done);
                eprintln!(
                    "{done:06X} of {size:06X}, about {:.0} min left in this pass",
                    left / 60.0
                );
            }
        }
        Ok(data)
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        if let Err(e) = self.leave() {
            eprintln!("{e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Fault, Sim};

    fn device() -> Device {
        let conf = include_str!("../../../devices/samsung-lu28r550uql/flash-read.conf");
        let mut dev = Device::parse(conf).unwrap();
        dev.reply_wait_ms = 0;
        dev.spi_wait_ms = 0;
        dev
    }

    fn image() -> Vec<u8> {
        (0..95u32).map(|i| (i * 7 + i / 11) as u8).collect()
    }

    #[test]
    fn only_these_writes_can_be_built() {
        let mut registers = std::collections::BTreeSet::new();
        for reg in 0..=u16::MAX {
            for value in 0..=u8::MAX {
                if Cmd::WriteReg(reg, value).packet(0x6E).is_ok() {
                    registers.insert(reg);
                    assert!(
                        reg != 0xA802 || [0x03, 0x05, 0x9F].contains(&value),
                        "opcode {value:02X}"
                    );
                }
            }
        }
        let expected: Vec<u16> = (0xA800..=0xA805).chain(0xF0C0..=0xF0C6).collect();
        assert_eq!(registers.into_iter().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn packets_are_the_coprocessors() {
        assert_eq!(
            Cmd::WriteReg(0xF0C0, 0x13).packet(0x6E).unwrap(),
            [0x04, 0x78, 0xF0, 0xC0, 0x13, 0x31]
        );
        assert_eq!(
            Cmd::ReadReg(0xA800).packet(0x6E).unwrap(),
            [0x03, 0x87, 0xA8, 0x00, 0x42]
        );
        assert_eq!(Cmd::RunSpi.packet(0x6E).unwrap(), [0x01, 0x25, 0x4A]);
    }

    #[test]
    fn reads_the_flash_and_leaves() {
        let dev = device();
        let mut sim = Sim::new(&dev, image());
        let (mut session, _) = Session::enter(&mut sim, &dev).unwrap();
        assert_eq!(session.spi(SpiRead::JedecId).unwrap(), dev.jedec[0]);
        assert_eq!(session.spi(SpiRead::Status).unwrap(), [0x9C]);
        let mut out = Vec::new();
        assert_eq!(session.read_flash(95, CHUNK, &mut out).unwrap(), image());
        assert_eq!(session.read_flash(95, 5, &mut Vec::new()).unwrap(), image());
        assert_eq!(out, image());
        session.close().unwrap();
        assert!(!sim.in_isp);
        assert!(sim.opcodes.iter().all(|op| [0x03, 0x05, 0x9F].contains(op)));
        assert_eq!(sim.outside_isp, 0);
    }

    #[test]
    fn an_error_still_sends_the_exit() {
        let dev = device();
        let mut sim = Sim::new(&dev, image());
        sim.fault = Fault::FailAfter(40);
        {
            let (mut session, _) = Session::enter(&mut sim, &dev).unwrap();
            assert!(session.spi(SpiRead::Data { addr: 0, len: 10 }).is_err());
        }
        assert!(!sim.in_isp);
    }

    #[test]
    fn nothing_is_written_when_isp_is_not_reached() {
        let dev = device();
        let mut sim = Sim::new(&dev, image());
        sim.fault = Fault::NoIsp;
        assert!(Session::enter(&mut sim, &dev).is_err());
        assert_eq!(sim.outside_isp, 0);
        assert_eq!(sim.exits, 1);
    }

    #[test]
    fn a_refused_entry_sends_no_exit_and_says_so() {
        let dev = device();
        let mut sim = Sim::new(&dev, image());
        sim.fault = Fault::Refused;
        let why = Session::enter(&mut sim, &dev).err().unwrap();
        assert!(why.contains("No ISP traffic reached the monitor"), "{why}");
        assert_eq!(sim.exits, 0);
    }

    #[test]
    fn a_wrong_opcode_in_the_buffer_is_not_run() {
        let dev = device();
        let mut sim = Sim::new(&dev, image());
        sim.fault = Fault::StuckOpcode(0xC7);
        let (mut session, _) = Session::enter(&mut sim, &dev).unwrap();
        assert!(session.spi(SpiRead::JedecId).is_err());
        drop(session);
        assert!(sim.opcodes.is_empty());
    }

    #[test]
    fn stale_bytes_make_the_passes_differ() {
        let dev = device();
        let mut sim = Sim::new(&dev, image());
        sim.fault = Fault::StaleAfter(3);
        let (mut session, _) = Session::enter(&mut sim, &dev).unwrap();
        let one = session.read_flash(95, CHUNK, &mut Vec::new()).unwrap();
        let two = session.read_flash(95, 5, &mut Vec::new()).unwrap();
        assert_ne!(one, two);
    }
}
