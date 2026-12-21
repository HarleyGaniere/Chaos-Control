# Chaos Control

Chaos Control is a native REAPER extension, written in Rust, that drives a Behringer X-Touch in Mackie Control (MC) mode. It replaces DrivenbyMoss for this controller.

What it does:

- **Full-resolution faders.** Faders use all 14 bits in both directions and follow REAPER's own fader curve, so a position on the X-Touch matches the same position on screen. Volume changes go to the motors as soon as REAPER reports them. While your hand is on a fader, REAPER stops pushing it, so the motor doesn't fight you. Fader touch also works with REAPER's Touch and Latch automation.
- **Scribble strip colours.** Each strip takes the nearest of the X-Touch's 8 colours to its track colour. You can tune the matching, set colours per track name, and pick colours for plugin and send modes.
- **Correct button map.** The defaults follow the labels printed on the X-Touch (see the table below). You can rebind any button.
- **Your own bindings.** A button can run any REAPER action (including SWS and ReaScript actions), open or close a named plugin, or switch a plugin parameter. Each plugin can have its own page of encoders and buttons.
- **Live config.** Settings live in a text file that reloads when you save it. Typos are reported in the REAPER console and don't stop the surface.
- **Reconnects automatically** when the X-Touch is unplugged or switched off.

## 1. Set up the X-Touch

1. Hold **Select** on channel 1 while you switch the X-Touch on.
2. Set the mode to **MC** and the interface to **USB**, then confirm.
3. Scribble strip colours need a recent X-Touch firmware. If the strips stay white, update the firmware from Behringer's website.

## 2. Build

Install Rust from https://rustup.rs. You also need a C++ compiler:

- Windows: Visual Studio Build Tools with "Desktop development with C++".
- macOS: Xcode Command Line Tools (`xcode-select --install`).
- Linux: `build-essential` and `libasound2-dev`.

Then build:

```bash
cargo build --release
```

## 3. Install

Copy the built file into REAPER's `UserPlugins` folder. To find that folder, use **Options > Show REAPER resource path** in REAPER and open `UserPlugins` inside it.

| OS      | Built file                                  | Copy to `UserPlugins` as |
|---------|---------------------------------------------|--------------------------|
| Windows | `target\release\reaper_chaos_control.dll`          | `reaper_chaos_control.dll`      |
| macOS   | `target/release/libreaper_chaos_control.dylib`     | `reaper_chaos_control.dylib`    |
| Linux   | `target/release/libreaper_chaos_control.so`        | `reaper_chaos_control.so`       |

The file name must start with `reaper_`. REAPER skips extension files that don't.

Restart REAPER. On first start the extension creates `chaos-control.toml` in the REAPER resource folder and prints `Chaos Control: connected (...)` to the console. Edit that file to customise anything. A commented copy is in [`config/chaos-control.toml`](config/chaos-control.toml).

## Default controls

| Control | Function |
|---|---|
| Faders 1-8 / Main | Track volume / master volume |
| Encoders | Depends on mode: pan, width, send level or plugin parameter. Hold Shift for fine steps. |
| Encoder push | Reset to the default (centre pan, 100% width, 0 dB send, or the plugin page's `default`) |
| Rec / Solo / Mute | Toggle for that track |
| Select | Select only that track. Shift+Select or Control+Select adds it to or removes it from the selection. |
| Track | Encoders control stereo width |
| Pan/Surround | Encoders control pan |
| Send | Encoders control send 1. Press again for send 2, 3, and so on. |
| Plug-in | Plugin mode (see below). Press again for the next plugin on the track. Shift+Plug-in opens or closes the plugin window. |
| EQ | Opens ReaEQ on the selected track and switches to plugin mode (set in the config file) |
| Bank ◀ ▶ | Move 8 tracks |
| Channel ◀ ▶ | Move 1 track. In plugin mode, change the parameter page. |
| Flip | Swap faders and encoders (faders control pan, sends or parameters; encoders control volume) |
| Global View | Show or hide the mixer |
| Display | Bottom row shows fader values instead of encoder values |
| SMPTE/Beats | Switch the time display between beats and time |
| Read / Write / Trim / Touch / Latch | Set the automation mode of the selected tracks |
| Save / Undo / Cancel | Save project / Undo / Redo (Shift+Undo also redoes) |
| Marker | Insert a marker |
| Cycle | Toggle loop |
| Click | Toggle the metronome |
| Solo | Unsolo all (lit while anything is soloed). Shift+Solo unmutes all. |
| ◀◀ / ▶▶ | Rewind / fast forward, repeating while held. With Shift: go to project start / end. |
| Stop / Play / Rec | Transport |
| ▲ ▼ | Previous / next track |
| ◀ ▶ | Previous / next marker |
| Zoom | Arrows and jog wheel zoom instead |
| Scrub | Jog wheel moves in finer steps |
| Jog wheel | Move the edit cursor (by a quarter note by default) |
| F1-F8, view row, foot switches | Free to bind. The example config fills some of them. |

## Plugin mode

Press **Plug-in**. The encoders then control the plugin on the selected track. If you click on a plugin window, the surface switches to that plugin. The top row shows parameter names, the bottom row shows their values, and the 2-digit display shows the plugin's slot number.

Without a page in the config, all parameters are shown in order, 8 per page. Add a `[[plugin]]` page to choose which parameters appear, in what order, with short labels, ring styles, step sizes, reset values, a strip colour, and buttons for that plugin only:

```toml
[[plugin]]
name = "Pro-Q 3"            # part of the plugin name
color = "green"
encoders = [
  { param = "Band 1 Frequency", label = "1 Freq" },
  { param = "Band 1 Gain", label = "1 Gain", ring = "boost_cut", default = 0.5 },
  3,                       # parameter by index
  "Output Level",          # by (part of) the name
]
buttons = { f8 = { param = "Bypass" }, f7 = { param = 12, mode = "momentary" } }
```

## Troubleshooting

- **Nothing happens.** Open the console (View > ReaScript console output) and look for `Chaos Control:` messages. They list the MIDI ports that were found. Set `[midi] input/output` in the config file to match your port names.
- **"cannot open MIDI input".** The port is still enabled in REAPER's MIDI preferences, or another program (such as DrivenbyMoss) is using it.
- **An action button does nothing.** The console names the action it couldn't find. Copy the action ID from REAPER's Action List (right-click > Copy selected action command ID).

## Project layout

Chaos Control is split into a DAW-independent core and one connector per DAW, so the same surface logic, config file and mappings can drive other DAWs (Ardour is planned).

| File | Contents |
|---|---|
| `core/src/daw.rs` | The `Daw` interface: everything the surface needs from a DAW |
| `core/src/surface.rs` | Surface logic: modes, banking, input handling, feedback |
| `core/src/mcu.rs` | X-Touch / Mackie protocol: button notes, faders, rings, meters, displays, colours |
| `core/src/config.rs` | Config file format and default bindings |
| `core/src/color.rs` | Track colour to strip colour matching |
| `core/src/midi_io.rs` | MIDI ports, with input passed to the DAW's main thread |
| `core/src/mock.rs` | An in-memory DAW the tests drive the surface against |
| `reaper/src/reaper_daw.rs` | REAPER connector: the `Daw` interface on top of REAPER's API |
| `reaper/src/lib.rs` | REAPER extension entry point and control surface callbacks |

To add a DAW, implement `chaos_core::Daw` for it and call `Surface::run` regularly.

Run the unit tests with:

```bash
cargo test
```
