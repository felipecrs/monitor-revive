//! Drive the recorder and test firmware (devices/samsung-lu28r550uql/patch-recorder.conf and
//! patch-test.conf) over DDC/CI.
//!
//! Both add subcommands to Samsung's factory command C3: 72 reads 16 bytes of RAM. The recorder has
//! 73, which starts and stops a log of what the DDC ports do. The test build has 74, which sets three
//! switches on the DisplayPort handler and starts and stops its log. Stock firmware answers all of
//! them with zeros.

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
  run <addr> <events> [probes] [mask]
                                log up to <events> events at <addr>, 9 bytes each, while reading
                                the brightness <probes> times (default 3), then print the log
  log <addr> <events>           stop, and print that log again
On the test build, a <setting> is in,data,one: wait <in> (0-255) as the DisplayPort interrupt
starts, wait <data> (0-255) before each byte, and one byte per interrupt if <one> is 1.
  set <setting>                 set the switches; 0,0,0 is the firmware as it boots
  trace <setting>               read the brightness once under <setting> and print the log of it;
                                --reuse if the log's memory holds an earlier one
  bench <rounds> [<setting>...] read 10 times under each setting, <rounds> times, and count what
                                came back, skipping a setting the monitor does not confirm;
                                without settings, count on any firmware
  writes <rounds> [<setting>...]
                                the same, but change the brightness a few points 10 times and count
                                how many changes arrived; it puts the brightness back at the end
trace, bench and writes set the switches to 0,0,0 when they end. If one is interrupted, run set 0,0,0, or
unplug the monitor's power. An interrupted writes also leaves the brightness a few points low.
<bus> is a display name such as \\\\.\\DISPLAY1 on Windows, /dev/i2c-N on Linux.
<addr> is hex, from A100, and must be memory that reads as zeros: --reuse takes it anyway, for
one that holds an earlier log. <mask> is hex, the sources to log: 01, 02, 04 the three ports, 08
AUX, 10 requests, 20 replies (default 3F, all). The other numbers are decimal.";

const DDC: u8 = 0x6E;
// As in patch-recorder.conf.
const ENTRY: usize = 9;
const ALL_SOURCES: u8 = 0x3F;
const WAITING: u8 = 0x5A;

/// The test build's switches: wait on entry, wait per byte, one byte per interrupt.
type Setting = [u8; 3];
const OFF: Setting = [0; 3];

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

/// Send a C3 subcommand and return a reply that `fresh` accepts and two reads agree on. Each read
/// starts the reply again, so a bad one is read again without sending the command again. A request
/// that got lost leaves the previous reply in place: `fresh` has to tell the two apart.
fn c3(bus: &mut dyn Bus, data: &[u8], fresh: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>, String> {
    let mut error = String::from("no good reply");
    for _ in 0..10 {
        if let Err(e) = bus.transfer(DDC, &frame(data), &mut []) {
            error = e;
            // The monitor can leave the bus unusable for more than a second.
            sleep(Duration::from_secs(1));
            continue;
        }
        sleep(Duration::from_millis(50));
        let mut last = None;
        for _ in 0..6 {
            let mut reply = vec![0; 23];
            match bus.transfer(DDC, &[], &mut reply) {
                Ok(()) if valid(&reply) && reply[2..4] == data[..2] && fresh(&reply) => {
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
    Err(format!(
        "{}: {error}. Is the recorder or test firmware on this monitor, and {data:02X?} right for it?",
        hex(data)
    ))
}

fn row(bus: &mut dyn Bus, addr: u16) -> Result<[u8; 16], String> {
    let [hi, lo] = addr.to_be_bytes();
    let reply = c3(bus, &[0xC3, 0x72, hi, lo], |r| r[20..22] == [hi, lo & 0xF0])?;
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

/// Start (`events` above 0) or stop the recording. Returns the events the monitor has room for.
fn record(bus: &mut dyn Bus, addr: u16, events: u8, mask: u8) -> Result<u8, String> {
    let [hi, lo] = addr.to_be_bytes();
    let (mask, state) = if events == 0 { (0, 0) } else { (mask, WAITING) };
    let data = [0xC3, 0x73, mask, events, hi, lo];
    let reply = c3(bus, &data, |r| r[6..10] == data[2..])?;
    if reply[4] != state {
        return Err(format!(
            "the monitor did not {} (state {:02X}): check <addr> and <events>",
            if events == 0 { "stop" } else { "start" },
            reply[4]
        ));
    }
    Ok(reply[5])
}

/// Stop, then print what was recorded at `addr` of the `events` asked for.
fn print_log(bus: &mut dyn Bus, addr: u16, events: u8) -> Result<(), String> {
    let left = record(bus, addr, 0, 0)?;
    let count = usize::from(events.saturating_sub(left));
    if count == 0 {
        println!("nothing recorded: no request reached the monitor after the start");
    }
    println!(
        "{count} events; '+' is ticks since the line above, then TH0, the place within a tick"
    );
    if count > 0 && left == 0 {
        println!("the log filled up: later events were dropped");
    }
    let log = ram(bus, addr, count * ENTRY)?;
    let mut last = None;
    for (n, e) in log.as_chunks::<ENTRY>().0.iter().enumerate() {
        let ticks = e[7].wrapping_sub(last.unwrap_or(e[7]));
        last = Some(e[7]);
        println!("{n:>3}  +{ticks:<3} {:02X}  {}", e[8], describe(e));
    }
    Ok(())
}

/// Get VCP `code`, the way any program does it: the reply, or why there is none.
fn get(bus: &mut dyn Bus, code: u8) -> Result<[u8; 11], String> {
    bus.transfer(DDC, &frame(&[0x01, code]), &mut [])
        .map_err(|e| format!("request failed: {e}"))?;
    sleep(Duration::from_millis(50));
    let mut reply = [0; 11];
    bus.transfer(DDC, &[], &mut reply)
        .map_err(|e| format!("read failed: {e}"))?;
    Ok(reply)
}

/// What `bench` counts, in the order `kind` numbers them. "stale" is the reply to the request
/// before: the monitor keeps it until the next one arrives.
const KINDS: [&str; 6] = ["good", "6E 6E 6E", "null", "stale", "other", "no read"];

fn kind(got: &Result<[u8; 11], String>, code: u8) -> usize {
    match got {
        Ok(r) if valid(r) && r[2] == 2 && r[4] == code => 0,
        Ok(r) if r[..3] == [DDC; 3] => 1,
        Ok(r) if r[..3] == [DDC, 0x80, 0xBE] => 2,
        Ok(r) if valid(r) && r[2] == 2 => 3,
        Ok(_) => 4,
        Err(_) => 5,
    }
}

/// One brightness read, in words.
fn probe(bus: &mut dyn Bus) -> String {
    let got = get(bus, 0x10);
    match &got {
        Ok(r) if kind(&got, 0x10) == 0 => format!("good    {}", hex(r)),
        Ok(r) => format!("broken  {}", hex(r)),
        Err(e) => e.clone(),
    }
}

/// Set the test build's switches. `log` is WAITING to start a new log, 0 to stop it. Returns the
/// bytes logged so far, where the log is and how long it can get.
fn switches(bus: &mut dyn Bus, set: Setting, log: u8) -> Result<(u8, u16, u8), String> {
    let data = [0xC3, 0x74, set[0], set[1], set[2], log];
    // Firmware without the switches answers zeros, which would pass for 0,0,0: the log's address
    // tells them apart.
    let reply = c3(bus, &data, |r| r[5..9] == data[2..] && r[9] != 0)?;
    let at = u16::from_be_bytes([reply[9], reply[10]]);
    Ok((reply[4], at, reply[11]))
}

/// Run `work`, then put the switches back, whether or not it failed.
fn then_off(
    bus: &mut dyn Bus,
    work: impl FnOnce(&mut dyn Bus) -> Result<(), String>,
) -> Result<(), String> {
    let done = work(bus);
    if let Err(e) = switches(bus, OFF, 0) {
        // Printed here: `work`'s own error must not hide it.
        eprintln!("The switches may still be on: unplug the monitor's power for 10 seconds.");
        return done.and(Err(e));
    }
    done
}

/// One brightness read under `set`, and what the DisplayPort handler did during it.
fn trace(bus: &mut dyn Bus, set: Setting, reuse: bool) -> Result<(), String> {
    // The monitor cannot tell whether something else uses the log's memory: look first.
    let (_, at, room) = switches(bus, OFF, 0)?;
    if !reuse && ram(bus, at, room.into())?.iter().any(|&b| b != 0) {
        return Err(format!(
            "{at:04X} is in use or holds an earlier log: add --reuse to take it anyway"
        ));
    }
    switches(bus, set, WAITING)?;
    sleep(Duration::from_millis(200));
    println!("{}", probe(bus));
    sleep(Duration::from_millis(200));
    // Stopped with the switches off, so that reading the log back does not depend on them.
    let (used, ..) = switches(bus, OFF, 0)?;
    println!(
        "in/out of an interrupt; 'next' byte of the reply to send, bytes 'got' of the request"
    );
    for (n, e) in ram(bus, at, used.into())?
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
    {
        println!(
            "{n:>2}  {:<3} flags {:02X} status {:02X}  next {:>2} got {:>2}",
            if e[2] & 0x80 == 0 { "in" } else { "out" },
            e[0],
            e[1],
            e[2] & 0x7F,
            e[3]
        );
    }
    println!("Entries after the reply's are of the command that stopped the log.");
    if used == room {
        println!("The log filled up: later events were dropped.");
    }
    println!(
        "Unplug the monitor's power for 10 seconds before using its menu: the log wrote to RAM."
    );
    Ok(())
}

/// Run `trial` 10 times under each setting, `rounds` times over, and count what it answers, as an
/// index into `names`. The settings take turns, in a different order each round, so that a change in
/// the bus falls on all. With no settings, nothing is set: the count is of whatever firmware is on
/// the monitor.
fn bench(
    bus: &mut dyn Bus,
    rounds: usize,
    settings: &[Setting],
    names: &[&str],
    mut trial: impl FnMut(&mut dyn Bus) -> usize,
) -> Result<(), String> {
    let runs = settings.len().max(1);
    let mut counts = vec![vec![0_u32; names.len()]; runs];
    let mut skipped = vec![0_u32; runs];
    let mut skipped_in_a_row = 0;
    let mut result = Ok(());
    'rounds: for round in 0..rounds {
        for i in 0..runs {
            let i = (i + round) % runs;
            if let Some(&set) = settings.get(i) {
                if let Err(e) = switches(bus, set, 0) {
                    // Which switches these tries would fall under is not known: leave them out.
                    // The bus drops out now and then under any of them.
                    eprintln!("{set:?} not confirmed: {e}");
                    skipped[i] += 1;
                    skipped_in_a_row += 1;
                    // six in a row: no answer for 10 s at least, a minute if the bus is held
                    if skipped_in_a_row == 6 {
                        result = Err(e);
                        break 'rounds;
                    }
                    continue;
                }
                skipped_in_a_row = 0;
            }
            for _ in 0..10 {
                counts[i][trial(bus)] += 1;
            }
        }
        eprintln!("round {} of {rounds}", round + 1);
    }
    // Printed even when a setting stopped DDC/CI half way.
    println!(
        "in,data,one  {}  skipped",
        names.iter().map(|k| format!("{k:>9}")).collect::<String>()
    );
    for (i, count) in counts.iter().enumerate() {
        let name = settings
            .get(i)
            .map_or("as it is".into(), |[i, d, o]| format!("{i},{d},{o}"));
        println!(
            "{name:<13}{}{:>9}",
            count.iter().map(|c| format!("{c:>9}")).collect::<String>(),
            skipped[i]
        );
    }
    result
}

/// `bench` on reads: brightness, contrast and firmware level in turn, so that a request that got
/// lost, or two in a row, reads as "stale".
fn reads(bus: &mut dyn Bus, rounds: usize, settings: &[Setting]) -> Result<(), String> {
    let mut codes = [0x10, 0x12, 0xC9].into_iter().cycle();
    bench(bus, rounds, settings, &KINDS, |bus| {
        let code = codes.next().expect("endless");
        sleep(Duration::from_millis(100));
        kind(&get(bus, code), code)
    })
}

/// What `writes` counts. "lost" was accepted on the wire and did not arrive; "unknown" is a change
/// no read could check; "refused" is one the bus reported as failed.
const WRITES: [&str; 4] = ["landed", "lost", "unknown", "refused"];

/// Set the brightness, then read until it shows, or often enough to say it does not.
fn write_once(bus: &mut dyn Bus, value: u8) -> usize {
    sleep(Duration::from_millis(100));
    if bus
        .transfer(DDC, &frame(&[0x03, 0x10, 0, value]), &mut [])
        .is_err()
    {
        return 3;
    }
    let mut others = 0;
    for _ in 0..20 {
        sleep(Duration::from_millis(100));
        let got = get(bus, 0x10);
        if kind(&got, 0x10) == 0 {
            if got.is_ok_and(|r| r[9] == value) {
                return 0;
            }
            others += 1;
        }
    }
    if others >= 3 { 1 } else { 2 }
}

/// The brightness now. A contrast read has to succeed right before, so that a brightness reply left
/// from earlier cannot pass for the current one.
fn brightness(bus: &mut dyn Bus) -> Result<u8, String> {
    for _ in 0..100 {
        sleep(Duration::from_millis(100));
        let flushed = kind(&get(bus, 0x12), 0x12) == 0;
        let got = get(bus, 0x10);
        if flushed && kind(&got, 0x10) == 0 {
            return got.map(|r| r[9]);
        }
    }
    Err("no good brightness read".into())
}

/// `bench` on brightness changes, a few points below the current value, which is put back at the end.
fn writes(bus: &mut dyn Bus, rounds: usize, settings: &[Setting]) -> Result<(), String> {
    let was = brightness(bus)?;
    println!("brightness is {was}");
    // Five values in turn, so that one left from an earlier change is not taken for this one.
    let mut values = (1..=5_u8)
        .map(|d| if was >= 5 { was - d } else { was + d })
        .cycle();
    let mut count = |bus: &mut dyn Bus| {
        bench(bus, rounds, settings, &WRITES, |bus| {
            write_once(bus, values.next().expect("endless"))
        })
    };
    let done = if settings.is_empty() {
        count(bus)
    } else {
        then_off(bus, count)
    };
    for _ in 0..10 {
        match write_once(bus, was) {
            0 => {
                println!("brightness put back to {was}");
                return done;
            }
            // refused: the bus can stay held for more than a second
            3 => sleep(Duration::from_secs(1)),
            _ => {}
        }
    }
    eprintln!("The brightness may not be back: it was {was}.");
    done
}

fn setting(text: &str) -> Result<Setting, String> {
    text.split(',')
        .map(|n| n.parse())
        .collect::<Result<Vec<u8>, _>>()
        .ok()
        .and_then(|n| Setting::try_from(n).ok())
        .filter(|s| s[2] <= 1)
        .ok_or_else(|| format!("{text}: a setting is in,data,one, as in 0,0,0"))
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

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.len();
    args.retain(|a| a != "--reuse");
    let reuse = args.len() != before;
    let i = args.iter().position(|a| a == "--bus").ok_or(USAGE)?;
    if i + 1 >= args.len() {
        return Err(USAGE.into());
    }
    let bus_name = args.remove(i + 1);
    args.remove(i);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let [conf, command, ref rest @ ..] = args[..] else {
        return Err(USAGE.into());
    };
    let text = std::fs::read_to_string(conf).map_err(|e| format!("{conf}: {e}"))?;
    let dev = Device::parse(&text).map_err(|e| format!("{conf}: {e}"))?;

    #[cfg(windows)]
    let mut bus = nvapi::NvapiBus::open(&bus_name, dev.nvapi_speed_khz)?;
    #[cfg(target_os = "linux")]
    let mut bus = linux::LinuxBus::open(&bus_name)?;
    // C3 is a factory command: send it to nothing but the monitor it was read on.
    isp::check_monitor(&mut bus, &dev)?;

    match (command, rest) {
        ("set", &[s]) => {
            let [i, d, o] = setting(s)?;
            switches(&mut bus, [i, d, o], 0)?;
            println!("switches: in {i}, data {d}, one {o}");
            return Ok(());
        }
        ("trace", &[s]) => {
            let s = setting(s)?;
            return then_off(&mut bus, |bus| trace(bus, s, reuse));
        }
        ("bench" | "writes", &[rounds, ref list @ ..]) => {
            let rounds = rounds.parse().map_err(|_| USAGE)?;
            let list = list
                .iter()
                .map(|s| setting(s))
                .collect::<Result<Vec<_>, _>>()?;
            if command == "writes" {
                return writes(&mut bus, rounds, &list);
            }
            if list.is_empty() {
                return reads(&mut bus, rounds, &list);
            }
            return then_off(&mut bus, |bus| reads(bus, rounds, &list));
        }
        _ => {}
    }

    let &[addr, ref rest @ ..] = rest else {
        return Err(USAGE.into());
    };
    let addr = u16::from_str_radix(addr, 16).map_err(|_| USAGE)?;
    // The last of `run`'s numbers is the mask, in hex.
    let numbers = rest
        .iter()
        .enumerate()
        .map(|(i, n)| u16::from_str_radix(n, if i == 2 { 16 } else { 10 }).map_err(|_| USAGE))
        .collect::<Result<Vec<_>, _>>()?;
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
        ("run", &[n, ref more @ ..]) if more.len() <= 2 => {
            let n = events(n)?;
            let probes = more.first().copied().unwrap_or(3);
            let mask = more.get(1).map_or(Ok(ALL_SOURCES), |&m| u8::try_from(m));
            let mask = mask.map_err(|_| USAGE)?;
            let size = usize::from(n) * ENTRY;
            if !(0xA100..0xAF00).contains(&addr) || usize::from(0xAF00 - addr) <= size {
                return Err(format!(
                    "{n} events need {size} bytes from A100, ending below AEFF"
                ));
            }
            // The monitor cannot tell whether something else uses the memory: look first.
            if !reuse && let Some(at) = ram(&mut bus, addr, size)?.iter().position(|&b| b != 0) {
                return Err(format!(
                    "{:04X} is in use or holds an earlier log: pick another address, or add --reuse",
                    usize::from(addr) + at
                ));
            }
            record(&mut bus, addr, n, mask)?;
            for i in 0..probes {
                sleep(Duration::from_millis(200));
                println!("probe {i}: {}", probe(&mut bus));
            }
            sleep(Duration::from_millis(200));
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

    /// The added commands, over memory that starts at A600.
    struct Monitor {
        ram: Vec<u8>,
        reply: [u8; 23],
        /// How many of the next requests never arrive.
        lose: u8,
        set: Setting,
        /// Stock firmware: the added subcommands answer zeros.
        stock: bool,
        /// A wait on entry that the test build does not confirm.
        refuse: Option<u8>,
        brightness: u8,
        drop_writes: bool,
        gets: u32,
    }

    impl Default for Monitor {
        fn default() -> Self {
            Monitor {
                ram: (0..64).collect(),
                reply: [0; 23],
                lose: 0,
                set: OFF,
                stock: false,
                refuse: None,
                brightness: 50,
                drop_writes: false,
                gets: 0,
            }
        }
    }

    impl Bus for Monitor {
        fn transfer(&mut self, _: u8, write: &[u8], read: &mut [u8]) -> Result<(), String> {
            if write.is_empty() {
                read.copy_from_slice(&self.reply[..read.len()]);
                return Ok(());
            }
            if self.lose > 0 {
                self.lose -= 1;
                return Ok(());
            }
            let data = &write[2..write.len() - 1];
            let mut reply = [0; 23];
            if data[0] == 0x03 {
                if !self.drop_writes {
                    self.brightness = data[3];
                }
                return Ok(());
            }
            if data[0] == 0x01 {
                self.gets += 1;
                reply[..10].copy_from_slice(&[
                    DDC,
                    0x88,
                    2,
                    0,
                    data[1],
                    0,
                    0,
                    0x64,
                    0,
                    self.brightness,
                ]);
                reply[10] = reply[..10].iter().fold(0x50, |sum, b| sum ^ b);
                self.reply = reply;
                return Ok(());
            }
            reply[..4].copy_from_slice(&[DDC, 0x94, data[0], data[1]]);
            if self.stock {
                // zeros
            } else if data[1] == 0x74 && Some(data[2]) != self.refuse {
                reply[4] = 8; // bytes logged
                reply[5..9].copy_from_slice(&data[2..6]);
                self.set.copy_from_slice(&data[2..5]);
                reply[9..12].copy_from_slice(&[0xA6, 0x00, 0x7C]);
            } else if data[1] == 0x72 {
                let at = usize::from(u16::from_be_bytes([data[2], data[3]]) & 0xFFF0) - 0xA600;
                reply[4..20].copy_from_slice(&self.ram[at..at + 16]);
                reply[20..22].copy_from_slice(&[data[2], data[3] & 0xF0]);
            } else {
                reply[4] = if data[3] == 0 { 0 } else { WAITING };
                reply[5] = 7;
                reply[6..10].copy_from_slice(&data[2..6]);
            }
            reply[22] = reply[..22].iter().fold(0x50, |sum, b| sum ^ b);
            self.reply = reply;
            Ok(())
        }
        fn start_stop(&mut self) -> Result<bool, String> {
            Ok(false)
        }
        fn address_chain(&mut self, _: &[u8]) -> Result<String, String> {
            unimplemented!()
        }
    }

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

    #[test]
    fn switches_are_confirmed_by_their_echo() {
        let mut bus = Monitor::default();
        assert_eq!(
            switches(&mut bus, [9, 8, 1], WAITING),
            Ok((8, 0xA600, 0x7C))
        );
        // The reply to that one is still there: it must not pass for the switches being off.
        bus.lose = 1;
        assert_eq!(switches(&mut bus, OFF, 0), Ok((8, 0xA600, 0x7C)));
        assert_eq!(bus.reply[5..9], [0, 0, 0, 0]);
        // Zeros from firmware without the switches are not a confirmation.
        bus.stock = true;
        assert!(switches(&mut bus, OFF, 0).is_err());
        // A lost request leaves the reply before it, to the other code.
        assert_eq!(kind(&get(&mut bus, 0x10), 0x10), 0);
        bus.lose = 1;
        assert_eq!(KINDS[kind(&get(&mut bus, 0x12), 0x12)], "stale");
    }

    #[test]
    fn outcomes_and_settings_are_told_apart() {
        let read = |bytes: [u8; 3]| {
            let mut reply = [0x6E; 11];
            reply[..3].copy_from_slice(&bytes);
            KINDS[kind(&Ok(reply), 0x10)]
        };
        let good = [
            0x6E, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x32, 0xF2,
        ];
        assert_eq!(kind(&Ok(good), 0x10), 0);
        assert_eq!(read([0x6E, 0x6E, 0x6E]), "6E 6E 6E");
        assert_eq!(read([0x6E, 0x80, 0xBE]), "null");
        assert_eq!(read([0x6E, 0x88, 0x02]), "other");
        assert_eq!(KINDS[kind(&Err("read failed".into()), 0x10)], "no read");
        assert_eq!(setting("200,0,1"), Ok([200, 0, 1]));
        for bad in ["0,0", "0,0,2", "256,0,0", "0,0,0,0", ""] {
            assert!(setting(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn bench_carries_on_past_a_setting_that_is_not_confirmed() {
        let mut bus = Monitor {
            refuse: Some(9),
            ..Monitor::default()
        };
        // more than six rounds that are not confirmed, never six in a row
        assert_eq!(reads(&mut bus, 7, &[[9, 0, 0], OFF]), Ok(()));
        // ten reads a round under the setting that was confirmed, none under the other
        assert_eq!(bus.gets, 70);
        // and it gives up when nothing is confirmed
        assert!(reads(&mut bus, 6, &[[9, 0, 0]]).is_err());
        assert_eq!(bus.gets, 70);
    }

    #[test]
    fn writes_puts_the_brightness_and_the_switches_back() {
        let mut bus = Monitor::default();
        assert_eq!(writes(&mut bus, 1, &[[9, 0, 0]]), Ok(()));
        assert_eq!((bus.brightness, bus.set), (50, OFF));
    }

    #[test]
    fn an_old_reply_is_not_taken_for_the_brightness() {
        let mut bus = Monitor {
            brightness: 30,
            ..Monitor::default()
        };
        assert_eq!(kind(&get(&mut bus, 0x10), 0x10), 0);
        bus.brightness = 50;
        // neither request of the first try arrives, so that reply is still there
        bus.lose = 2;
        assert_eq!(brightness(&mut bus), Ok(50));
    }

    #[test]
    fn a_change_counts_only_if_it_shows() {
        let mut bus = Monitor::default();
        assert_eq!(WRITES[write_once(&mut bus, 47)], "landed");
        assert_eq!(brightness(&mut bus), Ok(47));
        bus.drop_writes = true;
        assert_eq!(WRITES[write_once(&mut bus, 46)], "lost");
    }

    #[test]
    fn a_lost_request_is_sent_again() {
        let mut bus = Monitor::default();
        assert_eq!(row(&mut bus, 0xA600).unwrap()[..2], [0, 1]);
        // The reply to the row above is still there: it must not pass for the next row.
        bus.lose = 1;
        assert_eq!(ram(&mut bus, 0xA60F, 3).unwrap(), [15, 16, 17]);
        assert_eq!(record(&mut bus, 0xA600, 9, ALL_SOURCES).unwrap(), 7);
        bus.lose = 1;
        assert_eq!(record(&mut bus, 0xA600, 0, 0).unwrap(), 7);
        let entry = [0x04, 0x40, 0x80, 0xC0, 0x40, 2, 5, 9, 0xAB];
        assert_eq!(
            describe(&entry)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            "port 3 ctl 40 status 80 mask C0 flags 40 got 2 next 5"
        );
    }
}
