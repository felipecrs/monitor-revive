# Samsung UR55 28" 4K (LU28R550UQLMZD, Brazil)

Over DisplayPort it stops answering DDC/CI after a while, so the PC can't change brightness, and its only button (a joystick) is stuck.

## Monitor

- EDID `SAM1015`, name `LU28R55`, made week 16/2023. [Power Display](https://learn.microsoft.com/windows/powertoys/power-display) has also listed it as `SAM1016` (2026-12-08); why the ID differs is unknown.
- Ports: HDMI 1, HDMI 2, DisplayPort, SERVICE (USB, for updates), 19 V DC ([manual](https://downloadcenter.samsung.com/content/UM/202004/20200424093114575/BN46-01082A-Eng.pdf), p. 13).
- Tested from Windows 11, GeForce RTX 3060 Ti, driver 32.0.16.2147, over DisplayPort.

## Faults

### DDC/CI stops answering

Seen on 2026-12-24. Every VCP read fails with `0xC0262583` (error receiving data on the I2C bus) after about 60 ms, while a second monitor on the same GPU answers. **Replugging the DisplayPort cable fixes it**, without touching the monitor's power. How long it takes to start is unknown. The owner has also seen it with the menu's DisplayPort version at 1.1 and at 1.2.

| Tried, in order | DDC/CI after |
| --- | --- |
| Turn off Power Display (PowerToys) | still failing |
| Restart the graphics driver (Win+Ctrl+Shift+B) | still failing |
| Replug the DisplayPort cable | working again |

Power Display had "maximum compatibility mode" on, had cached reads of brightness, contrast and volume from this monitor, and had no capability string for it. Whether it starts the hang is unknown. It has been off since 2026-12-24 to find out: if the hang returns without it, something else starts it.

Even when it works, some requests fail. Right after the replug, with no pause between requests, every second read failed at once with `0xC0262582`. With 50 ms pauses most reads pass, but some still fail (`0xC0262583`, `0xC0262589`, checksum `0xC026258B`), so a tool has to retry.

### What works over DDC/CI

| Code | What | Tried (2026-12-24) |
| --- | --- | --- |
| `0x10` brightness | read and write | set 50 to 15, the screen visibly dimmed, set back to 50 |
| `0x12` contrast, `0x62` volume | read | 50 of 100 |
| `0x60` input | read | `0x0F` (DisplayPort), a value the capability string doesn't list |
| `0xC9` firmware level | read | `0x220` |
| `0xD6` power | read | `0x01` (on) |

### Slow to show a picture again

After the graphics driver restart the screen stayed black for a long time before coming back (2026-12-24, not timed).

## Firmware

[`M-R5528UGDA-1007.1`](https://org.downloadcenter.samsung.com/downloadfile/ContentsFile.aspx?CDSite=UNI_BR&OriginYN=N&ModelType=N&ModelName=U28R550UQL&CttFileID=9082692&CDCttType=FM&VPath=FM%2F202303%2F20230316131018836%2FM-R5528UGDA-1007.1.zip), released 2023. Keep it in `vendor/`.

| File | Size | sha256 |
| --- | --- | --- |
| `M-R5528UGDA-1007.1.zip` | 749720 | `9a260179c4df7a7dc59aff9fa6bcc4b8b285b038bb2ec165052fe4ef265429d2` |
| `M-R5528UGDA-1007.1[3978].Bin` | 2097152 | `6a47389a2baa5e1f52dd312332f34bde76ce414f7fc23ea6acabb7f622f85952` |

Checked on 2026-12-24:

- The 16-bit sum of all bytes is `0x3978`, the number in the file name. Whether the updater also checks a signature is unknown.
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

- Six identical I2C slave port handlers in the interrupt routines (registers at XDATA `0xF04x`, `0xF08x`, `0xF09x`, `0xF0Ax`, `0xF0Bx`, `0xF01x`). The setup code enables three of them, matching the three inputs. Which one is DisplayPort is unknown.
- A request is received into XDATA `0xACF5` and the reply sent from `0xACA5`. The main loop waits for it, with a 1 s timeout, at `bank03:AAD3`.
- The dispatcher at `bank03:A2BB` handles `01` (get), `03` (set), `07` (timing), `0C` (save), `F3` (capabilities) and the vendor commands `C3`, `C4`, `CB`, `CC`.
- `4E` is in the capability string but not in that dispatcher, which ignores it.
- The cause of the hang is not found.

### Updating it

From the manual (p. 13): put the `.bin` alone in the root of a FAT32 USB stick, plug it into SERVICE, and with the screen on press the joystick, then hold it down about 5 s and choose Yes. The manual says an interrupted update returns to the previous version. This needs the stuck button, so another way to start it is wanted.

In the decompiled code (not tested):

- The updater is `bank09:0176`. It checks the file name's model and `.bin` extension, and refuses a version that isn't newer than the installed one (`version mismatch`), unless the version is `0000.0`. No signature check was seen there; one elsewhere isn't ruled out.
- It is started from a table of menu functions at `bank04:5A0B`. No DDC/CI command that starts it has been found.

## Buttons

The joystick is on its own small board. Samsung part `BN96-42664` turns up as a jog button board; **whether it fits this model is unconfirmed**.

## Leads

- [samsung-c34j791-firmware-mod](https://github.com/Clemens2002/samsung-c34j791-firmware-mod): a Samsung MStar 8051 monitor with the same file name and checksum scheme, patched and flashed by USB.
- [neo-g9-49-dp-ddcci](https://github.com/zhubaohi/neo-g9-49-dp-ddcci): a Samsung Novatek whose DisplayPort DDC/CI was fixed with a one-byte patch.
- [monitor-switch findings](https://github.com/DimpiM/monitor-switch/blob/main/docs/hardware-findings.md): a Samsung "FALCON" Novatek whose DDC/CI wedges when it shows an input with no signal, and recovers on a link reset.
- [asus-pg42uq-firmware-re](https://github.com/schlarpc/asus-pg42uq-firmware-re), [mpg-341cqpx-qd-oled-re](https://github.com/SergeyZh/mpg-341cqpx-qd-oled-re): newer Novatek NT685xx.
- [Monitorian 112](https://github.com/emoacht/Monitorian/issues/112) and [304](https://github.com/emoacht/Monitorian/issues/304): an LU28R55 not responding over DisplayPort; in 304 restarting the app a few times got it back. [PowerToys 52785](https://github.com/microsoft/PowerToys/issues/52785): Power Display's DDC/CI probing can freeze Windows.
- No datasheet for the chip and no in-system programming protocol for it has been found. If an SPI flash programmer is needed for recovery, note that many [CH341A boards put 5 V on the data lines](https://www.flashrom.org/supported_hw/supported_prog/ch341ab.html).
