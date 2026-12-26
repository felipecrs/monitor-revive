# Samsung UR55 28" 4K (LU28R550UQLMZD, Brazil)

Over DisplayPort it stops answering DDC/CI after a while, so the PC can't change brightness, and its on-screen menu starts lagging. The menu is driven by its only button, a joystick, which seemed broken until the lag turned out to be part of the same fault.

## Monitor

- EDID `SAM1015`, name `LU28R55`, made week 16/2023. That is with the menu's DisplayPort version at 1.1; at 1.2 it reports `SAM1016` (2026-12-24).
- Ports: HDMI 1, HDMI 2, DisplayPort, SERVICE (USB, for updates), 19 V DC ([manual](https://downloadcenter.samsung.com/content/UM/202004/20200424093114575/BN46-01082A-Eng.pdf), p. 13).
- Tested from Windows 11, GeForce RTX 3060 Ti, driver 32.0.16.2147, over DisplayPort.
- **Until the evening of 2026-12-24 a KVM switch sat between the PC and this monitor**, unnoticed while measuring. Everything below went through it unless it says otherwise. The cable then went straight from the graphics card. On 2026-12-26 the owner said it goes through the KVM again (when it went back is not recorded), so the [test build's measurements](#what-the-test-build-measured) went through it.
- At about 01:57 on 2026-12-26 the owner moved it to another of the card's DisplayPort outputs, swapping with the second monitor (the one behind the KVM), to see whether the port matters. Brightness read three times right after. It hung there too, about 44 minutes after the move: `tools/ddc-watch.ps1`, reading brightness once a minute with the PC in use, saw two single unanswered reads and then three in a row. So the first output was not the cause. The menu lagged during that hang, so it is the kind [the patch](#the-patch) looks for.
- On 2026-12-26 [the patch](#the-patch) was flashed. Everything under Faults was measured before that, on Samsung's firmware. Since that evening it runs [the patch with a wait](#the-waits).

## Faults

### DDC/CI stops answering

Every VCP read fails with `0xC0262583` (error receiving data on the I2C bus) after about 60 ms, and writes change nothing, although Windows reports them as sent. A raw EDID read fails too. It does not recover by itself: one hang was still there after 25 minutes. The picture stays fine, and a second monitor on the same GPU keeps answering. The on-screen menu lags after each joystick press, and is quick again right after a replug (compared by the owner). Seen on 2026-12-24.

| Tried while hung | DDC/CI after |
| --- | --- |
| Turn off [Power Display](https://learn.microsoft.com/windows/powertoys/power-display) | still failing |
| Restart the graphics driver (Win+Ctrl+Shift+B) | still failing |
| Switch the screens off for 30 s and wake them (`tools/screens-off.ps1`) | still failing |
| Disable and re-enable this monitor's output (`DisplaySwitch.exe /external`, then `/extend`) | still failing |
| Replug the DisplayPort cable | working again (four times out of four) |
| Switch the input to HDMI and back with the joystick | working again (once) |
| Change the menu's DisplayPort version, 1.2 to 1.1 or back | working again (the owner, from earlier use; not timed or probed) |

No trigger has been found:

- After a reset it has started again in 22 seconds, in under a minute, after about 8 and 18 minutes, and after 21 to 44 minutes.
- It does not need Power Display, [OpenRGB](https://openrgb.org) (closed for the 22-second case), the screens switching off or PC sleep. `tools/ddc-watch.ps1` saw it start with the PC in use.
- A full `tools/ddc-probe.ps1` run (reads and a capability request) came right before a hang twice, and caused none once.
- The KVM is not needed: with it out of this monitor's path, it hung about 5 minutes after the last reconnect, while a probe with no pause between requests was running, and the EDID read failed the same way. The cables were rearranged at the same time, and which one went where is not certain.
- The owner has seen it with the menu's DisplayPort version at 1.1 and at 1.2.
- Every hang recorded here was over DisplayPort. A computer on HDMI has not been tried (2026-12-26).
- With no DDC/CI requests at all, it did not hang in 3 hours (2026-12-25): 1069 raw EDID reads, one every 10 s from a reconnect, screens held on, no monitor app running, and a brightness read worked at the end. 15 EDID reads (1.4%) failed, never more than two in a row. That is over four times the longest wait for a hang so far. [System Bridge](https://github.com/timmo001/system-bridge), which reads both monitors' brightness and power state every 60 s, was probably running (noticed 2026-12-26), so this run likely did have DDC/CI requests.
- Hung again the same day, directly connected: brightness reads worked at 07:30, the screens then turned off on idle until 12:20, and it was hung at 12:37. When in between it hung, and what was asking over DDC/CI, is not known. While hung, 5 of 5 raw EDID reads failed, and the same read on a second monitor worked. Windows had not seen it reconnect.
- The comparison run did not hang either (2026-12-25, 90 minutes, started under 2 minutes after a replug and one Enter press over `0xE7`): the same EDID reads plus one brightness read a minute, each tried up to 5 times. So the 3-hour run does not show that DDC/CI requests set the hang off. The brightness reads did come with more failures: 10 of 90 went unanswered, never more than two in a row, and 9 of those 10 had a failed EDID read within about 10 s. 23 of 535 EDID reads (4.3%) failed. It is one run of each.

Even when it works, some requests fail, with the KVM or without (the comparison run above was without). Measured through the KVM only: with no pause between requests, every second read failed at once with `0xC0262582`. With 50 ms pauses most reads pass, but some still fail (`0xC0262583`, `0xC0262589`, checksum `0xC026258B`), so a tool has to retry. Two reads about 6 s apart, each retried, have both failed on a monitor that then recovered by itself.

After the flash (2026-12-26), single brightness reads 250 ms apart failed 30 times out of 60 with `tools/remote.ps1` open and 31 out of 60 with it closed for 40 s, up to 10 in a row, with `0xC0262583` and `0xC0262589`. The monitor had not reconnected since the flash, and a watcher reading once a minute, with retries, had seen none unanswered. The owner had to press the remote several times before a press took, and says it was this bad before the flash, which they are sure did not cause it. No count made the same way exists from before. Whether writes are lost as often is not known: the remote cannot read its code back.

Counted again on 2026-12-26 about 04:00, from Windows over DisplayPort through NVAPI, on Samsung's handler (the flashed patch leaves it alone):

- With System Bridge stopped, 166 of 320 brightness reads failed, in no regular rhythm. It is not the cause of the misses.
- Waiting longer before reading the reply does not help: after 40, 60, 100, 200 and 400 ms, 13, 14, 13, 17 and 11 of 40 were good. NVAPI's speed setting changed nothing.
- A second monitor on the same GPU, same tool: 240 of 240 good.
- Of 300 reads 50 ms apart, 90 were good, 168 were read errors and 1 a request error. The other 41 came back broken, each in one of three ways: `51 FF FF` (18, only the first byte of the request), `6E 6E 6E` (15, only the first byte of the reply), or `6E 80 BE` repeating (8, the null message). None stopped midway.

**The transfer right after a request is the one that stalls** (2026-12-26, NVAPI over DisplayPort, on the patched handler described [below](#the-ddc-handler-fix), which damages replies, so only errors and timing count here):

- Reads with no request before them: 0 of 100 failed, at 0.5 ms each (3 or 11 bytes).
- A read 50 ms after a request: 25 and 32 of 50 failed, typically after 6.5 ms. Requests themselves never failed.
- Even an EDID read right after a request failed 16 of 50 times. The DDC/CI handler has no part in EDID reads, so the port, or what carries AUX to it, is left holding the bus.
- A second monitor, same test: no failures, 0.7 ms.

Samsung's handler gave the same share of read errors (56%, above). Why the bus is held is not known. The older NT68F62 holds the clock while a received byte goes unread; whether that is what happens here would take seeing the port from inside.

### What works over DDC/CI

| Code | What | Tried (2026-12-24) |
| --- | --- | --- |
| `0x10` brightness | read and write | set 50 to 15, the screen visibly dimmed, set back to 50 |
| `0x12` contrast, `0x62` volume | read | 50 of 100 |
| `0x60` input | read | `0x0F` (DisplayPort), a value the capability string doesn't list |
| `0xC9` firmware level | read | `0x220` |
| `0xD6` power | read | `0x01` (on) |

`pwsh -File tools/remote.ps1` puts the joystick on the keyboard: arrows and Enter drive the on-screen menu, Esc or q quits. It writes the values in [`remote.psd1`](remote.psd1) to the firmware's remote-key code, `0xE7`. All five keys, Enter and the four directions, work on the monitor (2026-12-25, as the owner saw). Holding a key is untried. Each press is preceded by a brightness read, which a working monitor often leaves unanswered, so the remote asks about every 100 ms for up to 5 s and sends the press at the first answer. Presses made meanwhile wait their turn and are sent in order. So a held key replays its repeats after it is let go, and Esc or q quits only when the presses before it are done. Picking another input in the menu moves the picture away, and the remote may not reach the monitor from there.

`tools/monitor-remote` is the same joystick in a window, with a log of every press ([eframe](https://docs.rs/eframe/0.38.1)):

```powershell
cargo run --release --manifest-path tools/monitor-remote/Cargo.toml -- devices/samsung-lu28r550uql/remote.conf
```

Click the joystick or use the arrows and Enter. Esc or q quits at once, unlike `remote.ps1`; presses not yet sent are dropped and noted in the log. It writes only the values in [`remote.conf`](remote.conf), reads brightness before every write, gives up after 5 s and sends queued presses in order. A held key counts once. It unlocks the remote-key code at start and again whenever it has to reopen the monitor. Each press is shown with the time the window got it, each read with its error code, and when the write went out. The same lines are appended to `remote.log` next to the conf file (not committed). "Sent" means Windows accepted the write, not that the monitor got it. Tried only against a fake monitor (2026-12-26), so `tools/remote.ps1` stays until it has been used on the real one. The Linux side passes its tests and has not been tried on a monitor.

In a video of `tools/remote.ps1` that the owner took on 2026-12-26, the first Down printed "sent" and the menu did not move until the next Down, 4 s later; "no answer yet" came up several times; and with "Menu" highlighted in the Function Key Guide, more Up presses did not open it. The [manual](https://downloadcenter.samsung.com/content/UM/202004/20200424093114575/BN46-01082A-Eng.pdf) says to press the direction again (p. 9) and that pressing Enter applies the selected item (p. 10). So a write that Windows accepts seems able to get lost, and whether a remote-key Up counts like the joystick's in the guide is not known.

### Slow to show a picture again

While DDC/CI was hung, this monitor also stayed black long after the second one, after a graphics driver restart, after the screens were switched off and on, and after its output was disabled and re-enabled. When it was working, the same off and on brought both back together (2026-12-24, not timed).

## Firmware

[`M-R5528UGDA-1007.1`](https://org.downloadcenter.samsung.com/downloadfile/ContentsFile.aspx?CDSite=UNI_BR&OriginYN=N&ModelType=N&ModelName=U28R550UQL&CttFileID=9082692&CDCttType=FM&VPath=FM%2F202303%2F20230316131018836%2FM-R5528UGDA-1007.1.zip), released 2023. Keep it in `vendor/`.

| File | Size | sha256 |
| --- | --- | --- |
| `M-R5528UGDA-1007.1.zip` | 749720 | `9a260179c4df7a7dc59aff9fa6bcc4b8b285b038bb2ec165052fe4ef265429d2` |
| `M-R5528UGDA-1007.1[3978].Bin` | 2097152 | `6a47389a2baa5e1f52dd312332f34bde76ce414f7fc23ea6acabb7f622f85952` |

Checked on 2026-12-24:

- The 16-bit sum of all bytes is `0x3978`, the number in the file name. The updater checks it (see [Updating it](#updating-it)).
- Not encrypted or compressed (highest entropy of any 64 KiB block: 7.04).
- 8051 code. All 32 blocks of 64 KiB start with the reset vector `02 01 1F`, and some strings repeat in every block, which suggests banked code with a common area.

| Offset | Text |
| --- | --- |
| `0x535B` (every block) | updater messages (`NO USB`, `version mismatch`) |
| `0x561B` (every block) | `NT68402 V1.0` |
| `0x3580A` | `Input key mismatch` |
| `0x35A3B`, `0x35B72` | DDC/CI capability strings, `model(FALCON)` |
| `0x78401` | `NT68390 CoP Test program` |
| `0xD5F90` | `Novatek`, then `UR55-28` and `M-R5528UGDA-1007.1` |
| `0xEC94D`, `0x115902` | a command-line debug menu |

The first capability string:

```
cmds(01 02 03 07 0C 4E F3 E3)
vcp(02 04 05 06 08 0B 0C 0E 10 12 14(01 04 05 06 07 08 0A 0B) 16 18 1A 1E 20 30 3E 6C 6E 70 AC AE B6 C0 C6 C8 C9 CA CC(00 02 03 04 05 08 09 0A 0D) D6(01 04) DC(00 01 02 03 04) DF 60(01 03) 62 8D FF)
```

So brightness (`10`), contrast (`12`), colour, input (`60`), volume (`62`), power (`D6`) and factory reset (`04`) are advertised. The running monitor returns the second string (`0x35B72`).

### Code layout

Addresses are `bank:offset`, a bank being 64 KiB of the file. Read from the [Ghidra](https://github.com/NationalSecurityAgency/ghidra) output on 2026-12-24, none of it tested on the monitor.

- [Keil code banking](https://www.keil.com/support/docs/1059.htm): P1 bits 0 to 4 select the bank. The 32 switch routines start at `0x325E`, and 1088 stubs (`MOV DPTR,#target; LJMP switch`) make the calls between banks.
- Keil's `switch` helper is at `0xFC48`.
- Decompile it all with `tools/ghidra/decompile.ps1` (about a minute, Ghidra and Java 21 from [mise](https://mise.jdx.dev)). In the C, a call shown as `func_0x1234` from a bank is that bank's `1234` unless the address is in the common area.

```powershell
pwsh -File tools/ghidra/decompile.ps1 -Firmware 'devices/samsung-lu28r550uql/vendor/M-R5528UGDA-1007.1[3978].Bin'
```

### DDC/CI in the firmware

- Six identical I2C slave port handlers in the two external interrupt routines, both level-triggered: nothing that runs sets `TCON.0` or `TCON.2` (the one `SETB TCON.0`, at `07:7602`, has no caller). Flag registers: XDATA `0xF03C`, `0xF044`, `0xF08C`, `0xF094`, `0xF09E`, `0xF0BB`. The setup code enables three of them, matching the three inputs. DisplayPort is port 3 ([seen by the recorder](#what-the-recorder-showed); `CODE:1000`, registers `0xF091` to `0xF098`).
- A request is received into XDATA `0xACF5` and the reply sent from `0xACA5`. The main loop waits for it, with a 1 s timeout, at `bank03:AAD3`.
- The dispatcher at `bank03:A2BB` handles `01` (get), `03` (set), `07` (timing), `0C` (save), `F3` (capabilities) and the vendor commands `C3`, `C4`, `CB`, `CC`.
- `4E` is in the capability string but not in that dispatcher, which ignores it.
- The interrupt alone answers reads, and no power, menu or input flag was found that would make them fail on the bus.
- The cause of the hang is not found. Candidates, none proven: the hardware that carries DisplayPort AUX to I2C getting stuck; port 3 wedging in the middle of a write; the port's interrupt mask (`0xF093`) never being restored.
- The request-pending flag (`2Ah.4`) stays set after the 1 s timeout (`bank03:AB07`), and the main loop then waits 1 s for it twice on each pass, which would explain the menu lag. The flag alone does not explain the failing requests: the interrupt answers reads without looking at it, and any complete write would clear it.
- A second search for the cause found no path in the code that explains every symptom. Its best reading, not proven, is that the AUX to I2C hardware stops partway through a write and leaves port 3 waiting. That search came before the 3-hour run above.
- Input switching was traced (`bank05:CAC2`) and found to write none of the port's registers, so what it resets is not known.
- The menu's DisplayPort reset (`bank02:85EE`, below) never writes port 3's enable, flag or interrupt mask registers (`0xF098`, `0xF095`, `0xF093`). It switches other ports off and on, not this one (static and emulated, 2026-12-26).

### A lead on the cause (ruled out)

**Flashing the fix built on this showed it is wrong** ([the result](#the-ddc-handler-fix), 2026-12-26). The part about the registers stands.

Of the 41 broken replies counted on 2026-12-26, 33 stopped right after the first byte, one way or the other; the other 8 were the whole null message ([the counts](#ddcci-stops-answering)). The port handler was read again with that in mind (static and emulated, 2026-12-26). Addresses are the DisplayPort one's (port 3, [seen by the recorder](#what-the-recorder-showed)); the other five are the same code.

| Register | Use in the handler | Bits, matched to the older [NT68F62 datasheet](https://www.qdatasheet.com/pdf-html/55891/Novatek/41page/NT68F62.html) |
| --- | --- | --- |
| `F093` | which flags interrupt: `F8` when the port is switched on, `C0` once a read starts, `A0` once a write starts | |
| `F094` | flags | 7 address, 6 send the next byte, 5 byte received, 4 no ACK, 3 STOP |
| `F095` | write 1 to clear | |
| `F096`, `F097` | byte to send, byte received | |

What the code shows:

- From the first transfer on, no-ACK and STOP do not interrupt, so a transfer's STOP flag is still set when the next one starts.
- So the handler's last step, `F095 = FF` on no-ACK or STOP (`00:137A`, `00:1387`), runs in the first interrupt of nearly every transfer, right after byte 1. It clears the send and receive flags too, served or not.
- The byte loops clear a flag after touching the data register (`00:130F` then `00:1313`, `00:1326` then `00:132A`, `00:1343` then `00:1357`).
- The first byte of a read does it the other way round (`00:12C4` then `00:12D1`). Replies start with the right byte.

Inferred, not proven:

- The `FF` clear is what stops a transfer after byte 1. It is the one step that runs only in that first interrupt, while the loops' order would also stop transfers midway, and none did. It can only wipe a flag raised within about 10 instructions of the handler touching the data register, and a byte takes about 90 µs at 100 kHz, so the chip would have to ask for the next byte as the current one starts, or the handler run late. Neither the CPU speed nor the bus rate is measured.
- A flag is raised once, when a byte moves. The NT68F62 datasheet says so for that older chip.
- A lost flag leaves the port silent or holding the clock, and the bridge from AUX to I2C turns that into the repeated or `FF` bytes seen.
- Port 3 is DisplayPort. [Confirmed](#what-the-recorder-showed) later.

Nothing found in the firmware would free the port on a replug, an input switch or a DisplayPort version change. The menu lag needs the receiving side to stick, since only a write sets `2Ah.4`. The handler is the same on HDMI, where the byte timing is the computer's own, so a computer on HDMI is a test that needs no flash (not tried).

### The patch

**Flashed on 2026-12-26; whether it clears a hang is not known yet.** No way back has been tested. Replugging, switching inputs and changing the menu's DisplayPort version all clear the hang, so the firmware should be able to do one of those by itself. The menu item "DisplayPort Ver." runs `bank02:85EE`, which drops hot-plug and reruns the DisplayPort setup, but leaves port 3 alone.

The patch waits for 10 timeouts in a row at `bank03:AB07` on port 3, with the receiver on and the monitor not in standby. Then it:

1. switches port 3 off (`bank06:5E5C`),
2. runs `bank02:85EE`,
3. switches port 3 back on (`bank06:581B`, which also clears the port's flags and restores its interrupt mask).

It does not do this again until a DisplayPort request completes. HDMI never triggers it.

Before the reset, the version item can also change the picture state (`bank13:0714` to `072A`, only under some conditions). The patch leaves those steps out: the item at `bank13:0925` runs the same reset without them, and `bank04:873B` can reach the DDC wait that the patch runs inside (from the call graph).

The bytes are in [`patch-dp-reset.conf`](patch-dp-reset.conf). [`tools/fw-patch`](../../tools/fw-patch/src/main.rs) applies them to the stock file in `vendor/`, checks the old bytes and both sums, and writes `vendor/patched-dp-reset.bin`, a name the updater does not accept (run on 2026-12-26):

```powershell
cargo run --release --manifest-path tools/fw-patch/Cargo.toml -- devices/samsung-lu28r550uql/patch-dp-reset.conf
```

To make the reset come after about 1 s instead of about 10 s, the timeout could be cut from 1000 to 100 (file offset `0x3AAE2`, `E8 FC E4` to `64 E4 FC`). Those bytes are checked, but the longest real request is not measured, so it is not part of the patch.

The 16-bit sum becomes `0x0EC3`, before any version change. Checked against the stock file and emulated (2026-12-26), with the part that loads the EDID left out. Unknown:

- Whether this clears the hang. That changing the version does is the owner's report, not probed. To check without flashing, probe while hung, change the version, and probe again.
- Whether switching port 3 off releases a held clock. That is chip behaviour, and no datasheet was found.
- Whether port 3 is DisplayPort. If not, the patch never runs when it should.
- How often a hang leaves a write half done, the kind that makes the menu lag. The patch sees no other kind.
- Whether XDATA `0xAFF8`, used to count, is really free.
- How long the screen stays black, and how Windows takes it.

The new code runs only after DDC/CI traffic, not at boot. So a logic bug in it should stay silent with the video cables unplugged, leaving the menu and the USB update to undo it. The update question does appear with the video cable unplugged (step 1 under [Before any flash](#before-any-flash)); whether the stick is read then is untried.

A raw EDID read (address `0xA0`, the `edid` stage of `tools/flash-read`) works while the monitor is healthy and fails while it is hung (2026-12-24), so more than the DDC/CI handler is down. The EDID is served by the DDC slave hardware from its own SRAM, not by the DisplayPort receiver (static reading: `19:70CB` loads it; registers `F087`, `F088`). Whether the stuck part is that hardware or what carries AUX to it is still open.

### The DDC handler fix

**Do not flash it: reads are far worse than with Samsung's handler** (flashed 2026-12-26). The update went through and the picture came back, and then:

- 0 of 300 brightness reads were good, against 93 of 300 minutes earlier. Contrast, input, firmware level and power failed 30 tries each.
- Over NVAPI, 80 raw requests: the replies that used to be good arrived with bytes missing (`6E 88 02 00 00 00 00 32 F2` for `6E 88 02 00 10 00 00 64 00 32 F2`) or as a null message.
- Read errors (56%), only `51` (6%) and only `6E` (6%) came at about the rates Samsung's code gave (56%, 6%, 5%, 300 requests). So the `FF` clear is not what causes them.

The missing bytes say that the chip asks for the next byte again when its flag is cleared before the data register is written, so the next pass writes over a byte not yet sent (inferred from the bytes). Samsung's order, data first, is the right one. A build with only the `1F` change was not flashed: with flags behaving like this, the emulation gives it the same results as Samsung's code.

[`patch-ddc.conf`](patch-ddc.conf) changes all six handlers in all 32 banks, and keeps the DisplayPort reset above as a fallback:

1. Each byte loop clears its flag first and then touches the data register. Same instructions, new order.
2. The clear on no-ACK or STOP writes `1F` instead of `FF`, so the address, send and receive flags survive it.

```powershell
cargo run --release --manifest-path tools/fw-patch/Cargo.toml -- devices/samsung-lu28r550uql/patch-ddc.conf
```

It writes `vendor/patched-ddc.bin`, 16-bit sum `0xBEC3`. On the stick the name is `M-R5528UGDA-0000.0[BEC3].bin`.

Emulated (2026-12-26): each handler on a model of its registers, with the next byte's flag raised at every instruction boundary, then the interrupt served until the transfer ends. Wrong transfers in the DisplayPort handler (the other five differ by one at most). The counts depend on the model; what matters is which are zero.

| Case | Samsung's | only `1F` | only the new order | both |
| --- | --- | --- | --- | --- |
| read, first interrupt | 10 | 0 | 10 | 0 |
| write, first interrupt | 7 | 0 | 7 | 0 |
| write, handler a byte late | 50 | 43 | 7 | 0 |
| read, a later byte | 28 | 28 | 0 | 0 |
| write, a later byte | 27 | 27 | 0 | 0 |

The first three rows fail the way the reads did: only `6E` sent, nothing or only `51` received. In emulation, the request cut after `51` needs both changes.

Before the flash, two things about the chip could not be read out of the code:

- Clearing a flag must not release the clock before the data register is touched. The datasheet ties the release to the data register. The first byte of a read clears flag 6 only 3 instructions before it writes, and gets the right byte; the new loops leave 8 to 10, so this is weak evidence.
- A flag must be raised once per byte. If it instead stays set for as long as its register is empty or full, the new order garbles every transfer (emulated: a read gets `88 00 00 64 32 6E 02 10 00 00 F2`). Only the older chip's datasheet says it is raised once.

The `1F` change has no such risk: emulated under both behaviours, it is never worse than Samsung's code.

The second one is what failed. After any flash here, count 300 brightness reads 50 ms apart and compare with the same count just before.

The way back is the USB update with a file that has neither change: `patched-dp-reset.bin` as `M-R5528UGDA-0000.0[0EC3].bin`, or Samsung's as `M-R5528UGDA-0000.0[3978].bin`. The changed code runs only when a DDC port flags I2C traffic (static). The EDID is served by hardware.

- Safest: leave the video cable in and stop everything that sends DDC/CI (System Bridge, `tools/remote.ps1`, `tools/monitor-remote`, Power Display). There is a picture, and the changed code should not run.
- With every video cable unplugged it does not run either, but whether a stick is read with no signal is untried. The update question does appear then.
- Switching to HDMI does not help here: HDMI runs the changed handler too.
- A power cut during any update can still leave a one-chip board dead.

### The recorder

Built, emulated, then flashed by USB (2026-12-26); [what it showed](#what-the-recorder-showed) is below. It is there to show what the monitor does between a request and the next transfer, which is the one that [stalls](#ddcci-stops-answering), and which port is DisplayPort.

[`patch-recorder.conf`](patch-recorder.conf) is [the patch](#the-patch) plus a logger. [`tools/fw-patch`](../../tools/fw-patch/src/main.rs) writes `vendor/patched-recorder.bin`, 16-bit sum `0x9555`; on the stick it is `M-R5528UGDA-0000.0[9555].bin`.

It is off after every power-up. While off or waiting, the three enabled port handlers and the AUX handlers write the same bytes and leave the same registers as stock (emulated). Once started, it waits for the first request that is not the factory command `C3`, so the start command's traffic stays out. The stop command's is recorded, at the end. Each event then takes 9 bytes: the source, four bytes, bytes received so far, next byte to send, the low byte of the timer interrupt's tick counter (IRAM `47h`), and `TH0`.

| Source | Hooked at | The four bytes |
| --- | --- | --- |
| ports 1, 2, 3 | `00:11C9`, `00:210E`, `00:12B0` | control, status, mask, flags, as the handler starts |
| DisplayPort AUX | `00:10D8`, `00:1129` | the request header at `A9D6` |
| request, reply | `bank03:A295`, `bank03:A3BC` | the first four bytes at `ACF5`, `ACA5` |

`C3` gets two subcommands, which stock answers with zeros: `72 hi lo` reads 16 bytes of RAM, and `73 mask n hi lo` records the next `n` events at `hi:lo` (`n` 0 stops). `ddc-record` drives them:

```powershell
cargo run --release --manifest-path tools/flash-read/Cargo.toml --bin ddc-record -- devices/samsung-lu28r550uql/flash-read.conf --bus '\\.\DISPLAY2' run <addr> <events>
```

One brightness read is about 25 events from a port alone, more with AUX. A run that is interrupted leaves it started; `log <addr> <events>` stops it.

For the first run, keep it small (`run <addr> 40 1 07`: one read, ports only, 360 bytes), and **unplug the monitor's power once the log is read**, before touching the menu. The boot code clears the RAM, so whatever the log overwrote is gone, unless it had already been saved.

The logger sits at `FF55` in all 32 banks (159 of the 163 bytes no bank uses), the two subcommands in bank 3 after the reset patch.

Where the log goes:

- The monitor accepts a log that starts at `A100` or above and ends below `AEFF`. Page `A0` is out because the interrupt routines save registers at `A000` and `A011` and put them back, so log bytes there would end up in hardware registers.
- On the monitor, `A5F4` to `A66F` read as zeros (and `A574` to `A5F3` holds an EDID block), so the logs went to `A5F4`, 10 events, with no ill effect seen (2026-12-26). **No stretch large enough for a long log can be proven unused**: the code refers to RAM all over that range. `ddc-record` refuses memory that does not read as zeros, which is weak evidence: the boot code zeroes all of it, and the longest stretch the code never names is 121 bytes, 13 events. Read `A100`-`AEFF` first (`peek A100 224`), after some menu use. Row `ACA0` reads wrong: it is where the reply is built. A stretch that is in use after all gets log bytes wherever its owner looks, including in pointers it may write through, until the next power cycle; anything it saves as a setting needs a factory reset.
- The state is at `AFF9`-`AFFD`. Nothing in the firmware names those bytes, but two arrays in page `AF` are indexed by values nobody has bounded (they would reach it at index 48 and 100). `peek AFF0` after menu use shows whether they are zero.

Also not known: how much the logger delays a port interrupt (about 125 instructions while recording and 20 otherwise; neither the CPU speed nor the tick is measured), how deep the stack gets (the hooks add up to 19 bytes of the 147), and whether reading the port's mask register has side effects.

The way back is the same as below. If the new code crashes on DDC/CI traffic, unplug the video cable first.

### What the recorder showed

All on 2026-12-26, over DisplayPort through NVAPI, with the log at `A5F4`.

- **Our build runs.** `C3 72` answers with the address it was asked for, which stock never does. So a USB flash does install a patched file, and [the reset patch](#the-patch) in the same build is running.
- **DisplayPort is port 3.** No other port logged anything.
- A good 11-byte read takes five "send the next byte" interrupts, each loading two bytes or more. The reply is ready 1 to 2 ms after the request. A tick is about 1 ms (195 to 197 ticks across a 200 ms sleep).
- **Reads that break off:** in all 7 read errors and the one `6E 6E 6E` reply captured, the handler loaded bytes 0 to 4, 5 or 6 in two interrupts, and no third one came.
- **Requests that arrive wrong:** one was logged as `51 82 01 01` where the PC sent `51 82 01 10`, a byte taken twice. The monitor then answers with the null message, `6E 80 BE`.

**Slowing port 3's interrupt cuts the first-byte stalls.** Logging takes about 125 instructions per interrupt, against 20 when the recorder is off or idle. Brightness reads 50 ms after the request, switching between conditions read by read:

| Port 3's interrupt | Reads | Good | First byte only (`6E 6E 6E`) | Null message (`6E 80 BE`) | Read error |
| --- | --- | --- | --- | --- | --- |
| As usual (recorder off, idle, or logging only the main loop) | 290 | 122 | 110 | 19 | 39 |
| Slowed by logging it | 190 | 118 | 12 | 26 | 34 |

Slowing the request's reception as well did not reduce null messages (11 of 90 against 7 of 90). So the delay is not a whole fix: garbled requests and read errors remain. Why it helps is not known.

The measurement switched the recorder with `C3 73` before each read, from a script that is not in the repository.

### The test build

Built, emulated, then flashed by USB (2026-12-26); [what it measured](#what-the-test-build-measured) is below. The [recorder](#what-the-recorder-showed) showed that a slower port 3 interrupt cuts the first-byte stalls, but not why. This build has three switches that the PC sets while the monitor runs, so each candidate fix can be measured on one firmware.

[`patch-test.conf`](patch-test.conf) is [the patch](#the-patch) plus the switches. `fw-patch` writes `vendor/patched-test.bin`, 16-bit sum `0xC84B`; on the stick it is `M-R5528UGDA-0000.0[C84B].bin`. It replaces the recorder: `run` and `log` do not work on it, `peek` does.

| Switch | Hooked at | What it does | What it tries |
| --- | --- | --- | --- |
| `in`, 0 to 255 | `00:12B0`, handler entry | waits that many loops | the delay that logging added |
| `data`, 0 to 255 | `00:130F`, `1326`, `1343` | waits that many loops before each byte is written or read | a flag raised before its register is ready |
| `one`, 0 or 1 | `00:1334`, `1367`, after each byte | leaves the interrupt | the handler acting again on a flag it has just cleared |

The first byte of a reply is not delayed by `data`: stock clears its flags and then writes it, and more in between is what [broke reads](#the-ddc-handler-fix) before.

With all three at 0 the handler writes the same registers in the same order as Samsung's (emulated). It is slower by about 14 instructions a byte and 20 an interrupt, so compare a switch with `0,0,0` on this build, not with stock. One loop is one `DJNZ`; the CPU speed is not measured. For scale, the logger added about 125 instructions per interrupt. The switches are RAM at `AFF9` to `AFFB`, which boot clears.

`one` rests on a point that is not verified: that the interrupt fires again while a flag is still raised. The firmware leaves this interrupt level-triggered (nothing sets `TCON.2`), but how the chip drives the line is not known. If it does not fire again, DDC/CI may stop with `one` set. A request left half received can also make the menu lag and set off [the patch](#the-patch)'s DisplayPort reset, which may blank the screen. Unplugging the monitor's power for 10 s clears the switches. The USB update does not use this code.

There is also a log: 4 bytes on entry and on exit of the port 3 handler (flags, status, next byte to send, bytes received), 31 events at `A5F4` to `A66F`, which [read as zeros](#the-recorder) on this monitor; unplug its power after reading a log, before using the menu. The log is there to show why the third "send the next byte" interrupt does not come. The exit is logged at the handler's last check (`00:137C`), not at `1389`, where interrupts of other ports jump to.

```powershell
cargo run --release --manifest-path tools/flash-read/Cargo.toml --bin ddc-record -- devices/samsung-lu28r550uql/flash-read.conf --bus '\\.\DISPLAY2' bench 10 0,0,0 200,0,0 0,200,0
```

Measure `one` by itself and last (`bench 10 0,0,0 0,0,1`), since it may stop DDC/CI. `bench` reads brightness, contrast and firmware level in turn, 10 times under each `in,data,one`, 10 rounds, and counts the outcomes. With no setting it counts on any firmware, for a before and after. `writes` takes the same arguments, sets the brightness a few points lower 10 times a round, counts how many changes a read then shows, and puts the value back. `trace <setting>` logs one read. Underneath is `C3 74 in data one log`, where `log` is `5A` to start a log and 0 to stop it.

The way back is [the same as for any flash](#before-any-flash). If the new code misbehaves on DDC/CI traffic, unplug the video cable first.

### What the test build measured

All on 2026-12-26, over DisplayPort through NVAPI and the KVM: `bench`, single reads of brightness, contrast and firmware level, 50 ms after the request. The rate drifts, so compare within a run (a column). Good reads:

| `in` (wait) | Run 1 | Run 2 | Run 3 | Run 4 |
| --- | --- | --- | --- | --- |
| 0 | 41 of 240 (17%) | 27 of 180 (15%) | 39 of 270 (14%) | 22 of 120 (18%) |
| 15 | | | 39 of 250 (16%) | |
| 30 | | | 117 of 300 (39%) | |
| 40 | | 87 of 200 (44%) | | |
| 45 | | | 91 of 260 (35%) | |
| 50 | | | | 43 of 100 (43%) |
| 60 | | | 159 of 250 (64%) | 81 of 150 (54%) |
| 70 | | | | 71 of 130 (55%) |
| 85 | | | | 63 of 110 (57%) |
| 100 | | 62 of 190 (33%) | | |
| 110 | | | | 72 of 140 (51%) |

- In runs 3 and 4, from `in` 60 up, first-byte-only replies (`6E 6E 6E`) are 2 to 4% (12% at 0) and read errors 24 to 32% (60% at 0). Run 2 at 100 is worse, 7% and 52%. Null messages (`6E 80 BE`) rise, from 4% to 11%.
- `200,0,0`: the command that set it was not confirmed, and 1 of 30 reads right after was good (whether the switch had taken is not known). Setting the switches back worked.
- `data` 40: the command that set it was never confirmed (20 tries), so nothing was read under it.
- `one`: the command that set it was never confirmed in two rounds, and the owner saw the screen go black twice during that run, most likely [the patch](#the-patch)'s DisplayPort reset (not verified). It was not tried again.

The bus also dropped out now and then, under every setting, for a second or more.

#### Brightness changes, and the second delay

`writes` set the brightness and read until it showed, up to 20 reads. A change that the bus took and that never showed is lost without the PC knowing. Each cell is one run.

| `in`, `data` | Good reads | Changes that arrived |
| --- | --- | --- |
| 1, 0 (next to no wait) | | 28 of 80 (35%), 37 more could not be checked |
| 70, 0 | 91 of 160 (57%) | 41 of 70 (59%); 61 of 100 (61%); 143 of 280 (51%) |
| 70, 3 | | 39 of 80 (49%) |
| 70, 10 | 109 of 180 (61%); 93 of 130 (72%) | 72 of 100 (72%); 195 of 270 (72%); 177 of 250 (71%) |
| 70, 14 | 119 of 150 (79%) | 171 of 240 (71%) |
| 70, 18 | 88 of 110 (80%); 106 of 130 (82%) | 132 of 170 (78%); 133 of 180 (74%) |
| 70, 26 | 4 of 150 (3%) | reads too broken to check |

- `in` does nothing for changes: of those that could be checked, 65% arrived at 1 and 63% at 70, in the same run.
- A small `data` does: of the changes that could be checked, 55% arrived at 0 and 72% at 10 in the longest run (about 270 tries each).
- Reads break between `data` 18 and 26.

### The waits

Built, emulated, then flashed by USB (2026-12-26). [`patch-wait.conf`](patch-wait.conf) is [the test build](#the-test-build) with two of its switches set from boot: `in` 70 and `data` 14. At the first DisplayPort interrupt after boot, `in` reads 0 and both are written; from then on the code that was measured runs. `fw-patch` writes `vendor/patched-wait.bin`, 16-bit sum `0x22AB`; on the stick it is `M-R5528UGDA-0000.0[22AB].bin`.

70 is inside the range where the wait did well (60 to 110). 14 is between 10 and 18, clear of 26.

`ddc-record` works on it as on the test build, except that `in` = 0 puts 70 and 14 back: `0,0,0` is the firmware as it boots, and `1,0,0` is close to Samsung's timing.

Measured right after the flash (2026-12-26), 25 rounds of 10 under each, in one run, so the two columns compare. Both are on this build:

| | As it boots (`0,0,0`) | Next to no wait (`1,0,0`) |
| --- | --- | --- |
| Good reads | 189 of 250 (76%) | 25 of 230 (11%) |
| Brightness changes seen to arrive | 158 of 230 (69%) | 84 of 230 (37%) |
| Changes seen to be lost | 72 (31%) | 41 (18%) |
| Changes that could not be checked | 0 | 105 (46%) |

The run shows what the wait does for reads. For changes it shows less: of those that could be checked with next to no wait, 67% arrived, about the same as the 69% with it, and whether the rest arrived is not known. The [earlier runs](#brightness-changes-and-the-second-delay) are the ones that tell the two apart. It helps and does not cure: a program still has to read back and try again. The second monitor reads 240 of 240. All of this was through the KVM and NVAPI; it was not tried without them. `1,0,0` is close to Samsung's handler but is not it, and the two were never measured side by side: the recorder build with its logger off read 42% in the morning and 9 to 12% in the afternoon, so only counts from one run compare.

If reads break under 14 on another cable or computer, `ddc-record ... set 70,10,0` holds until the monitor loses power or a `trace`, `bench` or `writes` with settings ends. To see which build is on the monitor, run `set 0,0,0`, then `peek AFF0`: the 10th and 11th bytes are `46 0E` on this one and zeros on the test build.

### Updating it

From the manual (p. 13 and 14): put the `.bin` alone in the root of a FAT32 USB stick and plug it into SERVICE. With the screen on, press the joystick for the Function Key Guide, "press and hold the JOG button down" about 5 s, and choose Yes twice. The second question names the installed and the new version. The manual says an interrupted update "in general" returns to the previous version. The joystick can do this; a way to start it from the PC would be a bonus.

In the decompiled code (2026-12-24, none of it tested):

- The updater is `bank09:0176`, started from a menu table at `bank04:5A0B`. No DDC/CI command that starts it has been found.
- The coprocessor searches the stick (`cop:0900` to `13F7`). On FAT32, if the root folder is longer than one cluster, it starts at the second cluster and never reads the first (`cop:0F90` to `0FE1`). It also takes only a file whose attribute is plain archive (`cop:11F6`), so a read-only or hidden one is skipped. Use a freshly formatted FAT32 stick with only the `.bin`. On 2026-12-26 the monitor answered "No valid update files found" to the patched file on a used stick with folders and deleted files; the same file from a freshly formatted stick holding only it was accepted, which fits. Later that day the wait build's file got the same message on a stick that then read back correct, and the next try with the same stick accepted it: the cause is not known, so try again before reformatting.
- The file must be named `M-R5528UGDA-<version>[<sum>].bin`: a version newer than the installed one or `0000.0`, and the 16-bit sum of the file. No signature or per-bank check was seen, and the flash isn't read back.
- A coprocessor does the flashing with its own program (`bank20:5931`). The code expects two 2 MiB SPI flash chips and writes the one it isn't running from. If the sum matches, it switches over: the boot code (`CODE:011F`) uses chip 2 when `DUALFW` is at `0xEFF0` of chip 1.
- **A bad image with a correct sum boots every time.** The boot code has no check and no fallback.
- If the board has only one chip, the update erases it, and a power cut then bricks the monitor.
- Writing chip 1 never erases `0x0200` to `0x0FFF` (zeros in the stock file), so code put there is silently lost.
- Accepted chips (table at `CODE:1542`): `C2 20 15` (MX25L16), `EF 40 15` (W25Q16), `1C 70 15` (EN25QH16), `A1 40 15` (FM25Q16).

**First flash (2026-12-26).** The patched file went in as `M-R5528UGDA-0000.0[0EC3].Bin`, alone on a freshly formatted FAT32 stick, after the menu asked "Update from version 1007.1 to version 0000.0?". The monitor came back and was read right after: brightness 50, contrast 50, input `0x0F`, firmware level `0x220` (as before), power on. None of that tells the two firmwares apart. The [recorder](#the-recorder) build flashed later does, so a patched file does run. Whether the reset patch ends a hang only the next hang can show. The patch's reset can blank the screen: no black blink was reported until the [test build's measurements](#what-the-test-build-measured), when the owner saw two (2026-12-26). They would be very unhappy if black flashes started during work.

### Before any flash

Decided on 2026-12-26: the owner will not open the monitor. So there is no flash programmer and no copy of both chips, and new firmware goes in the way Samsung's does, from a USB stick.

[AGENTS.md](../../AGENTS.md) still allows no flash until a way back has been tested. Without opening, the only one it accepts is the programming mode over the video cable (below), which nothing has reached yet. The owner set that aside for this one flash.

On 2026-12-26 the owner chose to flash the patched file anyway, with steps 2 and 3 not done, accepting that it may leave the monitor dead for good. The patch had never run on a monitor before.

The plan, safest first. Steps 1 to 3 change nothing in the flash; only step 1 was done before the patched file went in.

1. **Is the update prompt there with no video cable?** Yes (2026-12-26): with no USB stick, the owner got the question about updating via USB with the video cable unplugged. They did not say whether pushing the joystick down or holding it pressed did it. Whether a stick is read in that state is untried.
2. **Does the menu's reset clear a hang?** Next time it hangs, change "DisplayPort Ver." in the menu, then probe. Not practical so far: during a hang on 2026-12-26 the owner tried, and the menu was too slow and jammed to reach the item. If it cannot be done, the menu's reset stays untested on this monitor. A success does not prove the patch's path: before `bank02:85EE` the menu can also run `bank13:E9B0`, `bank04:873B` and `bank13:0D6F` (`bank13:071C` to `072A`), and the patch does not. So with the patch the picture might stay black until a replug. If DDC/CI stays dead, only the patch's port 3 switch is left to help, and that cannot be tried without flashing. The patch also covers only the hang that makes the menu lag (`2Ah.4` left set). Once it fires it clears that flag even if DDC/CI is still dead, so judge it by a DDC/CI read, not by the lag.
3. **Does the video cable reach the flash?** Still unknown. [`tools/flash-read`](../../tools/flash-read/README.md) `probe` cannot be sent from Windows: the owner approved it on 2026-12-26, NVIDIA's driver refused the first entry byte as an invalid argument, and no ISP traffic reached the monitor (brightness read 5 times right after). It needs Linux, which over DisplayPort sends part of the entry, or a Raspberry Pi on the DDC pins of an HDMI cable, which sends all of it. Each try needs a yes: it is unknown traffic and probably stops the monitor until its power is unplugged.
4. **The patched file**: flashed on 2026-12-26, ahead of steps 2 and 3, as `M-R5528UGDA-0000.0[0EC3].bin` with no other `.bin` on the stick. The updater takes only a version newer than the installed one, or `0000.0`. Type the sum in capitals: the name parser takes `0` to `9` and `A` to `F` only (`cop:78D3`, read 2026-12-26). Samsung's own file was not flashed first as a rehearsal: the owner wanted an install to be worth something.

Ways back without opening, neither tested (by 2026-12-26 the USB update had also gone from one patched build to another three times; Samsung's own file has not been tried):

- The USB update again, with Samsung's file renamed `M-R5528UGDA-0000.0[3978].bin`. Under its own name it is rejected: the patched firmware still says 1007.1, and the updater takes only a newer version or `0000.0` (`bank09:0454` to `0467`). The monitor has to start, reach the menu and read the stick. Safest is to unplug DisplayPort and take the picture from HDMI: then the patch cannot fire (static, and only if port 3 is DisplayPort), and nothing depends on reading a stick with no signal, which is untried (step 1 only showed the question).
- The programming mode over the video cable, if step 3 answers. Only this one might reach a monitor that no longer starts, and a tool that writes through it would still have to be built.

What would leave the monitor dead for good:

- A firmware that does not start or cannot reach the menu, if the programming mode is out of reach. The boot code checks nothing.
- A write that goes wrong silently. The updater sums what it reads from the stick and never reads the flash back, so this holds for Samsung's file too.
- A power cut during an update, if the board has one flash chip and not the two the code expects. That cannot be checked without opening.

The programming mode is what the coprocessor uses on the flash: ten START-STOP pulses, then the address bytes `04`, `34`, `06`, `36`, twice (`cop:75FE`, an offset in its program), then commands to `0x6E`, one of which passes raw SPI through (`cop:662A`). `flash-read` only reads, and only the chip that is selected. From Windows the entry cannot be sent; a Raspberry Pi on the DDC pins of an HDMI cable could send it exactly. No public tool for this mode was found (GitHub and web search, 2026-12-24).

## Leads

- [samsung-c34j791-firmware-mod](https://github.com/Clemens2002/samsung-c34j791-firmware-mod): a Samsung MStar 8051 monitor with the same file name and checksum scheme, patched and flashed by USB.
- [neo-g9-49-dp-ddcci](https://github.com/zhubaohi/neo-g9-49-dp-ddcci): a Samsung Novatek whose DisplayPort DDC/CI was fixed with a one-byte patch.
- [monitor-switch findings](https://github.com/DimpiM/monitor-switch/blob/main/docs/hardware-findings.md): a Samsung "FALCON" Novatek whose DDC/CI wedges when it shows an input with no signal, and recovers on a link reset.
- [asus-pg42uq-firmware-re](https://github.com/schlarpc/asus-pg42uq-firmware-re), [mpg-341cqpx-qd-oled-re](https://github.com/SergeyZh/mpg-341cqpx-qd-oled-re): newer Novatek NT685xx.
- [Monitorian 112](https://github.com/emoacht/Monitorian/issues/112) and [304](https://github.com/emoacht/Monitorian/issues/304): an LU28R55 not responding over DisplayPort; in 304 restarting the app a few times got it back. [PowerToys 52785](https://github.com/microsoft/PowerToys/issues/52785): Power Display's DDC/CI probing can freeze Windows.
- No datasheet for the chip has been found. When using an SPI flash programmer, note that many [CH341A boards put 5 V on the data lines](https://www.flashrom.org/supported_hw/supported_prog/ch341ab.html).
