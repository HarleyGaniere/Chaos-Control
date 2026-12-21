# Chaos Control

Chaos Control is a native REAPER extension, written in Rust, that drives a Behringer X-Touch in Mackie Control (MC) mode. It replaces DrivenbyMoss for this controller.

What it does:

- **Full-resolution faders.** Faders use all 14 bits in both directions and follow REAPER's own fader curve, so a position on the X-Touch matches the same position on screen. Volume changes go to the motors as soon as REAPER reports them. While your hand is on a fader, REAPER stops pushing it, so the motor doesn't fight you. Fader touch also works with REAPER's Touch and Latch automation.
- **Scribble strip colours.** Each strip takes the nearest of the X-Touch's 8 colours to its track colour. You can tune the matching, set colours per track name, and pick colours for plugin and send modes.
- **Correct button map.** The defaults follow the labels printed on the X-Touch (see the table below). You can rebind any button.
- **Your own bindings.** A button can run any REAPER action (including SWS and ReaScript actions), open or close a named plugin, or switch a plugin parameter. Each plugin can have its own page of encoders and buttons.
- **Editor window.** Set up buttons, plugin pages and colours in a window, opened from REAPER. Settings are saved to a text file that the surface reloads straight away. Typos in hand edits are reported in the REAPER console and don't stop the surface.
- **Added like any other surface** in Preferences > Control/OSC/Web, with its own MIDI port settings.
- **Reconnects automatically** when the X-Touch is unplugged or switched off.

## 1. Set up the X-Touch

1. Hold **Select** on channel 1 while you switch the X-Touch on.
2. Set the mode to **MC** and the interface to **USB**, then confirm.
3. Scribble strip colours need a recent X-Touch firmware. If the strips stay white, update the firmware from Behringer's website.

## 2. Build

Install Rust from https://rustup.rs. You also need a C++ compiler:

- Windows: Visual Studio Build Tools with "Desktop development with C++".
- macOS: Xcode Command Line Tools (`xcode-select --install`).
- Linux: a C/C++ compiler and the ALSA headers (`build-essential libasound2-dev` on Debian/Ubuntu, `gcc gcc-c++ alsa-lib-devel` on Fedora).

Then build:

```bash
cargo build --release
```

This builds two things: the REAPER extension and the editor app.

## 3. Install

Copy both built files into REAPER's `UserPlugins` folder. To find that folder, use **Options > Show REAPER resource path** in REAPER and open `UserPlugins` inside it.

| OS      | Built file                                     | Copy to `UserPlugins` as     |
|---------|------------------------------------------------|------------------------------|
| Windows | `target\release\reaper_chaos_control.dll`       | `reaper_chaos_control.dll`   |
| Windows | `target\release\chaos-control-editor.exe`       | `chaos-control-editor.exe`   |
| macOS   | `target/release/libreaper_chaos_control.dylib` | `reaper_chaos_control.dylib` |
| macOS   | `target/release/chaos-control-editor`          | `chaos-control-editor`       |
| Linux   | `target/release/libreaper_chaos_control.so`    | `reaper_chaos_control.so`    |
| Linux   | `target/release/chaos-control-editor`          | `chaos-control-editor`       |

The extension's file name must start with `reaper_`. REAPER skips extension files that don't.

## 4. Add the surface in REAPER

1. Restart REAPER.
2. Open **Options > Preferences > Control/OSC/Web** and click **Add**.
3. Choose **Chaos Control (Behringer X-Touch)** from the list.
4. Pick the X-Touch MIDI input and output, or leave them on "(from chaos-control.toml)". Don't also enable those ports under Preferences > MIDI Devices.
5. Click **OK**, then **Apply**.

On Windows the settings dialog isn't built yet: the ports come from `chaos-control.toml` (editor, General tab).

The console (View > ReaScript console output) shows `Chaos Control: connected (...)` when it finds the X-Touch. On first start the extension creates `chaos-control.toml` in the REAPER resource folder.

### Smoother faders and automation

REAPER updates control surfaces at the rate set in **Preferences > Control/OSC/Web > Control surface display update frequency** (15 Hz by default). Fader motors and recorded fader automation are smoother at 30 to 60 Hz.

## Editor

The editor is a window for changing the settings without editing text. Open it with the **Open editor** button in the surface's settings (Preferences > Control/OSC/Web, double-click the Chaos Control entry), or run the action **Chaos Control: Open editor** from the Action List. You can give that action a keyboard shortcut or put it on an X-Touch button.

- **Buttons:** the X-Touch's buttons in their printed groups. Click one and choose what it does: its default, nothing, a built-in function, a REAPER action, or opening a plugin. Switch to "With Shift held" for the Shift layer.
- **Plugin pages:** build a page of encoders and buttons for a plugin. You pick parameters from the plugin's real parameter names. Chaos Control saves the names of each plugin you open on the X-Touch to `chaos-control-plugins.toml`, so open a plugin once with the Plug-in button and it appears in the lists.
- **Colours:** strip colours for uncoloured tracks, plugin mode and send mode; colour rules by track name; and fine-tuning of the colour matching.
- **General:** MIDI port names, encoder step sizes, jog wheel steps, meters and the time display.

**Save** (Ctrl+S) writes `chaos-control.toml` and the X-Touch picks it up within a second. The editor changes only the values you edited, so comments in the file are kept. You can still edit the file by hand; a commented copy is in [`config/chaos-control.toml`](config/chaos-control.toml).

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

Without a page in the config, all parameters are shown in order, 8 per page. Build a page in the editor's **Plugin pages** tab, or add a `[[plugin]]` page to the file, to choose which parameters appear, in what order, with short labels, ring styles, step sizes, reset values, a strip colour, and buttons for that plugin only:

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

- **Chaos Control isn't in the Control/OSC/Web list.** The extension didn't load. Check that the file in `UserPlugins` is named `reaper_chaos_control` with the right extension, and restart REAPER.
- **Nothing happens.** Open the console (View > ReaScript console output) and look for `Chaos Control:` messages. They list the MIDI ports that were found. Pick the ports in the surface's settings, or set them in the editor's General tab.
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
| `core/src/plugin_cache.rs` | Remembers plugin parameter names for the editor |
| `reaper/src/lib.rs` | REAPER extension entry point |
| `reaper/src/surface_bridge.rs`, `reaper/cpp/` | Registration in Control/OSC/Web and the control surface callbacks |
| `reaper/src/dialog.rs` | The settings dialog (MIDI ports, Open editor) |
| `reaper/src/editor.rs` | The "Open editor" action |
| `editor/src/` | The editor app |

To add a DAW, implement `chaos_core::Daw` for it and call `Surface::run` regularly.

Run the unit tests with:

```bash
cargo test
```
