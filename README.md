# Greybox

A 3D modeler built only for **blockouts**: put maps together quickly out of grey blocks,
with a prototype grid texture, Roblox Studio-style controls and export to FBX, GLB,
glTF, OBJ and RBXM.

![3D view](docs/3d.png)
![Floor plan view](docs/plan.png)

## Download

Ready-made builds for Windows, macOS and Linux are on the
[Releases page](https://github.com/sqzee1/greybox/releases/latest):

| System | File | How to open |
| --- | --- | --- |
| Windows 10/11 | `greybox-windows-x86_64.exe` | run it; there is nothing to install |
| macOS 11+ (Apple Silicon and Intel) | `greybox-macos-universal.zip` | unzip and drag **Greybox** to Applications |
| Linux (x86_64) | `greybox-linux-x86_64.tar.gz` | extract and run `./greybox` |

The builds are not signed. On Windows, SmartScreen may ask for confirmation:
click *More info → Run anyway*. On macOS, the first time, right-click the app,
choose *Open* and confirm (or run `xattr -cr "/Applications/Greybox.app"`).

## Building from source

Build it with Rust (stable). The result is a single executable with no installer:
`target/release/greybox` on Linux and macOS, `greybox.exe` on Windows 10/11.

```sh
cargo run --release                                   # Linux, macOS or Windows
cargo build --release --target x86_64-pc-windows-gnu  # .exe from Linux (needs mingw-w64)
```

To show up in the Linux app launcher:

```sh
install -m755 target/release/greybox ~/.local/bin/greybox
rsvg-convert -w 256 -h 256 assets/greybox.svg -o ~/.local/share/icons/hicolor/256x256/apps/greybox.png
# plus a ~/.local/share/applications/greybox.desktop with Exec, Icon=greybox and StartupWMClass=greybox
```

Requires OpenGL 3.3 or newer. On Linux it runs on both Wayland and X11.
Pushing a `v*` tag makes GitHub Actions build all three systems and publish a release.

## The interface

- **Left:** the palette. Every piece you can draw sits there as a tile (shapes,
  structure, openings); click one and its options show up right below. The **Presets**
  tab is next to it.
- **Top:** the transform tools, union and grouping actions, and on the right the grid,
  angle and collide switches.
- **Right:** the explorer with the scene tree and, under it, the properties of
  whatever is selected.
- **Viewport:** the 3D · Plan · Front · Side switch with the wireframe button next to
  it, and the axis gizmo in the corner (click X, Y or Z to look along that axis; click
  it again to go back to 3D).

## Wireframe and shading

- **Wireframe** (Z, the cube button in the viewport or **View → Wireframe**) draws the
  edges of every polygon over the parts, so you can see exactly how a union or a cut
  was split up. The grid texture steps aside while it is on.
- **Shadows and soft shading** (on by default, **View** menu): the sun casts soft
  shadows, corners and the places where parts meet get a gentle shade, and far parts
  fade a little into the background. On a slow computer, turn it off to get the plain
  lighting back.

![Wireframe](docs/wireframe.png)

## Language

The interface is in English by default. Brazilian Portuguese can be chosen in
**File → Settings and Shortcuts → General → Language**.

## Controls

The shortcuts below are the defaults. All of them can be changed in
**File → Settings and Shortcuts** (Ctrl+,): click a shortcut and press the new key.
Each action accepts two shortcuts, and the menus and tooltips then show whatever you
picked.

![Shortcut editor](docs/shortcuts.png)

**Camera (same as Roblox Studio)**

| Action | Control |
| --- | --- |
| Look around | hold the right mouse button and move |
| Fly | W A S D, Q down, E up (Shift = slow) |
| Zoom | mouse wheel |
| Camera speed | hold the right mouse button and scroll the wheel |
| Pan the view | middle mouse button |
| Focus the selection | F |
| Toggle 3D / floor plan | V (or the 3D · Plan · Front · Side buttons) |

**Tools**

| Key | Tool |
| --- | --- |
| 1 · 2 · 3 · 4 | Select · Move · Scale · Rotate (Ctrl+1–4 also work) |
| 5 | Block: drag a rectangle on the ground, on top of a part or on a wall (it then grows out of the wall) |
| 6 | Wall: click point by point; click the last point again, right-click or press Enter to finish |
| 7 | Room: drag a rectangle to get all four walls (floor and ceiling optional) |
| 8 · 9 · 0 | Floor (drag a rectangle) · Stairs and Ramp (drag in the direction of the climb) |
| palette | Door (click a wall) · Window (click anywhere on a wall, floor or ceiling) |

Every tool is a tile in the palette on the left; the keys above are just shortcuts.
The tiles without a default key can get one in the settings.

**Scale:** dragging a sphere resizes only that axis, with one part or with many
selected. Hold **Ctrl** to grow both sides at once and **Shift** to keep the
proportions (the whole selection grows or shrinks).

**Height with the mouse:** while drawing a block, room, floor, stairs, ramp or wall,
hold **Ctrl** and move the mouse: the base stays locked and the mouse pulls the height
instead. Release Ctrl to go back to adjusting the base. The key can be changed to Shift
or Alt in the settings.

**Windows:** a window opens wherever you click, at whatever height you like. To keep
them all at the same height, turn on "Fixed sill" in the tool options.

**Moving doors and windows:** with the Select tool (or the Door / Window tool), drag a
door or window that already exists: it slides along its wall, and dropping it on
another wall, floor or ceiling moves it there, closing the old hole. A door stays on
the floor. Click one to select it: its width, height and sill are in the properties
panel, and Del removes it. Esc while dragging puts it back; hold Alt to ignore the
openings and reach the part behind.

![Moving a window to another wall](docs/move-window.png)

**Following a turned part:** hold **C** with the mouse over a part and whatever you are
doing takes that part's rotation, however it was turned or tilted:

- a door or window is cut square to the part instead of standing upright;
- blocks, walls, rooms, floors, stairs, ramps and presets are drawn on the face under
  the mouse, along the part's own edges;
- a part being dragged turns to match the one under it and rests on that face.

The grid then starts at that part's corner, so things line up with its edges. Let go of
the key and the next piece is straight again. The key can be changed in the settings
(Tools → Follow the part under the mouse).

![Walls and a window following turned parts](docs/align.png)

**Editing**

| Action | Shortcut |
| --- | --- |
| Undo / redo | Ctrl+Z / Ctrl+Y |
| Copy, cut, paste, duplicate | Ctrl+C / X / V / D |
| Rotate 90° / tilt 90° | R / T |
| Follow the rotation of the part under the mouse | hold C |
| Rename | F2 or double-click in the explorer |
| Group as model / ungroup | Ctrl+G / Ctrl+U |
| Union / subtract / separate | Ctrl+Shift+G / Ctrl+Shift+X / Ctrl+Shift+U |
| Open a union to change its parts and cuts | double-click it, Esc to finish |
| Edit mesh (vertices, edges, faces) | M |
| Enter a model to edit one part | double-click the model, Esc to leave |
| Select one part of a model without entering it | Alt + click |
| Model parts mode: every click selects the part, not the model | G (or the button next to Wireframe); Alt + click then picks the whole model |
| Delete | Del |
| Save / open / new / export | Ctrl+S / Ctrl+O / Ctrl+N / Ctrl+E |
| Save the selection as a preset | Ctrl+P |
| Help | F1 |

Dragging a part with the Select tool slides it over other surfaces: the ground, the
tops of other parts and their sides too (hover over a wall's face and the part sticks
to it). With **Collide** turned on in the top bar, the part stops flush against its
neighbors instead of passing through them; turn it off to overlap parts on purpose.
Dragging over empty space does a box selection. Shift or Ctrl+click adds to the
selection.

![Collide against a wall](docs/collide.png)

## Presets

Presets are saved structures you can place again with one click.

1. Select a part, several parts or a model and use **Save selection as preset**
   (Presets tab, right-click in the scene, or Ctrl+P).
2. In the **Presets** tab, click the preset. A preview follows the mouse.
3. Click in the scene to place it. It rests on the ground, on top of other parts or
   against a wall. The rotate key (R) turns the preview by 90°.

Each preset can vary on its own with every click:

- **Random rotation:** up to how many degrees to each side, per axis; with "Step" set to
  90, only 90° turns come out.
- **Random size:** minimum and maximum factor per axis, or the same proportion on all
  three.
- **Random color:** hue, saturation and brightness variation.

The preview already shows the roll that will be placed; "Reroll" picks another one.
Presets are stored in `~/.config/greybox/presets.json` (`%APPDATA%\greybox\presets.json`
on Windows) and are shared by all projects. The app ships with a few examples (blue
block 8×8, crate, cover, rock and tree).

![Presets](docs/presets.png)

## Organizing

In the explorer you can rename items, drag parts into folders and models, hide them
(the dot on the right of the row) and lock them. A part's color and size are in the
properties panel. A **Folder** only organizes; a **Model** behaves like a single part, and
double-clicking it lets you go inside to work on a specific part.

## Union and cutting

- **Union** joins the selected parts into a single part.
- **Subtract** cuts a hole in one click: put a part across the one you want to cut,
  select it and press Subtract. It bites its shape out of every part it runs into and
  goes away. With several parts selected, the last one you picked cuts the others.
- **Double-click** a part made with Union or Subtract to open it: its pieces come back,
  the cuts show up in red, and you can move, resize, delete or add pieces as usual.
  Press Esc (or **Done**) and they are joined again.
- **Separate** takes the union apart for good, giving back the original parts.
- **Door** and **Window** make that cut straight into the wall, and the cut can be
  dragged somewhere else later.

The older two-step way still works: mark a part as negative (Edit menu or the
checkbox in the properties) and union it with another.

## Exporting

`File → Export` (Ctrl+E). In FBX, GLB, glTF and OBJ the scale multiplies the size:
`1` keeps 1 stud = 1 unit, `0.28` converts Roblox studs to meters. RBXM has no scale:
the map goes into Roblox 1:1, and each Greybox unit is 1 stud.

| Format | What comes out |
| --- | --- |
| FBX | binary 7.4, hierarchy, UVs, one material per color |
| GLB / glTF | glTF 2.0, hierarchy, UVs, one material per color |
| OBJ | geometry + an `.mtl` file |
| RBXM | a Model with anchored Parts and WedgeParts, with names, colors, folders and, optionally, the grid texture |

In RBXM, a union whose cuts are blocks lined up with the blocks they cut comes out
already cut: the solid is split into plain Parts around each hole, so a doorway, a
window or a stairwell is open as soon as you insert the file.

**Grid texture.** Roblox only shows images that were uploaded to Roblox, so the
texture cannot travel inside the file. Export once: `greybox-grid.png` is saved next
to the `.rbxm`. Upload it in Studio (Asset Manager → Images), copy its id and paste
it in **Grid texture (asset id)** in the export window. From then on every face
gets a `Texture` named `Grid`, 8 studs per tile, and the id stays saved.

RBXM limitations, because Roblox does not accept free-form meshes in this format:

- unions with a ramp or with a cut that is rotated against the part it cuts come
  out as a Model with the source parts (negative ones are red and translucent, with
  "(negative)" in the name), so you can redo the union in Studio;
- parts with an edited mesh come out as a Part the size of their bounding box.

It also works without opening the window:

```sh
greybox --export map.greybox map.fbx        # the format comes from the extension
greybox --export map.greybox map.glb 0.28   # third argument = scale (ignored for .rbxm)
greybox --export map.greybox map.rbxm --texture 123456789   # Roblox id of the grid image
```

## Themes

**View → Theme**: Graphite, Midnight, Carbon, Studio, Nord, Dracula, Gruvbox, Solarized,
Light and Paper. The choice is saved in `~/.config/greybox/config.json`
(`%APPDATA%\greybox\config.json` on Windows).

![Nord theme](docs/theme-nord.png)
![Light theme with the export window](docs/theme-light-export.png)

## Performance

- The window only redraws when something changes: when idle, CPU usage is zero.
- OpenGL rendering with the parts batched into a few draw calls; the grid is computed
  in the shader, with no textures loaded.
- The shadow map is only redrawn when a part changes, not when the camera moves, and
  the soft shade is one cheap pass per frame. Both can be switched off in the View menu.
- Undo only stores what changed, so the history takes almost no memory.

## Tests

```sh
cargo test
```

Covers solid cutting/union, the shortcuts (conflict-free defaults, rebinding and
saving), preset randomization, reading the generated RBXM with Rojo's library
(`rbx_binary`), and writes an example scene in every format to `target/export_test/`.
