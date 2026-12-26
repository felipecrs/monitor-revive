//! The window: a joystick on the left, what is waiting and the log of every press on the right.

use crate::config::Button;
use crate::remote::{Press, Remote, SYSTEM, Status, clock};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Event, Frame, Key, Layout, Margin, PointerButton, Pos2,
    Rect, RichText, Sense, Shape, Stroke, Ui, Vec2, ViewportCommand, WidgetInfo,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

const GREEN: Color32 = Color32::from_rgb(92, 206, 134);
const AMBER: Color32 = Color32::from_rgb(242, 184, 75);
const RED: Color32 = Color32::from_rgb(240, 108, 108);
const BLUE: Color32 = Color32::from_rgb(88, 148, 255);
const DISC: Color32 = Color32::from_rgb(34, 37, 45);
const KEY: Color32 = Color32::from_rgb(54, 59, 71);
const KEY_HOVER: Color32 = Color32::from_rgb(72, 79, 96);
const CARD: Color32 = Color32::from_rgb(33, 35, 41);
/// How long a pressed button stays lit.
const LIT: Duration = Duration::from_millis(200);

pub struct App {
    remote: Arc<Remote>,
    log_file: String,
    lit: Option<(Button, Instant)>,
}

impl App {
    pub fn new(ctx: &egui::Context, remote: Arc<Remote>, log_file: String) -> App {
        ctx.set_theme(egui::Theme::Dark);
        ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = Vec2::new(8.0, 6.0);
            style.visuals.override_text_color = Some(Color32::from_rgb(222, 225, 232));
        });
        App {
            remote,
            log_file,
            lit: None,
        }
    }

    fn press(&mut self, button: Button) {
        self.remote
            .press(button.name(), self.remote.config.value(button));
        self.lit = Some((button, Instant::now()));
    }

    /// Arrows, Enter, Esc and q. A held key counts once.
    fn keys(&mut self, ctx: &egui::Context) {
        // no widget keeps the keyboard, or Enter and the arrows would also work that widget
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        for event in ctx.input(|i| i.events.clone()) {
            let Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            if modifiers.any() {
                continue;
            }
            match key {
                Key::ArrowUp => self.press(Button::Up),
                Key::ArrowDown => self.press(Button::Down),
                Key::ArrowLeft => self.press(Button::Left),
                Key::ArrowRight => self.press(Button::Right),
                Key::Enter => self.press(Button::Enter),
                Key::Escape | Key::Q => ctx.send_viewport_cmd(ViewportCommand::Close),
                _ => {}
            }
        }
    }

    fn joystick(&mut self, ui: &mut Ui) {
        let (area, _) = ui.allocate_exact_size(Vec2::splat(240.0), Sense::hover());
        let center = area.center();
        ui.painter().circle_filled(center, 118.0, DISC);
        let places = [
            (Button::Up, Vec2::new(0.0, -78.0)),
            (Button::Down, Vec2::new(0.0, 78.0)),
            (Button::Left, Vec2::new(-78.0, 0.0)),
            (Button::Right, Vec2::new(78.0, 0.0)),
            (Button::Enter, Vec2::ZERO),
        ];
        for (button, offset) in places {
            let at = center + offset;
            let radius = if button == Button::Enter { 38.0 } else { 33.0 };
            let response = ui.interact(
                Rect::from_center_size(at, Vec2::splat(radius * 2.0)),
                ui.scope_id().with(button.name()),
                Sense::click(),
            );
            let label = format!("Press {}", button.name());
            response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &label));
            let lit = self
                .lit
                .is_some_and(|(b, since)| b == button && since.elapsed() < LIT);
            let fill = if lit || response.is_pointer_button_down_on() {
                BLUE
            } else if response.hovered() {
                KEY_HOVER
            } else {
                KEY
            };
            ui.painter().circle_filled(at, radius, fill);
            if button == Button::Enter {
                ui.painter().text(
                    at,
                    egui::Align2::CENTER_CENTER,
                    "Enter",
                    egui::FontId::proportional(16.0),
                    Color32::WHITE,
                );
            } else {
                arrow(ui, at, offset.normalized());
            }
            // only the mouse: the keyboard is read in `keys`
            if response.clicked_by(PointerButton::Primary) {
                self.press(button);
            }
        }
    }

    fn side(&mut self, ui: &mut Ui, presses: &[Press]) {
        ui.add_space(4.0);
        ui.heading("Monitor remote");
        let config = &self.remote.config;
        ui.label(RichText::new(format!("{} · code 0x{:02X}", config.model, config.code)).weak());
        ui.add_space(6.0);
        let last = presses.iter().rev().find_map(|p| p.reads.last());
        let (colour, text) = match last {
            None => (Color32::GRAY, "not asked yet".to_string()),
            Some(read) => match &read.result {
                Ok((current, max)) => (
                    GREEN,
                    format!("answered {}, brightness {current}/{max}", clock(&read.at)),
                ),
                Err(_) => (RED, format!("no answer at {}", clock(&read.at))),
            },
        };
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, colour);
            ui.label(text);
        });
        ui.add_space(8.0);
        ui.vertical_centered(|ui| self.joystick(ui));
        ui.add_space(8.0);
        ui.label(RichText::new("Arrows and Enter press · Esc or q quits").weak());
        ui.label(
            RichText::new(format!(
                "“Sent” means {SYSTEM} accepted the write, not that the monitor got it."
            ))
            .color(AMBER),
        );
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.label(
                RichText::new(format!("Log file: {}", self.log_file))
                    .weak()
                    .small(),
            );
        });
    }

    fn waiting(&self, ui: &mut Ui, presses: &[Press]) {
        ui.label(RichText::new("WAITING").weak().small());
        ui.horizontal_wrapped(|ui| {
            let mut any = false;
            for (id, press) in presses.iter().enumerate() {
                let (colour, text) = match press.status {
                    Status::Asking => (
                        AMBER,
                        format!(
                            "#{} {} · asking, pressed {:.1} s ago",
                            id + 1,
                            press.label,
                            press.since.elapsed().as_secs_f32()
                        ),
                    ),
                    Status::Queued => (Color32::GRAY, format!("#{} {}", id + 1, press.label)),
                    _ => continue,
                };
                any = true;
                chip(ui, colour, &text);
            }
            if !any {
                ui.label(RichText::new("nothing").weak());
            }
        });
    }

    fn card(&self, ui: &mut Ui, id: usize, press: &Press) {
        let (colour, status) = match press.status {
            Status::Queued => (Color32::GRAY, "Queued"),
            Status::Asking => (AMBER, "Asking"),
            Status::Sent => (GREEN, "Sent"),
            Status::WriteFailed => (RED, "Write failed"),
            Status::NoAnswer => (RED, "No answer, not sent"),
        };
        let code = self.remote.config.code;
        Frame::new()
            .fill(CARD)
            .stroke(Stroke::new(1.0, colour.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(clock(&press.at)).monospace());
                    ui.label(RichText::new(press.label).strong().size(16.0));
                    ui.label(
                        RichText::new(format!("0x{code:02X} = 0x{:04X}", press.value))
                            .monospace()
                            .weak(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        chip(ui, colour, status);
                        ui.label(RichText::new(format!("#{}", id + 1)).weak());
                    });
                });
                let failed = press.reads.iter().filter(|r| r.result.is_err()).count();
                let reads = press.reads.len();
                let plural = if reads == 1 { "" } else { "s" };
                let mut summary = format!("{reads} read{plural}, {failed} failed");
                if let Some(write) = press.writes.iter().find(|w| w.value == press.value) {
                    let went = if write.result.is_ok() {
                        "sent"
                    } else {
                        "tried"
                    };
                    summary = format!(
                        "{went} at {} · {} ms after the press · {summary}",
                        clock(&write.at),
                        write.waited.as_millis()
                    );
                }
                if press.reads.is_empty() {
                    return;
                }
                egui::CollapsingHeader::new(RichText::new(summary).weak())
                    .id_salt(id)
                    .default_open(press.reads.len() <= 6)
                    .show(ui, |ui| details(ui, code, press));
            });
    }
}

/// The reads and writes of one press, in the order they happened.
fn details(ui: &mut Ui, code: u8, press: &Press) {
    let mut lines: Vec<_> = press
        .reads
        .iter()
        .map(|read| {
            let (colour, what) = match &read.result {
                Ok((current, max)) => (GREEN, format!("ok {current}/{max}")),
                Err(why) => (RED, format!("failed {why}")),
            };
            (&read.at, "read ", what, read.took, colour)
        })
        .chain(press.writes.iter().map(|write| {
            let unlock = if write.value == press.value {
                ""
            } else {
                " (unlock)"
            };
            let (colour, result) = match &write.result {
                Ok(()) => (BLUE, "sent".to_string()),
                Err(why) => (RED, format!("failed {why}")),
            };
            let what = format!("0x{code:02X} = 0x{:04X}{unlock} {result}", write.value);
            (&write.at, "write", what, write.took, colour)
        }))
        .collect();
    lines.sort_by_key(|line| line.0.timestamp());
    for (at, kind, what, took, colour) in lines {
        ui.label(
            RichText::new(format!(
                "{}  {kind}  {what}  · {} ms",
                clock(at),
                took.as_millis()
            ))
            .monospace()
            .color(colour),
        );
    }
}

/// A triangle pointing along `way`.
fn arrow(ui: &Ui, at: Pos2, way: Vec2) {
    let side = way.rot90();
    ui.painter().add(Shape::convex_polygon(
        vec![
            at + way * 11.0,
            at - way * 6.0 + side * 10.0,
            at - way * 6.0 - side * 10.0,
        ],
        Color32::WHITE,
        Stroke::NONE,
    ));
}

fn chip(ui: &mut Ui, colour: Color32, text: &str) {
    Frame::new()
        .fill(colour.gamma_multiply(0.18))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(text).color(colour)));
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.keys(&ctx);
        let presses = self.remote.presses();
        egui::Panel::left("joystick")
            .exact_size(280.0)
            .resizable(false)
            .show(ui, |ui| self.side(ui, &presses));
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(4.0);
            self.waiting(ui, &presses);
            ui.separator();
            ui.label(RichText::new("PRESSES, NEWEST FIRST").weak().small());
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    if presses.is_empty() {
                        ui.label(RichText::new("none yet").weak());
                    }
                    for (id, press) in presses.iter().enumerate().rev() {
                        self.card(ui, id, press);
                    }
                });
        });
        if presses
            .iter()
            .any(|p| matches!(p.status, Status::Queued | Status::Asking))
            || self.lit.is_some_and(|(_, since)| since.elapsed() < LIT)
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::remote::{Timing, Worker, fake};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::sync::Mutex;
    use std::sync::mpsc::{Receiver, channel};

    const CONF: &str = include_str!("../../../devices/samsung-lu28r550uql/remote.conf");

    fn harness() -> (Harness<'static, App>, Arc<Remote>, Receiver<usize>) {
        let (queue, waiting) = channel();
        let config = Config::parse(CONF).unwrap();
        let remote = Arc::new(Remote::new(config, Box::new(std::io::sink()), queue));
        let shared = remote.clone();
        let harness = Harness::builder()
            .with_size(Vec2::new(960.0, 640.0))
            .build_eframe(move |cc| App::new(&cc.egui_ctx, shared, "remote.log".into()));
        (harness, remote, waiting)
    }

    fn labels(remote: &Remote) -> Vec<&'static str> {
        remote.presses().iter().map(|p| p.label).collect()
    }

    #[test]
    fn keys_and_clicks_queue_presses_but_repeats_do_not() {
        let (mut harness, remote, _waiting) = harness();
        harness.step();
        harness.key_down(Key::ArrowDown);
        harness.step();
        // still held: egui marks this one as a repeat
        harness.key_down(Key::ArrowDown);
        harness.step();
        harness.key_up(Key::ArrowDown);
        harness.key_press(Key::Enter);
        harness.step();
        harness.get_by_label("Press Left").click();
        harness.step();
        harness.step();
        // Enter again after a click: it must press Enter only, not the button just clicked
        harness.key_press(Key::Enter);
        harness.step();
        assert_eq!(labels(&remote), ["Down", "Enter", "Left", "Enter"]);
    }

    /// Draws the window after some presses on a flaky fake monitor, to look at it.
    /// `cargo test picture -- --ignored`, with `PICTURE` set to a .png path.
    #[test]
    #[ignore = "writes a picture to look at"]
    fn picture() {
        let out = std::env::var("PICTURE").expect("set PICTURE to a .png path");
        let (mut harness, remote, waiting) = harness();
        let script = Arc::new(Mutex::new(fake::Script::default()));
        let timing = Timing {
            retry: Duration::from_millis(100),
            give_up: Duration::from_millis(900),
            settle: Duration::from_millis(100),
        };
        let mut worker = Worker::new(remote.clone(), fake::open(&script), timing, Box::new(|| {}));
        for (button, misses) in [("Down", 0), ("Up", 3), ("Right", 100), ("Enter", 2)] {
            script.lock().unwrap().misses = misses;
            let value = remote.config.value(
                Button::ALL
                    .into_iter()
                    .find(|b| b.name() == button)
                    .unwrap(),
            );
            remote.press(button, value);
            worker.send(waiting.recv().unwrap());
        }
        remote.press("Down", 0x2B02);
        remote.press("Down", 0x2B02);
        harness.step();
        harness.step();
        harness.render().unwrap().save(out).unwrap();
    }
}
