# What tools/remote.ps1 sends to this monitor: the firmware's remote-key code, a stand-in for the joystick
# (read from the firmware, 2026-12-25). On the monitor only the unlock and Enter are tried: the button guide
# opened. Send nothing else to 0xE7: other values press other keys or write to EEPROM.
@{
    Model   = 'SAM101'   # the EDID at either DisplayPort version
    Code    = 0xE7
    Unlock  = 0x0A01     # once per monitor start
    Buttons = @{ UpArrow = 0x2B08; DownArrow = 0x2B02; LeftArrow = 0x2B04; RightArrow = 0x2B06; Enter = 0x2B05 }
}
