# Reviving a monitor

1. Probe DDC/CI without writing (`tools/ddc-probe.ps1`). Record the EDID ID, the capability string, and which reads fail with what error.
2. If DDC/CI fails, don't power-cycle yet. Undo one thing at a time and probe after each:
   1. stop apps that poll DDC/CI;
   2. restart the graphics driver (Win+Ctrl+Shift+B);
   3. replug the video cable;
   4. unplug the monitor's power for 10 s.
3. Get the vendor's firmware into the device's `vendor/` folder. Record the URL, sha256 and size.
4. Triage it: encrypted or compressed (entropy), which CPU (reset vectors), version strings, checksum.
5. Decompile it with [Ghidra](https://github.com/NationalSecurityAgency/ghidra). For banked 8051 firmware, `tools/ghidra/decompile.ps1` sets up one overlay per bank.
6. Before any flash, test a way to recover a monitor that no longer starts.
