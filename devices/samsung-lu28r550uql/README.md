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

Power Display had "maximum compatibility mode" on, had cached reads of brightness, contrast and volume from this monitor, and had no capability string for it. Whether it starts the hang is unknown.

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

### Updating it

From the manual (p. 13): put the `.bin` alone in the root of a FAT32 USB stick, plug it into SERVICE, and with the screen on press the joystick, then hold it down about 5 s and choose Yes. The manual says an interrupted update returns to the previous version. This needs the stuck button, so another way to start it is wanted.

## Leads

- [samsung-c34j791-firmware-mod](https://github.com/Clemens2002/samsung-c34j791-firmware-mod): a Samsung MStar 8051 monitor with the same file name and checksum scheme, patched and flashed by USB.
- [neo-g9-49-dp-ddcci](https://github.com/zhubaohi/neo-g9-49-dp-ddcci): a Samsung Novatek whose DisplayPort DDC/CI was fixed with a one-byte patch.
- [monitor-switch findings](https://github.com/DimpiM/monitor-switch/blob/main/docs/hardware-findings.md): a Samsung "FALCON" Novatek whose DDC/CI wedges when it shows an input with no signal, and recovers on a link reset.
- [asus-pg42uq-firmware-re](https://github.com/schlarpc/asus-pg42uq-firmware-re), [mpg-341cqpx-qd-oled-re](https://github.com/SergeyZh/mpg-341cqpx-qd-oled-re): newer Novatek NT685xx.
- [Monitorian 112](https://github.com/emoacht/Monitorian/issues/112): an LU28R55 not responding. [PowerToys 52785](https://github.com/microsoft/PowerToys/issues/52785): Power Display's DDC/CI probing can freeze Windows.
