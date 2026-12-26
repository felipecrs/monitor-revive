//! The queue, the log and the rules for talking to the monitor, with no window and no hardware:
//! presses go out in order, every write follows an answered brightness read, and a press that gets
//! no answer in 5 s writes nothing. The timing is the same as `tools/remote.ps1`.

use crate::config::Config;
use jiff::ZonedDateTime;
use std::io;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// A failed request. `gone` means the handle is dead and the monitor must be opened again.
pub struct Fault {
    pub what: String,
    pub gone: bool,
}

/// One monitor. Nothing here can read the remote-key code: a read of it resets the menu.
pub trait Monitor {
    /// One brightness read, without retries: (current, maximum).
    fn brightness(&mut self) -> Result<(u32, u32), Fault>;
    fn write(&mut self, code: u8, value: u16) -> Result<(), Fault>;
}

/// Who takes the writes, for the screen and the log.
pub const SYSTEM: &str = if cfg!(windows) { "Windows" } else { "Linux" };

pub type Open = Box<dyn FnMut() -> Result<Box<dyn Monitor>, String> + Send>;

#[derive(Clone, Copy)]
pub struct Timing {
    pub retry: Duration,
    pub give_up: Duration,
    /// Pause between the answered read and the write.
    pub settle: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            retry: Duration::from_millis(100),
            give_up: Duration::from_secs(5),
            settle: Duration::from_millis(100),
        }
    }
}

#[derive(Clone)]
pub struct Read {
    pub at: ZonedDateTime,
    pub took: Duration,
    pub result: Result<(u32, u32), String>,
}

#[derive(Clone)]
pub struct Write {
    pub at: ZonedDateTime,
    pub value: u16,
    /// From the press to the start of this write.
    pub waited: Duration,
    pub took: Duration,
    /// `Ok` means [`SYSTEM`] accepted it, not that the monitor got it.
    pub result: Result<(), String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Queued,
    Asking,
    Sent,
    WriteFailed,
    NoAnswer,
}

#[derive(Clone)]
pub struct Press {
    /// The button, or `Unlock`.
    pub label: &'static str,
    pub value: u16,
    pub at: ZonedDateTime,
    pub since: Instant,
    pub reads: Vec<Read>,
    pub writes: Vec<Write>,
    pub status: Status,
}

/// What the window and the worker share.
pub struct Remote {
    pub config: Config,
    presses: Mutex<Vec<Press>>,
    log: Mutex<Box<dyn io::Write + Send>>,
    queue: Sender<usize>,
}

pub fn clock(at: &ZonedDateTime) -> String {
    at.strftime("%H:%M:%S%.3f").to_string()
}

impl Remote {
    pub fn new(config: Config, log: Box<dyn io::Write + Send>, queue: Sender<usize>) -> Remote {
        let remote = Remote {
            config,
            presses: Mutex::default(),
            log: Mutex::new(log),
            queue,
        };
        remote.log(
            &ZonedDateTime::now(),
            &format!(
                "started: model {}, code 0x{:02X}. 'sent' means {SYSTEM} accepted the write, not that the monitor got it",
                remote.config.model, remote.config.code
            ),
        );
        remote
    }

    /// Queues a press. `value` must come from the config.
    pub fn press(&self, label: &'static str, value: u16) {
        let at = ZonedDateTime::now();
        let mut presses = self.presses.lock().unwrap();
        let id = presses.len();
        presses.push(Press {
            label,
            value,
            at: at.clone(),
            since: Instant::now(),
            reads: Vec::new(),
            writes: Vec::new(),
            status: Status::Queued,
        });
        let waiting = presses
            .iter()
            .filter(|p| p.status == Status::Queued)
            .count();
        drop(presses);
        self.log(
            &at,
            &format!(
                "#{} pressed  {label} = 0x{value:04X}  (queued: {waiting})",
                id + 1
            ),
        );
        // the worker only goes away when the program does
        let _ = self.queue.send(id);
    }

    pub fn presses(&self) -> Vec<Press> {
        self.presses.lock().unwrap().clone()
    }

    /// Notes what never went out, for a log read after the window is closed.
    pub fn close(&self) {
        let now = ZonedDateTime::now();
        for (id, press) in self.presses().iter().enumerate() {
            if matches!(press.status, Status::Queued | Status::Asking) {
                self.log(
                    &now,
                    &format!("#{} not sent: {} (window closed)", id + 1, press.label),
                );
            }
        }
        self.log(&now, "closed");
    }

    fn update<T>(&self, id: usize, change: impl FnOnce(&mut Press) -> T) -> T {
        change(&mut self.presses.lock().unwrap()[id])
    }

    fn log(&self, at: &ZonedDateTime, line: &str) {
        let mut log = self.log.lock().unwrap();
        // a full disk must not stop the remote
        let _ = writeln!(log, "{}  {line}", at.strftime("%Y-%m-%d %H:%M:%S%.3f"));
        let _ = log.flush();
    }
}

/// Sends the queued presses, one at a time, in order.
pub struct Worker {
    remote: Arc<Remote>,
    open: Open,
    timing: Timing,
    changed: Box<dyn Fn() + Send>,
    monitor: Option<Box<dyn Monitor>>,
    unlocked: bool,
}

impl Worker {
    pub fn new(
        remote: Arc<Remote>,
        open: Open,
        timing: Timing,
        changed: Box<dyn Fn() + Send>,
    ) -> Worker {
        Worker {
            remote,
            open,
            timing,
            changed,
            monitor: None,
            unlocked: false,
        }
    }

    pub fn run(mut self, queue: Receiver<usize>) {
        for id in queue {
            self.send(id);
        }
    }

    pub(crate) fn send(&mut self, id: usize) {
        let wanted = self.remote.update(id, |press| {
            press.status = Status::Asking;
            press.value
        });
        (self.changed)();
        let status = loop {
            if !self.wait_for_answer(id) {
                break Status::NoAnswer;
            }
            thread::sleep(self.timing.settle);
            // A monitor opened just now is unlocked first, with its own answered read.
            let value = if self.unlocked {
                wanted
            } else {
                self.remote.config.unlock
            };
            if !self.write(id, value) {
                break Status::WriteFailed;
            }
            self.unlocked = true;
            if value == wanted {
                break Status::Sent;
            }
        };
        self.remote.update(id, |press| press.status = status);
        if status == Status::NoAnswer {
            let seconds = self.timing.give_up.as_secs_f32();
            self.remote.log(
                &ZonedDateTime::now(),
                &format!("#{} gave up: no answer in {seconds} s, not sent", id + 1),
            );
        }
        (self.changed)();
    }

    /// Asks for the brightness until it answers or the time is up.
    fn wait_for_answer(&mut self, id: usize) -> bool {
        let start = Instant::now();
        loop {
            if self.monitor.is_none() {
                match (self.open)() {
                    Ok(monitor) => {
                        self.monitor = Some(monitor);
                        self.unlocked = false;
                    }
                    Err(why) => self.read(id, ZonedDateTime::now(), Duration::ZERO, Err(why)),
                }
            }
            if let Some(monitor) = &mut self.monitor {
                let (at, asked) = (ZonedDateTime::now(), Instant::now());
                let answer = monitor.brightness();
                let took = asked.elapsed();
                match answer {
                    Ok(value) => {
                        self.read(id, at, took, Ok(value));
                        return true;
                    }
                    Err(fault) => {
                        if fault.gone {
                            self.monitor = None;
                        }
                        self.read(id, at, took, Err(fault.what));
                    }
                }
            }
            thread::sleep(self.timing.retry);
            if start.elapsed() >= self.timing.give_up {
                // open it afresh next time: a replugged monitor needs a new handle
                self.monitor = None;
                return false;
            }
        }
    }

    fn read(
        &self,
        id: usize,
        at: ZonedDateTime,
        took: Duration,
        result: Result<(u32, u32), String>,
    ) {
        let what = match &result {
            Ok((current, max)) => format!("ok {current}/{max}"),
            Err(why) => format!("failed {why}"),
        };
        self.remote.log(
            &at,
            &format!("#{} read     {what}  ({} ms)", id + 1, took.as_millis()),
        );
        self.remote
            .update(id, |press| press.reads.push(Read { at, took, result }));
        (self.changed)();
    }

    fn write(&mut self, id: usize, value: u16) -> bool {
        let code = self.remote.config.code;
        let Some(monitor) = &mut self.monitor else {
            return false;
        };
        let (at, started) = (ZonedDateTime::now(), Instant::now());
        let waited = self.remote.update(id, |press| press.since.elapsed());
        let answer = monitor.write(code, value);
        let took = started.elapsed();
        if matches!(&answer, Err(fault) if fault.gone) {
            self.monitor = None;
        }
        let result = answer.map_err(|fault| fault.what);
        let ok = result.is_ok();
        let what = match &result {
            Ok(()) => "sent".to_string(),
            Err(why) => format!("failed {why}"),
        };
        self.remote.log(
            &at,
            &format!(
                "#{} write    0x{code:02X} = 0x{value:04X} {what}  (waited {} ms, took {} ms)",
                id + 1,
                waited.as_millis(),
                took.as_millis()
            ),
        );
        self.remote.update(id, |press| {
            press.writes.push(Write {
                at,
                value,
                waited,
                took,
                result,
            })
        });
        (self.changed)();
        ok
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;

    /// What a fake monitor was asked, and how it should answer.
    #[derive(Default)]
    pub struct Script {
        /// `R` answered read, `r` failed read, or the value written.
        pub calls: Vec<String>,
        /// Reads that go unanswered before one is answered.
        pub misses: usize,
        /// The next read reports a dead handle.
        pub gone: bool,
        pub opened: usize,
    }

    pub struct Fake(Arc<Mutex<Script>>);

    impl Monitor for Fake {
        fn brightness(&mut self) -> Result<(u32, u32), Fault> {
            let mut script = self.0.lock().unwrap();
            let gone = std::mem::take(&mut script.gone);
            if gone || script.misses > 0 {
                script.misses = script.misses.saturating_sub(1);
                script.calls.push("r".into());
                return Err(Fault {
                    what: "0xC0262583 I2C error receiving data".into(),
                    gone,
                });
            }
            script.calls.push("R".into());
            Ok((50, 100))
        }

        fn write(&mut self, code: u8, value: u16) -> Result<(), Fault> {
            assert_eq!(code, 0xE7);
            self.0.lock().unwrap().calls.push(format!("{value:04X}"));
            Ok(())
        }
    }

    pub fn open(script: &Arc<Mutex<Script>>) -> Open {
        let script = script.clone();
        Box::new(move || {
            script.lock().unwrap().opened += 1;
            Ok(Box::new(Fake(script.clone())))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Button;
    use std::sync::mpsc::channel;

    const CONF: &str = include_str!("../../../devices/samsung-lu28r550uql/remote.conf");

    fn quick() -> Timing {
        Timing {
            retry: Duration::from_millis(1),
            give_up: Duration::from_millis(50),
            settle: Duration::ZERO,
        }
    }

    /// Queues the buttons, lets the worker finish them, and returns what happened.
    fn run(script: &Arc<Mutex<fake::Script>>, buttons: &[Button]) -> Vec<Press> {
        let (queue, waiting) = channel();
        let config = Config::parse(CONF).unwrap();
        let remote = Arc::new(Remote::new(config, Box::new(io::sink()), queue));
        let mut worker = Worker::new(remote.clone(), fake::open(script), quick(), Box::new(|| {}));
        for &button in buttons {
            remote.press(button.name(), remote.config.value(button));
        }
        for id in waiting.try_iter() {
            worker.send(id);
        }
        remote.presses()
    }

    fn calls(script: &Arc<Mutex<fake::Script>>) -> String {
        script.lock().unwrap().calls.join(" ")
    }

    #[test]
    fn sends_every_press_in_order_and_reads_before_each_write() {
        let script = Arc::new(Mutex::new(fake::Script {
            misses: 3,
            ..Default::default()
        }));
        let presses = run(&script, &[Button::Down, Button::Down, Button::Enter]);
        assert_eq!(calls(&script), "r r r R 0A01 R 2B02 R 2B02 R 2B05");
        assert!(presses.iter().all(|p| p.status == Status::Sent));
        assert_eq!(presses[0].reads.len(), 5);
        assert_eq!(presses[0].writes.len(), 2, "unlock, then the press");
    }

    #[test]
    fn writes_nothing_to_a_silent_monitor() {
        let script = Arc::new(Mutex::new(fake::Script {
            misses: 1000,
            ..Default::default()
        }));
        let presses = run(&script, &[Button::Up]);
        assert_eq!(presses[0].status, Status::NoAnswer);
        assert!(
            script.lock().unwrap().calls.iter().all(|c| c == "r"),
            "{}",
            calls(&script)
        );
    }

    #[test]
    fn a_dead_handle_is_reopened_and_unlocked_again() {
        let script = Arc::new(Mutex::new(fake::Script::default()));
        let (queue, waiting) = channel();
        let config = Config::parse(CONF).unwrap();
        let remote = Arc::new(Remote::new(config, Box::new(io::sink()), queue));
        let mut worker = Worker::new(
            remote.clone(),
            fake::open(&script),
            quick(),
            Box::new(|| {}),
        );
        remote.press("Up", 0x2B08);
        worker.send(waiting.recv().unwrap());
        script.lock().unwrap().gone = true;
        remote.press("Left", 0x2B04);
        worker.send(waiting.recv().unwrap());
        assert_eq!(calls(&script), "R 0A01 R 2B08 r R 0A01 R 2B04");
        assert_eq!(script.lock().unwrap().opened, 2);
    }
}
