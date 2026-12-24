# Agent instructions

Tools and notes for reviving monitors. The layout is in [README.md](README.md). You work on real hardware that can be bricked, and often nobody is next to it.

## Safety

- No flashing until a recovery path for that monitor has been tested (ISP over DDC/CI, or an SPI programmer) and the user said yes in chat to that one flash.
- Reading over DDC/CI (VCP Get, capabilities) is fine. Ask before any write that could lose the picture: input source (`0x60`), power (`0xD6`), factory reset (`0x04`), vendor codes, and any command whose effect isn't known.
- Before a write, read the current value so it can be restored.
- While a fault is happening, ask before anything that could clear it (power-cycle, replug, driver restart): the fault is the evidence.
- The user is often away. Ask before any step that needs their eyes or hands, and keep working on what doesn't.
- Never wait blindly. Poll the state (the DDC probe, the monitor's arrival in Windows).
- Don't guess how the firmware works. Decompile it.

## Privacy

Treat this repository as public, history included. Never commit serial numbers (the EDID has one), MAC addresses, names of people, tokens, passwords, vendor files (firmware, manuals, dumps, Ghidra projects), or anything about the home a monitor is used in. Raw EDID dumps and Windows device instance paths stay out. In notes, cite firmware addresses and describe behaviour instead of pasting large decompiler output. The owner's name and email in commits and license notices are fine. Private notes go in `AGENTS.local.md` (gitignored).

No AI attribution in commits, pull requests, docs or code.

## Code and tools

- Use an existing tool first. What has to be built is cross-platform Rust (Windows and Linux).
- Install tools with [mise](https://mise.jdx.dev).
- A value that differs between monitors goes in the device's folder, not in the code.
- Firmware and other downloads are untrusted: run Python that reads them with `python -I`, from outside their folder.

## Devices and docs

- One folder per monitor. To add one, follow [README.md](README.md#add-a-device).
- What holds for any monitor goes in `docs/`; what is true of one goes in its folder.
- Write verified facts with the date and how you checked. Mark what you couldn't verify.
- A step that needed a person or cost a struggle gets a row in the device's `manual-steps.md`, and a tool command where one can do it.
- Mark a workaround for someone else's bug with a `TODO` and the issue's link.
