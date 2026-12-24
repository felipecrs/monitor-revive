# Steps that need a human

Every point where the work stopped and waited for someone's hands, and how a tool notices it is done. Never wait on a state that can be checked.

| # | Situation | What the person does | How a tool detects it is done | What went wrong here |
|---|---|---|---|---|
| 1 | An app may be polling DDC/CI | PowerToys Settings > Power Display > off | no `PowerToys.PowerDisplay` process | |
| 2 | Restart the graphics driver | Win+Ctrl+Shift+B | run the probe after the screens come back | The Samsung stayed black for a long time (2026-12-24) |
| 3 | DDC/CI stopped answering | Unplug the DisplayPort cable at either end, wait 5 s, plug it back | the monitor's PnP "last arrival date" moves forward, then the probe reads | Fixed it on 2026-12-24. A software way to reset the link is wanted |
| 4 | Reset the monitor | Unplug its power for 10 s | same as 3 | Not needed so far |
| 5 | Update the firmware by USB | FAT32 stick in SERVICE, then the joystick | not known yet | The joystick is stuck, so this can't be done today |
| 6 | Flash approval | The user says yes to each flash | an explicit yes in chat | |
