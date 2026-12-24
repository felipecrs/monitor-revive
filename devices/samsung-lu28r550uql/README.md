# Samsung UR55 28" 4K (LU28R550UQLMZD, Brazil)

Over DisplayPort it stops answering DDC/CI after a while, so the PC can't change brightness. Its only button is a joystick, worn but working.

## Monitor

- EDID `SAM1015`, name `LU28R55`, made week 16/2023. That is with the menu's DisplayPort version at 1.1; at 1.2 it reports `SAM1016` (2026-12-24).
- Ports: HDMI 1, HDMI 2, DisplayPort, SERVICE (USB, for updates), 19 V DC ([manual](https://downloadcenter.samsung.com/content/UM/202004/20200424093114575/BN46-01082A-Eng.pdf), p. 13).
- Tested from Windows 11, GeForce RTX 3060 Ti, driver 32.0.16.2147, over DisplayPort.

## Faults

### DDC/CI stops answering

Seen on 2026-12-24. Every VCP read fails with `0xC0262583` (error receiving data on the I2C bus) after about 60 ms, while a second monitor on the same GPU answers. **Replugging the DisplayPort cable fixes it** (twice so far), and so does **switching the monitor's input to HDMI and back** (once), both without touching its power. After a reset it has started again in 22 seconds, in under a minute, after about 8 and 18 minutes, and after 21 to 36 minutes (one each). The 22 seconds was with [OpenRGB](https://openrgb.org), which ran during the others, closed, so it is not needed. The owner has also seen it with the menu's DisplayPort version at 1.1 and at 1.2.

| Tried while hung | DDC/CI after |
| --- | --- |
| Turn off Power Display (PowerToys) | still failing |
| Restart the graphics driver (Win+Ctrl+Shift+B) | still failing |
| Switch the screens off for 30 s and wake them (`tools/screens-off.ps1`) | still failing |
| Disable and re-enable this monitor's output (`DisplaySwitch.exe /external`, then `/extend`) | still failing |
| Replug the DisplayPort cable | working again |
| Switch the input to HDMI and back with the joystick | working again, then hung within 36 s |

It does not need [Power Display](https://learn.microsoft.com/windows/powertoys/power-display) to start: with it off, DDC/CI answered at 17:36 and was hung again by 17:51 (2026-12-24). Screens switching off and PC sleep are not needed either: `tools/ddc-watch.ps1` saw it start between 18:11 and 18:15 with the PC in use, after no sleep and no screen timeout. One read at 18:10 also failed and the next, a minute later, passed. Switching the screens off for 30 s while it worked did not bring the hang back (one try).

Writes are lost too: brightness writes sent while it was hung reported success to Windows and changed nothing on screen (watched by the owner).

After the input switch brought it back at 18:22:16, one full `tools/ddc-probe.ps1` (six reads and a capability request) ran, and by 18:22:52 it was hung again. The probe alone is not a reliable trigger: after the next replug (18:28) the same probe ran and reads kept answering for the minute watched. That the monitor clears it by itself on an input switch means firmware can recover from it, which is what a patch should do.

Even when it works, some requests fail. Right after the replug, with no pause between requests, every second read failed at once with `0xC0262582`. With 50 ms pauses most reads pass, but some still fail (`0xC0262583`, `0xC0262589`, checksum `0xC026258B`), so a tool has to retry. Even with retries over a second, two reads about 6 s apart can both fail while it is healthy (18:29).

### What works over DDC/CI

| Code | What | Tried (2026-12-24) |
| --- | --- | --- |
| `0x10` brightness | read and write | set 50 to 15, the screen visibly dimmed, set back to 50 |
| `0x12` contrast, `0x62` volume | read | 50 of 100 |
| `0x60` input | read | `0x0F` (DisplayPort), a value the capability string doesn't list |
| `0xC9` firmware level | read | `0x220` |
| `0xD6` power | read | `0x01` (on) |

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

- Six identical I2C slave port handlers in the interrupt routines (registers at XDATA `0xF04x`, `0xF08x`, `0xF09x`, `0xF0Ax`, `0xF0Bx`, `0xF01x`). The setup code enables three of them, matching the three inputs. DisplayPort is probably port 3 (`CODE:1000`, registers `0xF091` to `0xF098`).
- A request is received into XDATA `0xACF5` and the reply sent from `0xACA5`. The main loop waits for it, with a 1 s timeout, at `bank03:AAD3`.
- The dispatcher at `bank03:A2BB` handles `01` (get), `03` (set), `07` (timing), `0C` (save), `F3` (capabilities) and the vendor commands `C3`, `C4`, `CB`, `CC`.
- `4E` is in the capability string but not in that dispatcher, which ignores it.
- The interrupt alone answers reads, and no power, menu or input flag was found that would make them fail on the bus.
- The cause of the hang is not found. Candidates, none proven: the hardware that carries DisplayPort AUX to I2C getting stuck; the port's interrupt mask (`0xF093`) never being restored; the pending flag (`2Ah.4`) left set by the 1 s timeout (`bank03:AB07`), which would stop the idle cleanup.
- Input switching was traced (`bank05:CAC2`) and found to write none of the port's registers, so what it resets is not known.

### A patch to try, once there is a way back

Not tested, and it only helps if the hang is the request-pending flag (`2Ah.4`) staying set: the 1 s timeout at `bank03:AB07` leaves it set, and then the idle cleanup never runs. The patch clears the flag, switches the port off and on, and runs the cleanup.

| File offset | Old | New |
| --- | --- | --- |
| `0x3AB07` | `02 AB AD` | `02 BF 50` |
| `0x3BF50` | `FF` (unused space) | `C2 54 7F 08 12 4C B3 7F 08 12 4D D9 12 AB BA 02 AB AD` |

The 16-bit sum becomes `0x2E7F`, before any version change. If the stuck part is instead the hardware between DisplayPort AUX and I2C, this does nothing. While hung, a menu that lags a second or two on each press would point to the flag.

### Updating it

From the manual (p. 13): put the `.bin` alone in the root of a FAT32 USB stick, plug it into SERVICE, and with the screen on press the joystick, then hold it down about 5 s and choose Yes. The manual says an interrupted update returns to the previous version. The joystick can do this; a way to start it from the PC would be a bonus.

In the decompiled code (2026-12-24, none of it tested):

- The updater is `bank09:0176`, started from a menu table at `bank04:5A0B`. No DDC/CI command that starts it has been found.
- The file must be named `M-R5528UGDA-<version>[<sum>].bin`: a version newer than the installed one or `0000.0`, and the 16-bit sum of the file. No signature or per-bank check was seen, and the flash isn't read back.
- A coprocessor does the flashing with its own program (`bank20:5931`). The code expects two 2 MiB SPI flash chips and writes the one it isn't running from. If the sum matches, it switches over: the boot code (`CODE:011F`) uses chip 2 when `DUALFW` is at `0xEFF0` of chip 1.
- **A bad image with a correct sum boots every time.** The boot code has no check and no fallback.
- If the board has only one chip, the update erases it, and a power cut then bricks the monitor.
- Writing chip 1 never erases `0x0200` to `0x0FFF` (zeros in the stock file), so code put there is silently lost.
- Accepted chips (table at `CODE:1542`): `C2 20 15` (MX25L16), `EF 40 15` (W25Q16), `1C 70 15` (EN25QH16), `A1 40 15` (FM25Q16).

### Before any flash

1. Open the monitor and confirm there are two flash chips.
2. Read both with a 3.3 V programmer and keep the dumps in `vendor/`.
3. To rescue a bad flash: erase the 4 KiB at `0xE000` of chip 1 to boot chip 1, write `DUALFW` at `0xEFF0` to boot chip 2, or write a dump back.

No patched or renamed file goes on the monitor before this. The coprocessor reaches the flash through an I2C programming mode: it starts the bus with the bytes `04`, `34`, `06`, `36` in turn, twice (`cop:75FE`, an offset in its program), then sends commands to `0x6E`, one of which passes raw SPI through (`cop:662A`). If DisplayPort or HDMI reaches that mode too, the flash could be read and rescued without opening the monitor. That is untested, no public tool for it was found (GitHub and web search, 2026-12-24), and trying it probably stops the monitor's CPU until it is reset.

## Leads

- [samsung-c34j791-firmware-mod](https://github.com/Clemens2002/samsung-c34j791-firmware-mod): a Samsung MStar 8051 monitor with the same file name and checksum scheme, patched and flashed by USB.
- [neo-g9-49-dp-ddcci](https://github.com/zhubaohi/neo-g9-49-dp-ddcci): a Samsung Novatek whose DisplayPort DDC/CI was fixed with a one-byte patch.
- [monitor-switch findings](https://github.com/DimpiM/monitor-switch/blob/main/docs/hardware-findings.md): a Samsung "FALCON" Novatek whose DDC/CI wedges when it shows an input with no signal, and recovers on a link reset.
- [asus-pg42uq-firmware-re](https://github.com/schlarpc/asus-pg42uq-firmware-re), [mpg-341cqpx-qd-oled-re](https://github.com/SergeyZh/mpg-341cqpx-qd-oled-re): newer Novatek NT685xx.
- [Monitorian 112](https://github.com/emoacht/Monitorian/issues/112) and [304](https://github.com/emoacht/Monitorian/issues/304): an LU28R55 not responding over DisplayPort; in 304 restarting the app a few times got it back. [PowerToys 52785](https://github.com/microsoft/PowerToys/issues/52785): Power Display's DDC/CI probing can freeze Windows.
- No datasheet for the chip has been found. When using an SPI flash programmer, note that many [CH341A boards put 5 V on the data lines](https://www.flashrom.org/supported_hw/supported_prog/ch341ab.html).
