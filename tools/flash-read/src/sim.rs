//! A pretend scaler, built from the same reading of the firmware as `isp.rs`. The dry run prints
//! what would go to it, and the tests run against it. It proves nothing about the real chip.

use crate::isp::{Bus, Device};
use std::collections::HashMap;

#[derive(Default)]
#[cfg_attr(not(test), allow(dead_code))]
pub enum Fault {
    #[default]
    None,
    /// The entry sequence does nothing.
    NoIsp,
    /// The bus can send neither the pulses nor bare addresses, like NVAPI on Windows.
    Refused,
    /// The bus dies after this many transfers.
    FailAfter(u32),
    /// The opcode byte of the buffer keeps this value whatever is written.
    StuckOpcode(u8),
    /// The controller stops doing anything after this many transfers to the flash.
    StaleAfter(usize),
}

pub struct Sim {
    flash: Vec<u8>,
    jedec: [u8; 3],
    edid: [u8; 12],
    entry: Vec<u8>,
    exit: Vec<u8>,
    registers: HashMap<u16, u8>,
    reply: [u8; 3],
    transfers: u32,
    pub fault: Fault,
    pub in_isp: bool,
    pub exits: u32,
    /// ISP commands that reached the firmware while it was not in ISP mode.
    pub outside_isp: u32,
    /// SPI opcodes the controller was told to run.
    pub opcodes: Vec<u8>,
}

impl Sim {
    pub fn new(dev: &Device, flash: Vec<u8>) -> Self {
        let mut edid = [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0];
        if let Some(id) = dev.edid.first().filter(|id| id.len() == 7) {
            let vendor = id[..3]
                .bytes()
                .fold(0u16, |v, c| v << 5 | u16::from(c - b'A' + 1));
            edid[8..10].copy_from_slice(&vendor.to_be_bytes());
            edid[10..]
                .copy_from_slice(&u16::from_str_radix(&id[3..], 16).unwrap_or(0).to_le_bytes());
        }
        Sim {
            flash,
            jedec: dev.jedec.first().copied().unwrap_or_default(),
            edid,
            entry: dev.entry.clone(),
            exit: dev.exit.clone(),
            registers: HashMap::from([(dev.flash_select_register, 1)]),
            reply: [0; 3],
            transfers: 0,
            fault: Fault::None,
            in_isp: false,
            exits: 0,
            outside_isp: 0,
            opcodes: Vec::new(),
        }
    }

    fn register(&self, reg: u16) -> u8 {
        self.registers.get(&reg).copied().unwrap_or(0)
    }

    fn run_spi(&mut self) {
        let (sent, receive, opcode) = (
            self.register(0xA800),
            self.register(0xA801),
            self.register(0xA802),
        );
        if matches!(self.fault, Fault::StaleAfter(n) if self.opcodes.len() >= n) {
            return;
        }
        self.opcodes.push(opcode);
        let addr = (0xA803..=0xA805).fold(0usize, |a, r| a << 8 | usize::from(self.register(r)));
        for i in 0..usize::from(receive) {
            let byte = match opcode {
                0x9F => self.jedec.get(i).copied().unwrap_or(0),
                0x05 => 0x9C,
                0x03 => self.flash.get(addr + i).copied().unwrap_or(0xFF),
                other => panic!("the flash was sent opcode {other:02X}"),
            };
            self.registers
                .insert(0xA802 + u16::from(sent) + i as u16, byte);
        }
    }
}

impl Bus for Sim {
    fn transfer(&mut self, addr: u8, write: &[u8], read: &mut [u8]) -> Result<(), String> {
        if addr == 0xA0 {
            read.copy_from_slice(&self.edid[..read.len()]);
            return Ok(());
        }
        self.transfers += 1;
        if matches!(self.fault, Fault::FailAfter(n) if self.transfers > n) {
            return Err("the bus failed".into());
        }
        match write {
            [] => {}
            _ if !self.in_isp => self.outside_isp += 1,
            [_, 0x78, hi, lo, value, _] => {
                let reg = u16::from_be_bytes([*hi, *lo]);
                let value = match self.fault {
                    Fault::StuckOpcode(stuck) if reg == 0xA802 => stuck,
                    _ => *value,
                };
                self.registers.insert(reg, value);
                self.reply = [1, 0, 0];
            }
            [_, 0x87, hi, lo, _] => {
                self.reply = [1, 0, self.register(u16::from_be_bytes([*hi, *lo]))]
            }
            [_, 0x25, _] => {
                self.run_spi();
                self.reply = [1, 0, 0];
            }
            other => panic!("unknown packet {other:02X?}"),
        }
        if !read.is_empty() {
            let reply = if self.in_isp {
                self.reply
            } else {
                [0x6E, 0x80, 0xBE]
            };
            read.copy_from_slice(&reply[..read.len()]);
        }
        Ok(())
    }

    fn start_stop(&mut self) -> Result<bool, String> {
        Ok(!matches!(self.fault, Fault::Refused))
    }

    fn address_chain(&mut self, addrs: &[u8]) -> Result<String, String> {
        if addrs == self.exit {
            self.in_isp = false;
            self.exits += 1;
        }
        if matches!(self.fault, Fault::Refused) {
            return Err("refused".into());
        }
        if addrs == self.entry && !matches!(self.fault, Fault::NoIsp) {
            self.in_isp = true;
            self.reply = [1, 0, 0];
        }
        Ok(String::new())
    }
}
