# Steps that need a human

Every point where the work stopped and waited for someone's hands, and how a tool notices it is done. Never wait on a state that can be checked.

| # | Situation | What the person does | How a tool detects it is done | What went wrong here |
|---|---|---|---|---|
| 1 | An app may be polling DDC/CI | PowerToys Settings > Power Display > off | no `PowerToys.PowerDisplay` process | |
| 2 | Restart the graphics driver | Win+Ctrl+Shift+B | run the probe after the screens come back | The Samsung stayed black for a long time (2026-12-24) |
| 3 | DDC/CI stopped answering | Unplug the DisplayPort cable at either end, wait 5 s, plug it back | the monitor's PnP "last arrival date" moves forward, then the probe reads | Fixed it every time on 2026-12-24. A software way to reset the link is wanted. With a KVM in the path, the owner found switching it away and back easier (2026-12-26); whether that clears a hang was not probed |
| 4 | Reset the monitor | Unplug its power for 10 s | same as 3 | Not needed so far |
| 5 | Update the firmware by USB, only after a yes for that flash | Format the stick FAT32, put only the `.bin` in its root (named as in the README), plug it into SERVICE, then the joystick, and Yes at "Update from version 1007.1 to version 0000.0?" | the monitor's "last arrival date" moves when it restarts. With the recorder build, `ddc-record peek` answering shows our code runs, with the test build `ddc-record set 0,0,0`; other builds cannot be told apart | A used stick with folders got "No valid update files found"; a freshly formatted one worked, and so did later replacing the `.bin` on it without formatting (2026-12-26). A patch flashed this way made every DDC/CI read fail, so the previous file had to go back on the stick (2026-12-26) |
| 6 | Flash approval | The user says yes to each flash | an explicit yes in chat | |
| 7 | Screens-off test | Nothing, but every screen goes black: say so and wait for a yes first | the probe that `tools/screens-off.ps1` runs after waking | The second screen went black without warning (2026-12-24) |
| 8 | Read the flash over the video cable, needed before any flash | A yes to run `tools/flash-read`, then unplug the monitor's power for 10 s. Opening the monitor is ruled out (2026-12-26) | the dump in `vendor/` | Cannot be sent from Windows: NVIDIA's driver refused the entry (2026-12-26). Needs Linux or a Raspberry Pi |
| 9 | Clear a hang without touching cables | Joystick: input to HDMI, then back to DisplayPort | the "last arrival date" moves, then the probe reads | With nothing on HDMI the screen stays black and the way back is hard to find (2026-12-24) |
| 10 | Clear a hang from the monitor's menu | Joystick: change the DisplayPort version (1.1 or 1.2), no cables touched | the "last arrival date" moves, then the probe reads | The menu is slow while hung. Reported by the owner, not probed (2026-12-24) |
| 11 | Take the KVM switch out of the path | Cable the PC's DisplayPort straight to the monitor | the monitor's "last arrival date" moves | The screen stayed black and blinked an odd colour at a joystick press; after a power cycle it sat on HDMI 1 and ignored input changes for a while, then came back (2026-12-24) |
| 12 | See if the update prompt shows with no video cable | No USB stick. Unplug the video cables, hold the joystick down about 5 s in the Function Key Guide, answer No | no PC can see it: the person says what appeared | Nothing: the question appeared with the cable unplugged (2026-12-26) |
| 13 | Clear the RAM a recorder log overwrote | Unplug the monitor's power for 10 s, after the log is read and before touching its menu | `ddc-record ... peek A5F0 8` reads zeros | |
