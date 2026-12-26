//! Drive the recorder firmware (devices/samsung-lu28r550uql/patch-recorder.conf) over DDC/CI.
//!
//! The recorder adds two subcommands to Samsung's factory command C3: 72 reads 16 bytes of RAM, 73
//! starts and stops a log of what the DDC ports do. Stock firmware answers both with zeros.

#[cfg(target_os = "linux")]
use flash_read::linux;
#[cfg(windows)]
use flash_read::nvapi;
use flash_read::{isp, isp::Bus, isp::Device};
use std::process::ExitCode;
use std::thread::sleep;
use std::time::Duration;

const USAGE: &str = "usage: ddc-record <device.conf> --bus <bus> <command>
  peek <addr> [rows]            print monitor RAM, 16 bytes a row, within A000-AFFF
  run <addr> <events> [probes]  log up to <events> events at <addr> while reading the brightness
                                <probes> times (default 3), then print the log
  log <addr> <events>           print that log again
<bus> is a display name such as \\\\.\\DISPLAY1 on Windows, /dev/i2c-N on Linux.
<addr> is hex, the other numbers decimal.";

const DDC: u8 = 0x6E;
// As in patch-recorder.conf.
const ENTRY: usize = 9;
const LEFT: u16 = 0xAFFD;
const ALL_SOURCES: u8 = 0x3F;

fn frame(data: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x51, 0x80 | data.len() as u8];
    frame.extend_from_slice(data);
    frame.push(frame.iter().fold(DDC, |sum, b| sum ^ b));
    frame
}

fn valid(reply: &[u8]) -> bool {
    let n = reply.len();
    n > 3
        && reply[0] == DDC
        && usize::from(reply[1]) == 0x80 | (n - 3)
        && reply.iter().fold(0x50, |sum, b| sum ^ b) == 0
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Send a C3 subcommand and return a reply that two reads agree on. Each read starts the reply
/// again, so a bad one is read again without sending the command again.
fn c3(bus: &mut dyn Bus, data: &[u8]) -> Result<Vec<u8>, String> {
    let mut error = String::from("no good reply");
    for _ in 0..10 {
        if let Err(e) = bus.transfer(DDC, &frame(data), &mut []) {
            error = e;
            sleep(Duration::from_millis(100));
            continue;
        }
        sleep(Duration::from_millis(50));
        let mut last = None;
        for _ in 0..6 {
            let mut reply = vec![0; 23];
            match bus.transfer(DDC, &[], &mut reply) {
                Ok(()) if valid(&reply) && reply[2..4] == data[..2] => {
                    if last.as_ref() == Some(&reply) {
                        return Ok(reply);
                    }
                    last = Some(reply);
                }
                Ok(()) => {}
                Err(e) => error = e,
            }
            sleep(Duration::from_millis(20));
        }
    }
    Err(format!("{}: {error}", hex(data)))
}

fn row(bus: &mut dyn Bus, addr: u16) -> Result<[u8; 16], String> {
    let [hi, lo] = addr.to_be_bytes();
    let reply = c3(bus, &[0xC3, 0x72, hi, lo])?;
    if reply[20..22] != [hi, lo & 0xF0] {
        return Err(format!(
            "no recorder in this firmware, or {addr:04X} is not RAM"
        ));
    }
    Ok(reply[4..20].try_into().expect("16 bytes"))
}

fn ram(bus: &mut dyn Bus, from: u16, len: usize) -> Result<Vec<u8>, String> {
    let first = from & 0xFFF0;
    let mut bytes = Vec::new();
    for at in (first..from + len as u16).step_by(16) {
        bytes.extend(row(bus, at)?);
    }
    bytes.drain(..usize::from(from - first));
    bytes.truncate(len);
    Ok(bytes)
}

/// `events` 0 stops the recording.
fn record(bus: &mut dyn Bus, addr: u16, events: u8) -> Result<(), String> {
    let [hi, lo] = addr.to_be_bytes();
    let mask = if events == 0 { 0 } else { ALL_SOURCES };
    let reply = c3(bus, &[0xC3, 0x73, mask, events, hi, lo])?;
    match (reply[4], events) {
        (0xA5, 1..) | (0, 0) => Ok(()),
        (got, _) => Err(format!(
            "the monitor did not {} (state {got:02X})",
            if events == 0 {
                "stop"
            } else {
                "start: check <addr> and <events>"
            }
        )),
    }
}

/// One brightness read, the way any program does it.
fn probe(bus: &mut dyn Bus) -> String {
    if let Err(e) = bus.transfer(DDC, &frame(&[0x01, 0x10]), &mut []) {
        return format!("request failed: {e}");
    }
    sleep(Duration::from_millis(50));
    let mut reply = [0; 11];
    match bus.transfer(DDC, &[], &mut reply) {
        Ok(()) if valid(&reply) && reply[2] == 2 => format!("good    {}", hex(&reply)),
        Ok(()) => format!("broken  {}", hex(&reply)),
        Err(e) => format!("read failed: {e}"),
    }
}

fn describe(e: &[u8]) -> String {
    let source = match e[0] {
        0x01 => "port 1",
        0x02 => "port 2",
        0x04 => "port 3",
        0x08 => "aux",
        0x10 => "request",
        0x20 => "reply",
        _ => "?",
    };
    let what = match e[0] {
        0x01..=0x04 => format!(
            "ctl {:02X} status {:02X} mask {:02X} flags {:02X}",
            e[1], e[2], e[3], e[4]
        ),
        _ => hex(&e[1..5]),
    };
    format!("{source:<8}{what:<38} got {:>2} next {:>2}", e[5], e[6])
}

fn print_log(bus: &mut dyn Bus, addr: u16, events: u8) -> Result<(), String> {
    let left = ram(bus, LEFT, 1)?[0];
    let count = usize::from(events.saturating_sub(left));
    println!("{count} events; 'ticks' is since the line above, TH0 the place within a tick");
    let log = ram(bus, addr, count * ENTRY)?;
    let mut last = None;
    for (n, e) in log.as_chunks::<ENTRY>().0.iter().enumerate() {
        let ticks = e[7].wrapping_sub(last.unwrap_or(e[7]));
        last = Some(e[7]);
        println!("{n:>3}  +{ticks:<3} {:02X}  {}", e[8], describe(e));
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let i = args.iter().position(|a| a == "--bus").ok_or(USAGE)?;
    if i + 1 >= args.len() {
        return Err(USAGE.into());
    }
    let bus_name = args.remove(i + 1);
    args.remove(i);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let [conf, command, addr, ref rest @ ..] = args[..] else {
        return Err(USAGE.into());
    };
    let addr = u16::from_str_radix(addr, 16).map_err(|_| USAGE)?;
    let numbers = rest
        .iter()
        .map(|n| n.parse::<u16>().map_err(|_| USAGE))
        .collect::<Result<Vec<_>, _>>()?;
    let text = std::fs::read_to_string(conf).map_err(|e| format!("{conf}: {e}"))?;
    let dev = Device::parse(&text).map_err(|e| format!("{conf}: {e}"))?;

    #[cfg(windows)]
    let mut bus = nvapi::NvapiBus::open(&bus_name, dev.nvapi_speed_khz)?;
    #[cfg(target_os = "linux")]
    let mut bus = linux::LinuxBus::open(&bus_name)?;
    // C3 is a factory command: send it to nothing but the monitor it was read on.
    isp::check_monitor(&mut bus, &dev)?;

    let events = |n: u16| u8::try_from(n).map_err(|_| "at most 255 events".to_string());
    match (command, &numbers[..]) {
        ("peek", rows @ ([] | [_])) => {
            for n in 0..rows.first().copied().unwrap_or(1) {
                let at = (addr & 0xFFF0).saturating_add(n.saturating_mul(16));
                println!("{at:04X}  {}", hex(&row(&mut bus, at)?));
            }
            Ok(())
        }
        ("log", &[n]) => print_log(&mut bus, addr, events(n)?),
        ("run", &[n, ref probes @ ..]) if probes.len() < 2 => {
            let n = events(n)?;
            record(&mut bus, addr, n)?;
            for i in 0..probes.first().copied().unwrap_or(3) {
                sleep(Duration::from_millis(200));
                println!("probe {i}: {}", probe(&mut bus));
            }
            sleep(Duration::from_millis(200));
            record(&mut bus, addr, 0)?;
            print_log(&mut bus, addr, n)
        }
        _ => Err(USAGE.into()),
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
    fn frames_and_replies_are_the_ones_on_the_wire() {
        assert_eq!(frame(&[0x01, 0x10]), [0x51, 0x82, 0x01, 0x10, 0xAC]);
        // A brightness reply read from the monitor.
        let mut reply = [
            0x6E, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x32, 0xF2,
        ];
        assert!(valid(&reply));
        reply[9] ^= 1;
        assert!(!valid(&reply));
    }
}
