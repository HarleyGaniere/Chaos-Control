# Chaos Control

Chaos Control is a native REAPER extension, written in Rust, that drives a Behringer X-Touch in Mackie Control (MC) mode. It replaces DrivenbyMoss for this controller.

What it does:

- **Full-resolution faders.** Faders use all 14 bits in both directions and follow REAPER's own fader curve, so a position on the X-Touch matches the same position on screen. Volume changes go to the motors as soon as REAPER reports them. While your hand is on a fader, REAPER stops pushing it, so the motor doesn't fight you. Fader touch also works with REAPER's Touch and Latch automation.
- **Scribble strip colors.** Each strip takes the nearest of the X-Touch's 8 colors to its track color. You can tune the matching, set colors per track name, and pick colors for plugin and send modes.
- **Correct button map.** The defaults follow the labels printed on the X-Touch (see the table below). You can rebind any button.
- **Your own bindings.** A button can run any REAPER action (including SWS and ReaScript actions), open or close a named plugin, or switch a plugin parameter. Each plugin can have its own page of encoders and buttons.
- **Editor window.** Set up buttons, plugin pages and colors in a window, opened from REAPER. Settings are saved to a text file that the surface reloads straight away. Typos in hand edits are reported in the editor's Settings tab and don't stop the surface.
- **Added like any other surface** in Preferences > Control/OSC/Web, with its own MIDI port settings.
- **Reconnects automatically** when the X-Touch is unplugged or switched off.

## 1. Set up the X-Touch

1. Hold **Select** on channel 1 while you switch the X-Touch on.
2. Set the mode to **MC** and the interface to **USB**, then confirm.
3. Scribble strip colors need a recent X-Touch firmware. If the strips stay white, update the firmware from Behringer's website.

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

Chaos Control writes its messages to `chaos-control.log` in the REAPER resource folder, not REAPER's console, so no window pops up. The editor's Settings tab shows the latest ones, including `connected (...)` when it finds the X-Touch. On first start the extension creates `chaos-control.toml` in the REAPER resource folder.

### Smoother faders and automation

REAPER updates control surfaces at the rate set in **Preferences > Control/OSC/Web > Control surface display update frequency** (15 Hz by default). Fader motors and recorded fader automation are smoother at 30 to 60 Hz.

## Editor

The editor is a window for changing the settings without editing text. Open it with the **Open editor** button in the surface's settings (Preferences > Control/OSC/Web, double-click the Chaos Control entry), or run the action **Chaos Control: Open editor** from the Action List. You can give that action a keyboard shortcut or put it on an X-Touch button.

- **Buttons:** the X-Touch's buttons in their printed groups. Click one and choose what it does: its default, nothing, a built-in function, a REAPER action, or opening a plugin. Switch to "With Shift held" for the Shift layer. REAPER actions show their names ("REAPER: Toggle metronome"), and **Search REAPER actions…** finds any action by typing part of its name.
- **Plugin pages:** build a page of encoders and buttons for a plugin. You pick parameters from the plugin's real parameter names, with a search box. Chaos Control saves the names of each plugin you open on the X-Touch to `chaos-control-plugins.toml`, so open a plugin once with the Plug-in button and it appears in the lists. Parameters a page uses that the plugin doesn't have are marked with ⚠.
- **Colors:** strip colors for uncolored tracks, plugin mode and send mode; color rules by track name; and fine-tuning of the color matching.
- **General:** MIDI port names, encoder step sizes (slow and fast) for plugin values, jog wheel steps, meters and the time display.
- **Settings:** light, dark, or follow the system; automatic saving; and the presets folder.

Changes are saved as you make them, and the X-Touch picks them up within a second. You can turn that off in Settings and save with Ctrl+S instead. The editor changes only the values you edited, so comments in the file are kept. You can still edit the file by hand; a commented copy is in [`config/chaos-control.toml`](config/chaos-control.toml).

The editor uses the Breeze look: your KDE color scheme and font when KDE is running, Breeze colors and the desktop font elsewhere. "Follow the system" tracks the light/dark setting of KDE, GNOME and other desktops through the XDG desktop portal.

REAPER action names come from REAPER itself: opening the editor from REAPER saves the action list to `chaos-control-actions.tsv`. If you start the editor some other way, it knows only the actions the defaults use.

### Presets

A preset is one plugin page in its own `.toml` file. Presets live in `chaos-control-presets` in the REAPER resource folder, or another folder you choose in Settings. Subfolders group them.

In the Plugin pages tab:

- **Create presets folder** creates it and copies in the bundled presets.
- **Load preset…** adds a preset's page, replacing a page with the same name. "Load all FabFilter presets" loads a whole subfolder.
- **Save page as preset** writes the selected page to **My presets** inside the presets folder.

Your presets and the bundled ones are kept apart:

- **My presets** holds the presets you save. Updates never touch it. Your preset for a plugin takes priority over the bundled one: **Load all** uses yours, and the bundled one is marked "(bundled)" in the menu.
- **The bundled folders** (such as `FabFilter`) update themselves. Each time the editor starts, it copies in new bundled presets and replaces older copies. If you edited a bundled file by hand, your version is moved into My presets first, so nothing is lost. Presets saved at the top of the folder by earlier versions are moved into My presets too. A bundled preset you delete stays deleted. **Update bundled presets** in Settings does the same on demand.

Loaded pages live in `chaos-control.toml`, so deleting a preset file doesn't remove its page. A page that is still an unchanged older version of a bundled preset shows **Use latest preset**, which brings it up to date. Pages you changed, and plugins with a preset in My presets, don't show it.

The bundled presets use Shift for a second layer:

- **Pro-Q 3:** F1–F8 switch bands 1–8 on and off; Shift+F1–F8 add a band (press again to remove it).
- **Pro-MB, Saturn 2:** F1–F6 switch bands on and off; Shift+F1–F6 solo them.
- **Presets with F8 = bypass:** hold Shift+F8 to hear the plugin bypassed, for quick A/B.

Bundled presets (in [`presets/`](presets/)): FabFilter Pro-Q 3, Pro-C 2, Pro-L 2, Pro-MB, Pro-DS, Pro-G, Pro-R, Pro-R 2, Saturn 2, Timeless 3, Volcano 3, Simplon, Micro, One and Twin 3. Their parameter names follow FabFilter's naming but haven't all been checked against every plugin version. Load one, open the plugin once on the X-Touch, and fix anything marked ⚠ by picking the right parameter.

When several pages match a plugin, the one with the longest name wins, so a "Pro-R 2" page is used for Pro-R 2 even when a "Pro-R" page exists.

## Default controls

| Control | Function |
|---|---|
| Faders 1-8 / Main | Track volume / master volume |
| Encoders | Depends on mode: pan, width, send level or plugin parameter. Hold Shift for fine steps. |
| Encoder push | Reset to the default (center pan, 100% width, 0 dB send, or the plugin page's `default`) |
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

Without a page in the config, all parameters are shown in order, 8 per page. Build a page in the editor's **Plugin pages** tab, or add a `[[plugin]]` page to the file, to choose which parameters appear, in what order, with short labels, ring styles, step sizes, reset values, a strip color, and buttons for that plugin only:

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
shift_buttons = { f8 = { param = "Bypass", mode = "momentary" } }   # hold Shift+F8 to A/B
```

### Tidy steps

Turning an encoder moves a plugin parameter in tidy steps of the value the plugin shows: -15.0, -15.5, -16.0 dB rather than -15.0, -15.6, -16.2 dB. Turning faster takes bigger steps. By default:

| Values in | Turning slowly | Turning fast |
|---|---|---|
| dB | 0.5 dB | 3 dB |
| % | 1 % | 10 % |
| Hz | 2 % of the value: 10 Hz at 1 kHz | 25 %: 250 Hz at 1 kHz |
| ms, s | 2 % of the value: 1 ms at 100 ms | 25 % |
| Other (ratio…) | 2 % of the value | 25 % |

Steps that are a % of the value are rounded down to 1, 2.5 or 5 (…, 10, 25, 50, 100, 250, …), so values land on round numbers like 1240 Hz or 4550 Hz. In between slow and fast, steps grow smoothly through the same round sizes. Hold Shift for a fifth of the slow step.

How fast counts as fast is set in the editor's General tab (6 ticks per second and below is slow, 30 and above is fast). Bigger steps for fast turns can be turned off there too. Volume and send encoders speed up the same way.

Knobs that end in text, such as "-INF dB" or "Off", go there when you turn past the last number. Parameters that show only words or note values, such as "Bell" or "1/4", step as before.

Step sizes can be set in three places, the most specific winning:

1. **One encoder:** **Tidy step · fast** in its row (`snap` and `snap_fast` in the file). It's a step in the plugin's own units, or 0 for plain steps.
2. **One plugin:** **Step sizes for this plugin** above its encoders (`steps` in the file).
3. **Everything else:** the General tab.

```toml
[[plugin]]
name = "Pro-Q 3"
steps = { hz = { slow = 1, fast = 25 } }                      # finer frequency steps
encoders = [
  { param = "Band 1 Gain", snap = 0.1, snap_fast = 1 },       # 0.1 dB slow, 1 dB fast
  { param = "Ratio", snap = 0 },                              # plain 0..1 steps
]
```

The bundled presets use this: frequencies on Pro-Q 3, Volcano 3, Simplon, Micro, One, Twin 3 and Timeless 3 move 10 Hz at 1 kHz slowly and 250 Hz fast; ratios on Pro-C 2, Pro-G and Pro-MB move 0.1 slowly and 1 fast; Pro-L 2's gain and output move 0.1 dB slowly and 1 dB fast.

`shift_buttons` are the page's functions while Shift is held. A button without one does its global Shift function, or else its page function. In the editor, switch the page buttons to "With Shift held" to set them.

## Troubleshooting

- **Chaos Control isn't in the Control/OSC/Web list.** The extension didn't load. Check that the file in `UserPlugins` is named `reaper_chaos_control` with the right extension, and restart REAPER.
- **Nothing happens.** Look at the messages in the editor's Settings tab (or `chaos-control.log` in the REAPER resource folder). They list the MIDI ports that were found. Pick the ports in the surface's settings, or set them in the editor's General tab.
- **"cannot open MIDI input".** The port is still enabled in REAPER's MIDI preferences, or another program (such as DrivenbyMoss) is using it.
- **An action button does nothing.** The messages in the editor's Settings tab name the action it couldn't find. Copy the action ID from REAPER's Action List (right-click > Copy selected action command ID).

## Project layout

Chaos Control is split into a DAW-independent core and one connector per DAW, so the same surface logic, config file and mappings can drive other DAWs (Ardour is planned).

| File | Contents |
|---|---|
| `core/src/daw.rs` | The `Daw` interface: everything the surface needs from a DAW |
| `core/src/surface.rs` | Surface logic: modes, banking, input handling, feedback |
| `core/src/mcu.rs` | X-Touch / Mackie protocol: button notes, faders, rings, meters, displays, colors |
| `core/src/config.rs` | Config file format and default bindings |
| `core/src/color.rs` | Track color to strip color matching |
| `core/src/midi_io.rs` | MIDI ports, with input passed to the DAW's main thread |
| `core/src/mock.rs` | An in-memory DAW the tests drive the surface against |
| `reaper/src/reaper_daw.rs` | REAPER connector: the `Daw` interface on top of REAPER's API |
| `core/src/plugin_cache.rs` | Remembers plugin parameter names for the editor |
| `reaper/src/lib.rs` | REAPER extension entry point |
| `reaper/src/surface_bridge.rs`, `reaper/cpp/` | Registration in Control/OSC/Web and the control surface callbacks |
| `reaper/src/dialog.rs` | The settings dialog (MIDI ports, Open editor) |
| `reaper/src/editor.rs` | The "Open editor" action |
| `editor/src/` | The editor app |
| `presets/` | Bundled plugin page presets |
| `core/src/action_list.rs` | REAPER action names saved for the editor |

To add a DAW, implement `chaos_core::Daw` for it and call `Surface::run` regularly.

Run the unit tests with:

```bash
cargo test
```
