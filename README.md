# Greybox

[Português (Brasil)](README.pt-BR.md)

**Greybox is a free 3D editor built only for blockouts:** the grey, rough version of a
map you make to test its size and flow before any art goes in. Draw blocks, rooms,
walls, fences, stairs, doors and windows straight in the 3D view, and export to FBX,
GLB, glTF, OBJ or RBXM (Roblox Studio).

- **Quick to build with:** drag and let go to place a piece; a radial wheel, a key for
  every tool, yellow lines and snapping that line things up.
- **Doors and windows** that open the wall, stop at the depth you want or come as a
  solid piece, with flat, arched or pointed tops.
- **Walls and fences** drawn point by point that you can bend, restyle and close later.
- **A preset brush:** hold the mouse and sweep to scatter trees, rocks or anything you saved.
- **Blender-style editing:** G, R, T, mesh editing, bevel, loop cut and knife, with a
  W A S D camera.
- **Weather, shading, music and animations** to make it nice to work in, all optional.
- **Light:** one small native program written in Rust, for Windows, macOS and Linux.
- **In English and Brazilian Portuguese.**

![3D view](docs/3d.png)
![Floor plan view](docs/plan.png)

## Download

These links always give the latest version:

| System | File | How to open |
| --- | --- | --- |
| Windows 10/11 | [greybox-windows-x86_64.exe](https://github.com/sqzee1/greybox/releases/latest/download/greybox-windows-x86_64.exe) | run it; there is nothing to install |
| macOS 11+ (Apple Silicon and Intel) | [greybox-macos-universal.zip](https://github.com/sqzee1/greybox/releases/latest/download/greybox-macos-universal.zip) | unzip and drag **Greybox** to Applications |
| Linux (x86_64) | [greybox-linux-x86_64.tar.gz](https://github.com/sqzee1/greybox/releases/latest/download/greybox-linux-x86_64.tar.gz) | extract and run `./greybox` |

Older versions and what changed in each are on the [Releases page](https://github.com/sqzee1/greybox/releases).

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

On Linux the sound needs the ALSA headers to build (`alsa-lib` on Arch,
`libasound2-dev` on Debian and Ubuntu).

Requires OpenGL 3.3 or newer. On Linux it runs on both Wayland and X11.
Pushing a `v*` tag makes GitHub Actions build all three systems and publish a release.

## The interface

The 3D view fills the window and everything else floats over it.

- **Bottom:** the dock, with the transform tools, every piece you can draw, the preset
  library and the build wheel. Click the tool in use to put it away. The options of the
  piece (height, thickness, wall style, color...) show up right above it.
- **Top left:** the menu, the explorer switch and the file name; next to them the union
  and grouping actions, the grid, angle and collide switches, and the view mode.
- **Top right:** the 3D · Plan · Front · Side switch, wireframe, model parts, weather,
  music and export.
- **Left:** the explorer with the scene tree (O hides it; drag its right edge to resize).
- **Right:** the properties of whatever is selected. It is not there when nothing is.
- **Bottom right, if you turn them on:** what the keys do right now, and the statistics
  of the scene (**Settings → General**).
- **Axis gizmo:** click X, Y or Z to look along that axis; click it again to go back
  to 3D.

## The build wheel

![Build wheel](docs/wheel.png)

Hold **Space**, point at a piece and let go. A quick tap on Space picks the last piece
again. **Presets** and **Favorites** open a wheel of their own that stays open: click to
pick, click the center (or Esc) to go back. Right-click a piece in any wheel to keep it
in the favorites.

**F3** (or Ctrl+K) searches every command and option by name and runs it.

Hold **Z** for the view wheel: shading, wireframe, shadows, views and weather. A quick
tap on Z still switches the wireframe.

![A block landing](docs/placing.png)

Pieces drop into place and settle, with a ring and some dust where they land; rooms,
stairs and presets put themselves together piece by piece. Parts glide to where they are
moved, turned, scaled or put back by undo, and the hole of a cut follows the mouse live.
It is all drawn over the scene and never changes it. **Settings → View and effects**
has the speed of the animations, from very slow to fast, and a switch to turn them off.

## Weather, shading and music

![Weather and shading](docs/atmosphere.png)

Press **L** (or the sun button) for the atmosphere window.

- **Weather:** day, dusk, haunted night, dawn, autumn, snow, rain, fog, desert, tropical,
  petals and nebula. Each one changes only the atmosphere: the color of the sky, the
  light, the fog and what floats or falls in the air. It is only for the editor, exported
  files do not change. Off brings back the plain background of the theme.
- **Shading:** normal, cel (flat bands of light with ink outlines), flat (just the
  colors) and x-ray (see through everything).
- **Music:** ten calm tracks to build to, and your own: put `.ogg`, `.mp3` or `.wav`
  files in `~/.config/greybox/music` (there is a button that opens it). Music and
  interface sounds have separate volumes; drag the sounds to zero to silence them.

## Wireframe and shadows

- **Wireframe** (Z, the cube button at the top right or **View → View Mode**) draws the
  edges of every polygon over the parts, so you can see exactly how a union or a cut
  was split up. The grid texture steps aside while it is on.
- **Shadows and soft shading** (on by default, **View → View Mode**): the sun casts soft
  shadows, corners and the places where parts meet get a gentle shade, and far parts
  fade a little into the background. On a slow computer, turn it off to get the plain
  lighting back.

![Wireframe](docs/wireframe.png)

## Language

The interface comes in **English** (the default) and **Português (Brasil)**. Choose it in
**File → Settings and Shortcuts → General → Language**; it changes right away.

## Controls

The shortcuts below are the defaults. All of them can be changed in
**File → Settings and Shortcuts** (Ctrl+,): click a shortcut and press the new key.
Each action accepts two shortcuts, and the menus and tooltips then show whatever you
picked.

![Shortcut editor](docs/shortcuts.png)

**Camera**

| Action | Control |
| --- | --- |
| Look around | hold the right mouse button and move |
| Fly | W A S D, Q down, E up (Shift = slow) |
| Zoom | mouse wheel |
| Camera speed | hold the right mouse button and scroll the wheel |
| Pan the view | middle mouse button |
| Get close to the selection | F (glides there; with the animations off it goes straight) |
| Toggle 3D / floor plan | V (or the 3D · Plan · Front · Side buttons) |

**Move, rotate and scale, as in Blender**

| Action | Control |
| --- | --- |
| Move · rotate · scale | G · R · T, then move the mouse; click confirms, right-click or Esc cancels |
| Lock to an axis | X, Y or Z during it; Shift + the axis locks the other two |
| Exact value | type the number during it |
| Ignore or use the grid | hold Ctrl during it |
| Duplicate and move | Shift+D |
| Repeat the last one | Shift+R |
| Mirror | Ctrl+M, then X, Y or Z |
| Rotate 90° · tilt 90° | Ctrl+R · Ctrl+T |
| Nudge one step of the grid | arrows, PageUp and PageDown |
| Smaller · larger grid | [ · ] |
| Grid on and off · what to snap to | Shift+Tab · Ctrl+Shift+Tab |

T scales because S flies backwards.

**Building**

| Key | Tool |
| --- | --- |
| 1 | Block: drag the base and let go |
| 2 | Wall or fence, point by point; press 2 again for the next style |
| 3 | Preset library |
| 4 · 5 | Room (four walls, floor and ceiling optional) · Floor |
| 6 · 7 | Stairs · Ramp: drag in the direction of the climb |
| 8 | Door or window |
| 9 | Preset brush |
| 0 | Hole: drag a rectangle on any face |
| Ctrl+1–4 | Select · Move · Scale · Rotate tools, with arrows, spheres and rings |
| Shift+Space | wheel with those four |

- **Building on top of things:** the base goes on whatever is under the mouse: the
  ground, the top of a part or the side of a wall (it then grows out of the wall).
- **Stairs and ramps** drawn up to a platform stop at its side, as tall as it is.
- **Yellow lines** show when the sides or the middle line up with another part. Hold
  **Alt** to ignore them.
- **Height:** letting go of the mouse places the piece at the height of the bar. To
  change it, hold **Ctrl** while you draw and move the mouse. It works for blocks, walls,
  rooms, floors, stairs and ramps, and in Subtract mode it sets how deep the cut goes.
  The key can be changed in the settings.
- **Balls on the faces** of the selected part pull that face. Hold **Shift** before
  pulling and a new block comes out of it.

**Walls and fences**

![Walls and fences](docs/walls.png)

Click point by point. Click the first point to close the wall all around; Enter,
right-click or the last point again finishes it, and Backspace takes back the last point.
There are five styles: stone wall, fence, plain wall, low wall and battlements. Starting
at the loose end of a wall goes on from there.

The wall stays one piece you can change later: select it and pull its **white balls** to
move the points, or a **blue diamond** (or double-click the wall) to make a new one. Del
takes out the point you picked. Style, height, thickness, the space between posts and
closing it all around are in the properties, and its doors and windows stay in place.

**Doors, windows and holes**

![Doors and windows](docs/doors.png)

Doors and windows are one tool (8): on the floor of a wall it is a door, higher up it is a
window. The top can be flat, arched or pointed.

- **Negate on:** it opens the wall. **Goes through** opens it to the other side; turn it
  off to say how deep it goes.
- **Negate off:** it is a solid door or window, with its frame, set in the wall. Tick
  Negate later and it becomes the opening, and the other way around.

Drag one to slide it along its wall or drop it on another one, closing the old hole. The
balls change its size, Del closes it, and its measures are in the properties. Hold Alt to
ignore them and reach the part behind. For a hole of any other shape, see
[Union and cutting](#union-and-cutting).

![Moving a window to another wall](docs/move-window.png)

**Following a turned part:** hold **C** with the mouse over a part and whatever you are
doing takes that part's rotation, however it was turned or tilted:

- a door or window is cut square to the part instead of standing upright;
- blocks, walls, rooms, floors, stairs, ramps and presets are drawn on the face under
  the mouse, along the part's own edges;
- a part being dragged turns to match the one under it and rests on that face.

The grid then starts at that part's corner, so things line up with its edges. Let go of
the key and the next piece is straight again. **N** keeps it on all the time.

![Walls and a window following turned parts](docs/align.png)

**Mesh editing**

![Mesh editing](docs/mesh.png)

**Tab** goes in and out of the mesh of the selected part. There the keys are Blender's:

| Action | Shortcut |
| --- | --- |
| Vertices · edges · faces | 1 · 2 · 3 |
| Pick · add · pick the loop | click · Shift + click · Alt + click |
| Move · rotate · scale | G · R · T (G twice slides along the edges) |
| Extrude · inset | E · I |
| Bevel edges · vertices | Ctrl+B · Ctrl+Shift+B |
| Loop cut · knife | Ctrl+R · K |
| Fill · bridge · connect | F · B · J |
| Merge · delete | M · X (each opens a menu) |
| Subdivide · everything joined | Ctrl+Shift+D · L |

While editing a mesh, E extrudes: fly up with the right mouse button held.

**Editing**

| Action | Shortcut |
| --- | --- |
| Undo / redo | Ctrl+Z / Ctrl+Y |
| Copy, cut, paste, duplicate in place | Ctrl+C / X / V / D |
| Select all / nothing / the opposite | Ctrl+A / Alt+A / Ctrl+I |
| Select what is behind | click again at the same place |
| Leave a copy behind | Shift + drag |
| Hide / hide the rest / show again | H / Ctrl+H / Alt+H |
| Rename | F2 or double-click in the explorer |
| Group as model / ungroup | Ctrl+G / Ctrl+U |
| Union / separate | Ctrl+J / P |
| Subtract mode / negate / subtract | K / Ctrl+Shift+N / Ctrl+Shift+X |
| Open a union to change its parts and cuts | double-click it, Esc to finish |
| Enter a model to edit one part | double-click the model, Esc to leave |
| Select one part of a model without entering it | Alt + click |
| Model parts mode: every click selects the part, not the model | M (or the button next to Wireframe); Alt + click then picks the whole model |
| Delete | Del or X |
| Save / open / new / export | Ctrl+S / Ctrl+O / Ctrl+N / Ctrl+E |
| Save the selection as a preset | Ctrl+P |
| Build wheel / last piece | hold Space / tap Space |
| View wheel / wireframe | hold Z / tap Z |
| Search commands | F3 |
| Weather and music | L |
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

1. Select a part, several parts or a model and use **Save selection** in the library
   (3), right-click in the scene, or press Ctrl+P.
2. Click the preset in the library or pick it in the build wheel. A preview follows the
   mouse, and its settings show up on the right.
3. Click in the scene to place it. It rests on the ground, on top of other parts or
   against a wall. R (or Ctrl+R) turns the preview by 90°.

Right-click a preset in the library to update, duplicate, delete it or add it to the
favorites. Each preset can vary on its own with every click:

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

### The brush

![Preset brush](docs/brush.png)

Press **9**, click the presets it should scatter in the library, then hold the mouse and
sweep over the scene. Pieces land on whatever is below them and never on top of each
other. Hold **Ctrl** (or turn on the eraser) to take out only what the brush painted.

- **Shift + mouse wheel** changes the size of the circle, **[** and **]** the density.
- The panel on the right has the gap between pieces, the range of sizes, how much they
  lean with the ground, random turns, growing in patches, and how often each preset
  comes up.
- Each sweep is one model, so it can be moved, hidden or deleted as a whole.

## Organizing

In the explorer you can rename items, drag parts into folders and models, hide them
(the dot on the right of the row) and lock them. A part's color and size are in the
properties panel. A **Folder** only organizes; a **Model** behaves like a single part, and
double-clicking it lets you go inside to work on a specific part.

## Union and cutting

- **Union** joins the selected parts into a single part.
- **Subtract mode** (K, or the switch over the dock): the blocks and ramps you draw cut
  what they go through, and the hole shows while you draw.
- **Negate** (Ctrl+Shift+N, or the checkbox in the properties): put a part into another
  one and negate it; it becomes a hole with its shape on the spot. Drag the hole to move
  it; the same key turns it back into a part. A part negated away from everything waits,
  in red, and cuts as soon as you drag it into something.
- **Subtract** cuts a hole in one click: put a part across the one you want to cut,
  select it and press Subtract. It bites its shape out of every part it runs into and
  goes away. With several parts selected, the last one you picked cuts the others.
- **Double-click** a part made with Union or Subtract to open it: its pieces come back,
  the cuts show up in red, and you can move, resize, delete or add pieces as usual.
  Press Esc (or **Done**) and they are joined again.
- **Separate** takes the union apart for good, giving back the original parts.
- **Doors and windows** make that cut straight into the wall, and the cut can be
  dragged somewhere else later.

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
window or a stairwell is open as soon as you insert the file. Arched and pointed doors
come out as a stack of thin Parts that follow the curve.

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

**View → Theme**: Graphite, Pentagon, Midnight, Carbon, Studio, Nord, Dracula, Gruvbox, Solarized,
Light and Paper. The choice is saved in `~/.config/greybox/config.json`
(`%APPDATA%\greybox\config.json` on Windows).

![Nord theme](docs/theme-nord.png)
![Light theme with the export window](docs/theme-light-export.png)

## Performance

- The window only redraws when something changes: when idle, CPU usage is zero. The dust
  of the weather keeps it redrawing a little; turn the dust off to get back to zero.
- OpenGL rendering with the parts batched into a few draw calls; the grid is computed
  in the shader, with no textures loaded.
- The shadow map is only redrawn when a part changes, and the soft shade only when the
  camera or a part moves. Both can be switched off in the view mode menu.
- Animated pieces leave the static batch while they move, so nothing else is rebuilt.
- Undo only stores what changed, so the history takes almost no memory.

## Tests

```sh
cargo test
```

Covers solid cutting/union, doors, walls and the brush, the shortcuts (conflict-free
defaults, rebinding and saving), preset randomization, reading the generated RBXM with Rojo's library
(`rbx_binary`), and writes an example scene in every format to `target/export_test/`.

## Credits

The build wheel, the layout, the placing animations, the way doors, walls and the brush
work, the weather, the interface sounds and the low-poly cards come from
[Pentagon Builder](https://github.com/ItsDeimox/pentagon-builder) by Deimox, a map editor
for Godot, rewritten here in Rust. Its code is under the MIT license
([copy](assets/LICENSE-pentagon-builder.txt)).

The music and two of the sounds (the stretching ones) are **for non-commercial use only**
and may not be redistributed on their own; see
[LICENSE-MUSIC.txt](assets/music/LICENSE-MUSIC.txt) and
[LICENSE-SFX.txt](assets/sounds/LICENSE-SFX.txt). To build without them:

```sh
cargo build --release --no-default-features
```
