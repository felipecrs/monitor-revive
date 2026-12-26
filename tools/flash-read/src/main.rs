mod isp;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod nvapi;
mod sim;

use isp::{Bus, CHUNK, Device, INTERRUPTED, Session, SpiRead};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::Ordering;

const USAGE: &str =
    "usage: flash-read <device.conf> <edid | probe | id | dump <file>> [--send --bus <bus>]
  edid    read the EDID, as any computer does when a monitor is plugged in; no ISP traffic
  probe   enter ISP mode, read its reply, leave
  id      also read which flash chip is selected, its JEDEC ID and status
  dump    read the selected flash twice and save it if both reads agree
Without --send nothing is sent: the transactions are printed.
<bus> is a display name such as \\\\.\\DISPLAY1 on Windows, /dev/i2c-N on Linux.";

#[derive(PartialEq)]
enum Stage {
    Edid,
    Probe,
    Id,
    Dump(PathBuf),
}

/// Prints every transaction that goes through it.
struct Trace<B>(B);

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

impl<B: Bus> Bus for Trace<B> {
    fn transfer(&mut self, addr: u8, write: &[u8], read: &mut [u8]) -> Result<(), String> {
        let result = self.0.transfer(addr, write, read);
        let got = match &result {
            Ok(()) => hex(read),
            Err(e) => e.clone(),
        };
        let start = if write.is_empty() {
            String::new()
        } else {
            format!("START {addr:02X}, {}, ", hex(write))
        };
        match (read.len(), &result) {
            (0, Ok(())) => println!("{start}STOP"),
            (0, Err(e)) => println!("{start}STOP  ({e})"),
            (n, _) => println!("{start}START {:02X}, read {n} -> {got}, STOP", addr | 1),
        }
        result
    }

    fn start_stop(&mut self) -> Result<bool, String> {
        let sent = self.0.start_stop()?;
        println!(
            "{}",
            if sent {
                "START, STOP"
            } else {
                "(START, STOP with no address: this bus cannot, skipped)"
            }
        );
        Ok(sent)
    }

    fn address_chain(&mut self, addrs: &[u8]) -> Result<String, String> {
        let how = self.0.address_chain(addrs)?;
        let bytes: Vec<String> = addrs.iter().map(|a| format!("START {a:02X}")).collect();
        println!("{}, STOP  (ACKs ignored) {how}", bytes.join(", "));
        Ok(how)
    }
}

/// Read the EDID on the chosen bus and stop unless it is a monitor the device file names.
fn check_monitor(bus: &mut dyn Bus, dev: &Device) -> Result<(), String> {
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

/// The `id` stage, inside a session: which chip is selected, what it is, its status register.
fn identify(session: &mut Session, dev: &Device) -> Result<bool, String> {
    let select = session.read_reg(dev.flash_select_register)?;
    println!(
        "flash select register {:04X} = {select:02X}: flash chip {} (by the static analysis)",
        dev.flash_select_register,
        if select & 1 == 1 { 1 } else { 2 }
    );
    let id = session.spi(SpiRead::JedecId)?;
    let known = dev.jedec.iter().any(|k| k[..] == id[..]);
    println!(
        "JEDEC ID: {}{}",
        hex(&id),
        if known {
            ""
        } else {
            " (NOT in the device file)"
        }
    );
    println!("status register: {}", hex(&session.spi(SpiRead::Status)?));
    Ok(known)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn dump(bus: &mut dyn Bus, dev: &Device, out: &Path) -> Result<(), String> {
    let (one, two) = (with_suffix(out, ".pass1"), with_suffix(out, ".pass2"));
    // Never overwrite a dump, whole or partial, that is already there.
    if let Some(p) = [out, &one, &two].into_iter().find(|p| p.exists()) {
        return Err(format!("{} exists", p.display()));
    }

    let (mut session, _) = Session::enter(bus, dev)?;
    if !identify(&mut session, dev)? {
        return Err("unknown flash chip, so its size is not known: not dumping".into());
    }
    let create = |p: &Path| File::create_new(p).map_err(|e| format!("{}: {e}", p.display()));
    let (mut file_one, mut file_two) = (create(&one)?, create(&two)?);
    let first = session.read_flash(dev.flash_size, CHUNK, &mut file_one)?;
    let second = session.read_flash(dev.flash_size, CHUNK / 2, &mut file_two)?;
    session.close()?;

    if let Some(at) = first.iter().zip(&second).position(|(a, b)| a != b) {
        return Err(format!(
            "the two reads differ, first at {at:06X}; kept {} and {}",
            one.display(),
            two.display()
        ));
    }
    if first.iter().all(|&b| b == first[0]) {
        return Err(format!(
            "every byte is {:02X}: that is not a firmware; kept {}",
            first[0],
            one.display()
        ));
    }
    drop((file_one, file_two));
    fs::rename(&one, out).map_err(|e| format!("renaming {}: {e}", one.display()))?;
    let _ = fs::remove_file(&two);
    println!("{} bytes, both reads agree: {}", first.len(), out.display());
    println!("Only the selected flash chip was read, not the other one.");
    Ok(())
}

fn probe_or_id(bus: &mut dyn Bus, dev: &Device, stage: &Stage) -> Result<(), String> {
    let (mut session, reply) = Session::enter(bus, dev)?;
    println!("ISP reply after entry: {}", hex(&reply));
    if *stage == Stage::Id {
        identify(&mut session, dev)?;
    }
    session.close()
}

fn dry_run(dev: &Device, stage: &Stage) -> Result<(), String> {
    println!("DRY RUN: nothing is sent. Replies below are made up.");
    println!(
        "From Windows NVIDIA's driver refuses the entry: only Linux or a Raspberry Pi can try it.\n"
    );
    let mut bus = Trace(sim::Sim::new(dev, Vec::new()));
    check_monitor(&mut bus, dev)?;
    if *stage == Stage::Edid {
        return Ok(());
    }
    if !matches!(stage, Stage::Dump(_)) {
        return probe_or_id(&mut bus, dev, stage);
    }
    let (mut session, _) = Session::enter(&mut bus, dev)?;
    identify(&mut session, dev)?;
    println!("\n--- the first {CHUNK} bytes of the dump ---");
    session.read_flash(CHUNK, CHUNK, &mut std::io::sink())?;
    println!(
        "\n--- and so on to {:06X}, then all of it again, then: ---",
        dev.flash_size
    );
    session.close()?;
    let transfers = 2 * dev.flash_size.div_ceil(CHUNK);
    // 7 + 6 register writes, 3 read-backs, 1 run, CHUNK reads, each with two pauses.
    let pauses = u64::from(17 + CHUNK) * 2 * dev.reply_wait_ms + dev.spi_wait_ms;
    println!(
        "{transfers} SPI transfers in all. The pauses alone take about {:.0} hours.",
        f64::from(transfers) * pauses as f64 / 3_600_000.0
    );
    Ok(())
}

#[cfg(windows)]
fn open(bus: &str, dev: &Device) -> Result<impl Bus, String> {
    nvapi::NvapiBus::open(bus, dev.nvapi_speed_khz)
}

#[cfg(target_os = "linux")]
fn open(bus: &str, _: &Device) -> Result<impl Bus, String> {
    linux::LinuxBus::open(bus)
}

/// Make Ctrl+C (and a closing window) end the session properly instead of killing the process.
#[cfg(windows)]
fn catch_interrupts() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
    }
    extern "system" fn handler(event: u32) -> i32 {
        INTERRUPTED.store(true, Ordering::Relaxed);
        // For close, logoff and shutdown the process dies when this returns: give the exit time.
        if event >= 2 {
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
        1
    }
    // SAFETY: the handler only touches an atomic and sleeps.
    unsafe { SetConsoleCtrlHandler(handler, 1) };
}

#[cfg(unix)]
fn catch_interrupts() {
    unsafe extern "C" {
        fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
    }
    extern "C" fn handler(_: i32) {
        INTERRUPTED.store(true, Ordering::Relaxed);
    }
    // SIGHUP, SIGINT, SIGTERM.
    for signum in [1, 2, 15] {
        // SAFETY: storing to an atomic is async-signal-safe.
        unsafe { signal(signum, handler) };
    }
}

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let send = args
        .iter()
        .position(|a| a == "--send")
        .map(|i| args.remove(i))
        .is_some();
    let mut bus_name = None;
    if let Some(i) = args.iter().position(|a| a == "--bus") {
        if i + 1 >= args.len() {
            return Err(USAGE.into());
        }
        bus_name = Some(args.remove(i + 1));
        args.remove(i);
    }
    let (conf, stage) = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [conf, "edid"] => (conf, Stage::Edid),
        [conf, "probe"] => (conf, Stage::Probe),
        [conf, "id"] => (conf, Stage::Id),
        [conf, "dump", out] => (conf, Stage::Dump(out.into())),
        _ => return Err(USAGE.into()),
    };
    let text = fs::read_to_string(conf).map_err(|e| format!("{conf}: {e}"))?;
    let dev = Device::parse(&text).map_err(|e| format!("{conf}: {e}"))?;

    if !send {
        return dry_run(&dev, &stage);
    }
    let bus_name = bus_name.ok_or("--send needs --bus: nothing is picked for you")?;
    let mut bus = open(&bus_name, &dev)?;
    catch_interrupts();
    check_monitor(&mut bus, &dev)?;
    match &stage {
        Stage::Edid => Ok(()),
        Stage::Dump(out) => dump(&mut bus, &dev, out),
        _ => probe_or_id(&mut Trace(bus), &dev, &stage),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dump_saves_the_flash_and_refuses_to_overwrite() {
        let conf = include_str!("../../../devices/samsung-lu28r550uql/flash-read.conf");
        let mut dev = Device::parse(conf).unwrap();
        (dev.reply_wait_ms, dev.spi_wait_ms, dev.flash_size) = (0, 0, 64);
        let flash: Vec<u8> = (0..64).collect();
        let out = std::env::temp_dir().join(format!("flash-read-test-{}.bin", std::process::id()));
        let mut bus = sim::Sim::new(&dev, flash.clone());
        check_monitor(&mut bus, &dev).unwrap();
        dump(&mut bus, &dev, &out).unwrap();
        assert_eq!(fs::read(&out).unwrap(), flash);
        assert!(!with_suffix(&out, ".pass1").exists() && !with_suffix(&out, ".pass2").exists());
        assert!(dump(&mut bus, &dev, &out).is_err());
        fs::remove_file(out).unwrap();
        dev.edid = vec!["SAM0000".into()];
        assert!(check_monitor(&mut bus, &dev).is_err());
    }
}
