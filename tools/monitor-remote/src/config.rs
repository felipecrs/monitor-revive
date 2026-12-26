//! A monitor's `remote.conf`: the only values the remote ever writes.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    Enter,
}

impl Button {
    pub const ALL: [Button; 5] = [Self::Up, Self::Down, Self::Left, Self::Right, Self::Enter];

    pub fn name(self) -> &'static str {
        ["Up", "Down", "Left", "Right", "Enter"][self as usize]
    }
}

#[derive(Debug)]
pub struct Config {
    /// Start of the EDID ID, e.g. `SAM101`.
    pub model: String,
    pub code: u8,
    pub unlock: u16,
    buttons: [u16; 5],
}

impl Config {
    pub fn value(&self, button: Button) -> u16 {
        self.buttons[button as usize]
    }

    /// Reads `key = value` lines; numbers are hex.
    pub fn parse(text: &str) -> Result<Config, String> {
        let get = |key: &str| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(k, _)| k.trim() == key)
                .map(|(_, v)| v.trim())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("the conf file has no {key}"))
        };
        let hex = |key: &str| {
            u16::from_str_radix(get(key)?, 16).map_err(|_| format!("{key} is not a hex number"))
        };
        let mut buttons = [0; 5];
        for button in Button::ALL {
            buttons[button as usize] = hex(&button.name().to_lowercase())?;
        }
        Ok(Config {
            model: get("model")?.to_string(),
            code: u8::try_from(hex("code")?).map_err(|_| "code is over FF")?,
            unlock: hex("unlock")?,
            buttons,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_samsung_values() {
        let conf = include_str!("../../../devices/samsung-lu28r550uql/remote.conf");
        let config = Config::parse(conf).unwrap();
        assert_eq!(
            (config.model.as_str(), config.code, config.unlock),
            ("SAM101", 0xE7, 0x0A01)
        );
        assert_eq!(
            Button::ALL.map(|b| config.value(b)),
            [0x2B08, 0x2B02, 0x2B04, 0x2B06, 0x2B05]
        );
        assert!(Config::parse(&conf.replace("enter = 2B05", "")).is_err());
    }
}
