# flash-read

Reads a monitor's SPI flash through its video cable, using the I2C programming (ISP) mode that the Novatek scaler's own coprocessor uses to update it. It can only read the flash.

**No ISP traffic has reached a monitor yet.** The `edid` stage has run (2026-12-24, over DisplayPort from Windows); `probe` was tried the same way on 2026-12-26 and NVIDIA's driver refused the entry. The ISP stages are built from the firmware's 8051 listing and tested against a simulation made from the same reading. Trying them sends unknown traffic to the monitor and probably stops its CPU: ask first.

```powershell
cargo build --release --manifest-path tools/flash-read/Cargo.toml
$conf = 'devices/samsung-lu28r550uql/flash-read.conf'
tools/flash-read/target/release/flash-read $conf probe                # prints, sends nothing
tools/flash-read/target/release/flash-read $conf probe --send --bus \\.\DISPLAY1
tools/flash-read/target/release/flash-read $conf id --send --bus \\.\DISPLAY1
tools/flash-read/target/release/flash-read $conf dump devices/samsung-lu28r550uql/vendor/flash.bin --send --bus \\.\DISPLAY1
```

On Linux `--bus` is `/dev/i2c-N`. On Windows `tools/ddc-probe.ps1` shows which `\\.\DISPLAYn` is which monitor. The tool reads the EDID first and stops unless it is one the device file names.

| Stage | Sends |
| --- | --- |
| `edid` | one ordinary EDID read, no ISP traffic |
| `probe` | entry, reads the ISP's reply, exit |
| `id` | the same, plus a read of the flash select register, the JEDEC ID and the status register |
| `dump` | the same, then the whole selected chip twice. The pauses alone take about 15 hours |

## What gets written

`cop:XXXX` is an offset in the coprocessor program. Each command is `length, opcode, arguments, XOR` to I2C address `0x6E` (`cop:662A`), followed by a read of the reply. Only three opcodes are sent: `78` write register, `87` read register, `25` run the SPI transfer. These are all the registers written, enforced in `writable()` in `src/isp.rs`:

| Register | Value | Meaning | Where |
| --- | --- | --- | --- |
| `F0C0` | `13` | SPI controller mode (bits not understood) | `cop:0021` |
| `F0C1`, `F0C2` | `A8 00` | where the two lengths are | `cop:0031` |
| `F0C3`, `F0C4` | `A8 02` | where the bytes to send are | `cop:0043` |
| `F0C5`, `F0C6` | `A8 03` or `06` | where received bytes go | `cop:0058` |
| `A800` | `1` or `4` | number of bytes to send | `cop:0078` |
| `A801` | `01` to `0A` | number of bytes to receive | `cop:0078` |
| `A802` | `9F`, `05` or `03` only | SPI opcode: JEDEC ID, read status, read data | `cop:0078` |
| `A803` to `A805` | any | flash address of a read | `cop:0078` |

`A800` to `A802` are read back before each run. No erase (`2D`, `1E`) or raw SPI (`53`) command exists in the code, so nothing can erase, program or change the status register.

The running firmware keeps variables at `A800` to `A809` too. **After `id` or `dump`, unplug the monitor's power for 10 s.**

## What each bus can send

The entry (`cop:75FE`) is ten START-STOP pulses with no address, then twice `04 34 06 36` as address bytes with repeated STARTs and ACKs ignored. The exit is `04 34 06 3C` once.

| Bus | Pulses | Repeated START | NAK ignored |
| --- | --- | --- | --- |
| Linux, bit-banging adapter (includes `i2c-gpio`) | yes | yes | yes |
| Linux, DisplayPort AUX | no | yes, until a NAK | no |
| Windows NVAPI | no | no, a STOP after each | no |

NVAPI also refuses an address with no data: it answers "invalid argument" for the first entry byte (2026-12-26, driver 32.0.16.2147), so the entry cannot be sent from Windows. If the graphics card cannot get the monitor into ISP mode from Linux either, an exact sender is a Raspberry Pi with `i2c-gpio` on the DDC pins of an HDMI cable.

## If it goes wrong

The exit sequence is sent on errors and Ctrl+C. If the process is killed, or the monitor stays black or ignores its joystick, unplug its power for 10 s. The flash is not changed, so it starts as before. An interrupted dump leaves `.pass1` and `.pass2` files; delete them to start over.

## Unknown

- Whether DisplayPort or HDMI reaches the ISP at all.
- The coprocessor sets its pin P1.4 high before entry (`cop:7160`). What it drives is unknown, and the cable cannot do it.
- The coprocessor only reads flash IDs through this controller. Read data (`03`) and read status (`05`) rest on the controller passing any opcode through.
- After the first ID read the coprocessor writes `F04C`, `D929` and `F0FF`, and the updater `F0DE`, `F067` and `F1E0`. None of those is sent here. If the ISP drops out during a long dump or cannot follow the bus speed, look there.
- The second flash chip is not read: selecting it needs a GPIO write.

## ddc-record

The second program in this crate reads back the [recorder firmware](../../devices/samsung-lu28r550uql/README.md#the-recorder) and sets the switches of the [test build](../../devices/samsung-lu28r550uql/README.md#the-test-build) over ordinary DDC/CI, using the same buses. It sends the factory command `C3`, only to a monitor the device file names, and it does nothing on stock firmware.
