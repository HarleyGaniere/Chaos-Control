//! The MIDI ports picked in REAPER's Control/OSC/Web dialog, stored by REAPER as the surface's
//! config string (in reaper.ini).

/// `None` means "use the `[midi]` section of chaos-control.toml".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortChoice {
    pub input: Option<String>,
    pub output: Option<String>,
}

const VERSION: &str = "1";
const SEP: char = '|';

impl PortChoice {
    pub fn parse(config: &str) -> PortChoice {
        let mut parts = config.trim().split(SEP);
        if parts.next() != Some(VERSION) {
            return PortChoice::default();
        }
        let mut next = || parts.next().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        PortChoice { input: next(), output: next() }
    }

    pub fn encode(&self) -> String {
        let clean = |s: &Option<String>| s.as_deref().unwrap_or("").replace([SEP, '\n', '\r'], " ");
        format!("{VERSION}{SEP}{}{SEP}{}", clean(&self.input), clean(&self.output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let c = PortChoice { input: Some("X-Touch:X-Touch MIDI 1".into()), output: None };
        assert_eq!(PortChoice::parse(&c.encode()), c);
        assert_eq!(PortChoice::parse(""), PortChoice::default());
        assert_eq!(PortChoice::parse("garbage"), PortChoice::default());
    }
}
