//! MIDI ports. Input arrives on midir's own thread and is queued; the surface drains the
//! queue on the DAW's main thread, where all DAW calls must happen.

use std::fmt;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

use crate::mcu::{self, Input};

/// The X-Touch's MIDI input closed (unplugged or switched off).
#[derive(Debug)]
pub struct Disconnected;

pub struct Ports {
    out: MidiOutputConnection,
    _in: MidiInputConnection<()>,
    rx: Receiver<(Input, Instant)>,
    pub names: (String, String),
}

impl fmt::Debug for Ports {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ports").field("names", &self.names).finish()
    }
}

/// MIDI client name Chaos Control uses (its own ports are left out of port lists).
const CLIENT_NAME: &str = "Chaos Control";

/// Port name without the ALSA client/port numbers Linux appends (e.g. `X-Touch:X-Touch MIDI 1 24:0`
/// becomes `X-Touch:X-Touch MIDI 1`). Those numbers can change between boots, so names are
/// stored and matched without them.
pub fn stable_name(name: &str) -> String {
    if let Some((head, tail)) = name.rsplit_once(' ')
        && let Some((client, port)) = tail.split_once(':')
        && !client.is_empty()
        && !port.is_empty()
        && client.chars().all(|c| c.is_ascii_digit())
        && port.chars().all(|c| c.is_ascii_digit())
    {
        return head.to_string();
    }
    name.to_string()
}

fn is_own(name: &str) -> bool {
    name.starts_with(CLIENT_NAME)
}

/// Names of the MIDI inputs and outputs currently available (stable names, own ports excluded).
pub fn list_ports() -> (Vec<String>, Vec<String>) {
    let inputs = MidiInput::new(CLIENT_NAME)
        .map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).map(|n| stable_name(&n)).collect())
        .unwrap_or_default();
    let outputs = MidiOutput::new(CLIENT_NAME)
        .map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).map(|n| stable_name(&n)).collect())
        .unwrap_or_default();
    let keep = |v: Vec<String>| v.into_iter().filter(|n| !is_own(n)).collect::<Vec<_>>();
    (keep(inputs), keep(outputs))
}

/// Exact (case-insensitive) match first, then the first port containing the text.
/// `names` must already be stable names.
fn pick(names: &[String], wanted: &str) -> Option<usize> {
    let wanted = stable_name(wanted).to_lowercase();
    names
        .iter()
        .position(|n| n.to_lowercase() == wanted)
        .or_else(|| names.iter().position(|n| n.to_lowercase().contains(&wanted) && !n.to_lowercase().contains("ext")))
        .or_else(|| names.iter().position(|n| n.to_lowercase().contains(&wanted)))
}

impl Ports {
    pub fn open(input_name: &str, output_name: &str) -> Result<Ports, String> {
        let mut midi_in = MidiInput::new(CLIENT_NAME).map_err(|e| e.to_string())?;
        midi_in.ignore(Ignore::All);
        let midi_out = MidiOutput::new(CLIENT_NAME).map_err(|e| e.to_string())?;

        // Own ports get an empty name so they can never be picked.
        let name_of = |n: String| if is_own(&n) { String::new() } else { stable_name(&n) };
        let in_ports = midi_in.ports();
        let in_names: Vec<String> =
            in_ports.iter().map(|p| name_of(midi_in.port_name(p).unwrap_or_default())).collect();
        let out_ports = midi_out.ports();
        let out_names: Vec<String> =
            out_ports.iter().map(|p| name_of(midi_out.port_name(p).unwrap_or_default())).collect();
        let listed = |names: &[String]| names.iter().filter(|n| !n.is_empty()).cloned().collect::<Vec<_>>().join(", ");

        let in_idx = pick(&in_names, input_name)
            .ok_or_else(|| format!("no MIDI input matching \"{input_name}\" (found: {})", listed(&in_names)))?;
        let out_idx = pick(&out_names, output_name)
            .ok_or_else(|| format!("no MIDI output matching \"{output_name}\" (found: {})", listed(&out_names)))?;

        let (tx, rx) = mpsc::channel();
        let conn_in = midi_in
            .connect(
                &in_ports[in_idx],
                "x-touch-in",
                move |_stamp, msg, _| {
                    if let Some(input) = mcu::parse(msg) {
                        let _ = tx.send((input, Instant::now()));
                    }
                },
                (),
            )
            .map_err(|e| format!("cannot open MIDI input \"{}\": {e} (is it enabled in the DAW's MIDI settings or used by another program?)", in_names[in_idx]))?;
        let conn_out = midi_out
            .connect(&out_ports[out_idx], "x-touch-out")
            .map_err(|e| format!("cannot open MIDI output \"{}\": {e} (is it enabled in the DAW's MIDI settings or used by another program?)", out_names[out_idx]))?;

        Ok(Ports { out: conn_out, _in: conn_in, rx, names: (in_names[in_idx].clone(), out_names[out_idx].clone()) })
    }

    pub fn send(&mut self, msg: &[u8]) -> Result<(), String> {
        self.out.send(msg).map_err(|e| e.to_string())
    }

    /// Next queued input with the time it arrived, or `Err(Disconnected)` if the device went away.
    pub fn poll(&self) -> Result<Option<(Input, Instant)>, Disconnected> {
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

    #[test]
    fn alsa_numbers_are_ignored() {
        use super::stable_name;
        assert_eq!(stable_name("X-Touch:X-Touch MIDI 1 24:0"), "X-Touch:X-Touch MIDI 1");
        assert_eq!(stable_name("X-Touch"), "X-Touch");
        assert_eq!(stable_name("2- X-Touch 2"), "2- X-Touch 2");
        let names = vec![stable_name("X-Touch:X-Touch MIDI 1 28:0")];
        assert_eq!(pick(&names, "X-Touch:X-Touch MIDI 1 24:0"), Some(0));
    }
}
