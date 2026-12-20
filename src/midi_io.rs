//! MIDI ports. Input arrives on midir's own thread and is queued; the surface drains the
//! queue on REAPER's main thread, where all REAPER API calls must happen.

use std::fmt;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

use crate::mcu::{self, Input};

/// The X-Touch's MIDI input closed (unplugged or switched off).
#[derive(Debug)]
pub struct Disconnected;

pub struct Ports {
    out: MidiOutputConnection,
    _in: MidiInputConnection<()>,
    rx: Receiver<Input>,
    pub names: (String, String),
}

impl fmt::Debug for Ports {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ports").field("names", &self.names).finish()
    }
}

/// Exact (case-insensitive) match first, then the first port containing the text.
fn pick(names: &[String], wanted: &str) -> Option<usize> {
    let wanted = wanted.to_lowercase();
    names
        .iter()
        .position(|n| n.to_lowercase() == wanted)
        .or_else(|| names.iter().position(|n| n.to_lowercase().contains(&wanted) && !n.to_lowercase().contains("ext")))
        .or_else(|| names.iter().position(|n| n.to_lowercase().contains(&wanted)))
}

impl Ports {
    pub fn open(input_name: &str, output_name: &str) -> Result<Ports, String> {
        let mut midi_in = MidiInput::new("X-Touch REAPER").map_err(|e| e.to_string())?;
        midi_in.ignore(Ignore::All);
        let midi_out = MidiOutput::new("X-Touch REAPER").map_err(|e| e.to_string())?;

        let in_ports = midi_in.ports();
        let in_names: Vec<String> = in_ports.iter().map(|p| midi_in.port_name(p).unwrap_or_default()).collect();
        let out_ports = midi_out.ports();
        let out_names: Vec<String> = out_ports.iter().map(|p| midi_out.port_name(p).unwrap_or_default()).collect();

        let in_idx = pick(&in_names, input_name)
            .ok_or_else(|| format!("no MIDI input matching \"{input_name}\" (found: {})", in_names.join(", ")))?;
        let out_idx = pick(&out_names, output_name)
            .ok_or_else(|| format!("no MIDI output matching \"{output_name}\" (found: {})", out_names.join(", ")))?;

        let (tx, rx) = mpsc::channel();
        let conn_in = midi_in
            .connect(
                &in_ports[in_idx],
                "x-touch-in",
                move |_stamp, msg, _| {
                    if let Some(input) = mcu::parse(msg) {
                        let _ = tx.send(input);
                    }
                },
                (),
            )
            .map_err(|e| format!("cannot open MIDI input \"{}\": {e} (is it enabled in REAPER's MIDI preferences or used by another surface?)", in_names[in_idx]))?;
        let conn_out = midi_out
            .connect(&out_ports[out_idx], "x-touch-out")
            .map_err(|e| format!("cannot open MIDI output \"{}\": {e} (is it enabled in REAPER's MIDI preferences or used by another surface?)", out_names[out_idx]))?;

        Ok(Ports { out: conn_out, _in: conn_in, rx, names: (in_names[in_idx].clone(), out_names[out_idx].clone()) })
    }

    pub fn send(&mut self, msg: &[u8]) -> Result<(), String> {
        self.out.send(msg).map_err(|e| e.to_string())
    }

    /// Next queued input, or `Err(Disconnected)` if the device went away.
    pub fn poll(&self) -> Result<Option<Input>, Disconnected> {
        match self.rx.try_recv() {
            Ok(i) => Ok(Some(i)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(Disconnected),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pick;

    #[test]
    fn port_matching_prefers_exact_and_main_unit() {
        let names = vec!["X-Touch-Ext".to_string(), "X-Touch".to_string(), "Other".to_string()];
        assert_eq!(pick(&names, "x-touch"), Some(1));
        let names = vec!["X-Touch-Ext 1".to_string(), "2- X-Touch 2".to_string()];
        assert_eq!(pick(&names, "X-Touch"), Some(1));
        assert_eq!(pick(&names, "x-touch-ext"), Some(0));
        assert_eq!(pick(&names, "nope"), None);
    }
}
