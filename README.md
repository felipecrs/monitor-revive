# monitor-revive

Keeping monitors out of the bin by reverse engineering their firmware: control from the PC what a broken button can't, and fix firmware bugs the vendor won't. Each monitor has its own folder.

Flashing monitor firmware can brick the monitor, and there is no warranty.

## Devices

| Device | Firmware | What works | Not yet |
| --- | --- | --- | --- |
| [Samsung UR55 28"](devices/samsung-lu28r550uql/README.md) (LU28R550UQL) | Novatek, 8051 (`M-R5528UGDA-1007.1`) | Brightness from the PC; replugging DisplayPort or switching inputs recovers DDC/CI; the USB update accepted a patched file | The cause of the hang, and whether the flashed patch clears it |

## Add a device

1. Make `devices/<vendor>-<model>/`, lowercase with hyphens.
2. Follow [Reviving a monitor](docs/reviving-a-monitor.md), writing what you find in the folder's `README.md` and `manual-steps.md`.
3. Add a row to the table above.

## Layout

```
devices/<vendor>-<model>/   one monitor
  README.md                 facts, quirks, firmware, recovery
  manual-steps.md           steps that need a person
  vendor/                   firmware and manuals (never committed)
docs/                       guides for any monitor
tools/                      scripts and tools
```

`tools/ddc-probe.ps1` reads a few [DDC/CI](https://en.wikipedia.org/wiki/Display_Data_Channel) values from every monitor on Windows. It never writes.

```powershell
pwsh -File tools/ddc-probe.ps1
```

`tools/ddc-set.ps1` reads or writes one value, `tools/remote.ps1` works a monitor's menu from the keyboard, `tools/monitor-remote` does it in a window that logs every press, `tools/fw-patch` builds a patched firmware file, `tools/ddc-watch.ps1` notes when a monitor stops answering, and `tools/screens-off.ps1` turns every screen off and on to reproduce faults. [`tools/flash-read`](tools/flash-read/README.md) reads a monitor's flash through the video cable; NVIDIA's Windows driver refuses its entry sequence, so it has not reached a monitor yet.

`tools/ghidra/` decompiles banked 8051 firmware with [Ghidra](https://github.com/NationalSecurityAgency/ghidra).

Agents working here: read [AGENTS.md](AGENTS.md).

## License

MIT ([LICENSE](LICENSE)).
