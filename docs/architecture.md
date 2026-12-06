# limen-protocols architecture

The XML in `xml/` is the protocol. This page gives the overview; the model of each protocol in prose is in [window-management.md](window-management.md) and [materials.md](materials.md).

## Role

This repository is the contract between `limen` and everything that talks to it in ways standard Wayland does not cover. It changes together with both sides, so it is small, has no logic, and is the first repository a cross-cutting change touches.

## Layout

```
limen-protocols/
  Cargo.toml             crate `limen-protocols`; features `client` and `server`
  xml/
    limen-window-management-v1.xml
    limen-materials-v1.xml
    limen-pointer-position-v1.xml
                         limen-capture-v1.xml comes later
  src/
    lib.rs               generated bindings, `window_management`, `materials` and `pointer_position`
  docs/
    architecture.md
    window-management.md the model in prose: sequences, ownership, errors, what is deferred
    materials.md
  tests/
    lint.rs              every XML parses; every interface, request, event, argument and enum entry is documented
    features.rs          the crate builds with `client`, `server`, both and none
    roundtrip.rs         in-process server and client over a socketpair, one test per protocol
```

## The crate

`wayland-scanner` generates the bindings at compile time from the XML, the same way `wayland-protocols` does:

- `limen_protocols::window_management::{client, server}`
- `limen_protocols::materials::{client, server}`
- `limen_protocols::pointer_position::{client, server}`
- `limen_protocols::xml::{WINDOW_MANAGEMENT_V1, MATERIALS_V1, POINTER_POSITION_V1}`: the XML as strings.

The `client` feature builds on `wayland-client`, `server` on `wayland-server`; both take xdg-shell's `xdg_popup` from `wayland-protocols` (0.32.8 or later, the copy smithay uses). The version floors are the ones smithay 0.7.0 (and wayland-protocols 0.32.8, which smithay requires) declare: `wayland-client` 0.31.10, `wayland-server` 0.31.9, `wayland-backend` 0.3.10, `wayland-scanner` 0.31.6. Cargo then resolves `limen` (with smithay) and `limen-protocols` to one copy of each. `Cargo.lock` is not committed; the applications pin the versions.

## The protocols

### limen_window_management_v1

Between `limen` and the one window manager. Started from `river-window-management-v1` (MIT; its notice is kept in the XML) and adds motion, decorations in sync and layers.

| Object | Holds |
|---|---|
| `limen_window_manager_v1` | the global, at the version of the revision (`revision` error for any other); one client may bind it (`already_bound` error otherwise); the compositor's optional features (`capabilities`); the update sequence |
| `limen_window_v1` | a toplevel: app id, title, the client's pid, parent, size hints, content size, decoration hint, and for a WM that took over, what is kept of its node; the client's wishes (move, resize, maximize, fullscreen, minimize) arrive as events; the WM closes it, proposes a size, tells it its states |
| `limen_node_v1` | what is placed: targets for position, size, scale, opacity and a rounded clip; stacking; show and hide; motion parameters; the direct-positioning mode; or a group, whose position moves its members |
| `limen_decoration_v1` | a WM surface attached to a window, moving with it and resized in sync with it |
| `limen_shell_surface_v1` | a WM surface placed on its own through a node (overview backdrop, switcher) |
| `limen_view_v1` | a window's content shown a second time through a node of its own (switcher thumbnails) |
| `limen_output_v1` | an output: connector name and monitor identity, geometry, scale (exact, in 120ths), usable area, whether it is the primary one |
| `limen_layer_v1` | a layer-shell surface: what it is, where limen put it; the WM can override its position and hide it |
| `limen_seat_v1` | focus, key, pointer and gesture bindings, pointer operations for drags, keyboard layouts, Caps Lock and Num Lock, the shortcuts-inhibitor toggle, lid and tablet-mode switches |
| `limen_key_binding_v1` | one key binding: enable, disable, switches (while locked, past a shortcuts inhibitor), pressed, released |
| `limen_pointer_binding_v1` | one pointer binding: enable, disable, pressed, released |
| `limen_gesture_binding_v1` | one touchpad gesture binding: enable, disable, begin, update, end |
| `limen_workspace_v1` | a workspace of the WM as bars see it (capability `workspaces`): name, coordinates, states, capabilities, output; what bars ask of it (activate, deactivate, remove, assign). limen serves it as `ext-workspace-v1` |

Rules to keep:

- One update sequence: the compositor sends changes and `update_start`; the WM sends its changes and `update_finish`; all of them apply in one frame. River's split into manage and render sequences is not needed, because the compositor does the moving (the reasoning is in window-management.md).
- A target is where a node should end up; motion parameters (spring, timed curve or instant) say how it gets there. The compositor does the movement and never waits for the WM in its frame loop.
- Direct mode takes a node's position out of the motion while a drag or gesture lasts, and returns it with a velocity.
- A window and its decoration resize as one: the compositor holds the window's buffer with the new size until the WM has finished the update that reported it, in which the WM commits the redrawn decoration with `sync_next_commit`; both appear in the same frame. The hold has a timeout.

Differences from the first sketch of this page: the direct-positioning mode lives on the node, with the pointer motion that drives it on the seat; the client's move/resize/fullscreen wishes are events, not requests; bindings and shell surfaces are objects of their own; the resize sync holds the window's buffer rather than waiting for both sides to commit.

### limen_materials_v1

Between `limen` and any client that wants glass under its surface.

- `limen_material_manager_v1`: the global; tells clients whether high-contrast mode is on, and the colour regions are filled with then; from version 2, the compositor's optional features (`capabilities`, the same bits as the window manager's), which is how any client learns them.
- `limen_surface_materials_v1`: one per surface, holding a list of regions.
- `limen_material_region_v1`: one region, a rounded rectangle (fractional, `wl_fixed`) with an opacity, blur, refraction, frost, tint (colour and amount) and rim light; from version 3, the backdrop's saturation and vibrance and its luminance range (a ceiling and a floor). Double-buffered, applied on the surface's commit.
- `limen_material_group_v1` (version 4): regions of one surface drawn as one piece of glass.
- `limen_material_shader_v1` (version 5): a client's WGSL function the compositor draws a region with instead of the built-in material (`set_shader`, 128 `vec4` parameters per region, optionally an outline of the shader's own); privileged (sandboxed clients are refused with `failed`), limited and watched ([material-shaders.md](material-shaders.md)).

Regions are objects rather than one "set the list" request, so parameters can be added later as new requests without changing the existing ones. High contrast is the compositor's switch, not a parameter; the protocol only reports it.

### limen_pointer_position_v1

Between `limen` and trusted clients (never sandboxed ones) that need the pointer anywhere: a shell's wallpaper that follows it, a cursor trail drawn on a surface that takes no input (scaena's `cursor.x`). `limen_pointer_position_manager_v1.get_watch` makes a `limen_pointer_watch_v1`, which hears the outputs of the layout (`output(name, x, y, width, height)` each, then `outputs_done`, again whenever they change) and the pointer's `position(x, y, output, output_x, output_y)`: global and relative to the output it is on, at once and then only when it moved, at most once per frame period of the fastest output (the latest position), nothing while the session is locked. Nothing is sent and nothing is armed while no watch exists or while the pointer rests. Version 1.

### limen_capture_v1

Between `limen` and `victi-portal`. Lists what can be captured (outputs, windows), and delivers frames as dmabuf with damage. Restricted to the portal. Not written yet.

## Versioning

Until the first VictiDE release the protocols may change in incompatible ways, and the other repositories pin an exact revision of this one. After that release, the usual Wayland rule holds: a `v1` interface only grows, and a breaking change means `v2`.

From the sixth revision on, the interfaces of `limen_window_management_v1` carry the revision as their version (`window_management::REVISION`), so a compositor and a window manager of different revisions tell each other apart before anything else is said: the window manager sees the global's version in the registry and does not bind a lower one; the compositor refuses a bind at any version but its own with the `revision` error. The revisions before the sixth all had version 1, so either side of the sixth recognises them as "earlier". `limen_materials_v1` is compatible across revisions and grows the usual way (`since="2"`, `materials::VERSION`).

## Changelog

Revisions of the protocols before the first release. Each is incompatible with the one before, at version 1; the applications pin a revision. A new request, event or enum goes next to the messages it belongs with, not at the end of its interface, so the opcodes after it change; that is fine only because no revision promises compatibility with the one before.

### Materials version 6: paced shaders, more parameters (2026-12-06)

From the Vitreus look's glass (victi-session `docs/look-vitreus.md`): the Frame layout's slow ripple along the screen's edges reads the time, and an animated shader is drawn at the output's refresh rate for as long as it is shown; its outline could not read the time at all. And a body of more than 58 shapes, or one with a path, did not fit an outline's 128 parameters. Compatible; `limen_window_management_v1` is unchanged. The design: [material-shaders.md](material-shaders.md), "Version 6".

`limen_materials_v1`:

- Version 6 (`materials::VERSION`), on top of version 5; nothing new on the wire but an enum entry, so no opcode moves.
- `shader_flags.paced` (4), only with `animated`: the source declares `const MATERIAL_FPS: f32 = N;` (1 to 30); the time the shader reads is the frame's time rounded down to a multiple of 1/N s, and the compositor schedules frames for it at most N a second while it is shown, none while its output is off, it is locked away, off every output or covered. Without `MATERIAL_FPS`, with N out of range, or without `animated`: `failed`, never a protocol error.
- `fn material_time() -> f32`, supplied by the compositor (the time `MaterialIn` has), callable from `material_outline` too. In the crate: `materials::shader::TIME`, in `CHECK_STUBS`, reserved; `TIME_STANDS` for a client that sends such a shader to a compositor of version 5.
- 256 parameters a region of version 6 (`materials::shader::PARAMETERS_V6`; `parameters(version)`; `PARAMETERS` stays 128, what version 5 has, so a client built before version 6 sends no index a region of version 5 refuses): `set_parameter` and `set_parameter_colour` take indices to 255; a region of version 5 keeps 128 (index 128 or more `invalid_parameter`). `MATERIAL_PARAMETERS` is 256 in the interface: a shader on a region of version 5 reads the parameters past 127 as 0.
- A region of version 6 whose shader declares `material_outline` draws nothing while that shader is not used (failed, switched off), instead of the built-in material in its box: the box is not the shape the client meant (the Frame's box is the whole screen). A destroyed shader's regions draw the built-in material, as before.

### Within the sixth revision: window effects (2026-12-06)

Effects the compositor draws on windows of any client, chosen by the window manager from the person's rules (limen's `docs/window-effects.md`). Compatible: added at the ends of interfaces behind a capability bit, and as new interfaces only a window manager that knows them creates, so limen and window managers of the sixth revision from before work with these in any pairing (`tests/features.rs`, `additions_within_the_revision_keep_opcodes`).

`limen_window_management_v1`:

- Capability `window_effects` (32).
- `limen_window_v1.get_effects(id)` and the interface `limen_window_effects_v1` (requests `destroy`, `set_corner_radius`, `set_shape_outset`, `set_shadow`, `set_blur`, `set_dim`, `set_color`, `set_shader`); `limen_window_v1` error `effects_exist`.
- `limen_window_manager_v1.create_window_shader(id, source, size, flags)` (enum `window_shader_flags`: `animated`) and the interface `limen_window_shader_v1` (request `destroy`; events `ready`, `failed`).

### Within the sixth revision: bars, taskbars, output details (2026-12-02); `limen_pointer_position_v1` version 1

From what pleamar shells and ordinary bars need on limen. Compatible: added at the ends of interfaces behind capability bits, so limen and window managers of the sixth revision from before work with these in any pairing.

`limen_window_management_v1`:

- Capabilities `workspaces` (4), `toplevel_management` (8) and `output_details` (16).
- `limen_window_manager_v1.enable_features(features)`: the WM asks for the events of `toplevel_management` and `output_details`.
- `limen_window_manager_v1.get_workspace(id, workspace_id)` and the interface `limen_workspace_v1` (requests `destroy`, `set_name`, `set_coordinates`, `set_state`, `set_capabilities`, `set_output`; events `activate_requested`, `deactivate_requested`, `remove_requested`, `assign_requested`), served by the compositor as `ext-workspace-v1`.
- `limen_window_v1.states.minimized` (128): told to taskbars (`wlr-foreign-toplevel-management`), not to the window; `limen_window_v1.taskbar_request(request, output)` with the enum `taskbar_request`.
- `limen_output_v1.transform`, `modes` and `mode`.

`limen_pointer_position_v1`, new, version 1: `limen_pointer_position_manager_v1` (`destroy`, `get_watch`) and `limen_pointer_watch_v1` (`destroy`; `output`, `outputs_done`, `position`). For trusted clients only.

### Materials version 5: shaders

For effects other than the built-in glass (liquid distortion, ripples, halftone, pixelation, chromatic aberration, grainy frost, other lighting, glass of any shape over other windows). Compatible; `limen_window_management_v1` is unchanged. The design and its limits: [material-shaders.md](material-shaders.md).

`limen_materials_v1`:

- Version 5 (`materials::VERSION`), on top of version 4. New requests at the end of their interfaces (no opcode moves).
- `limen_material_manager_v1.create_shader(id, name, source, size, flags)` and the `shader_flags` bitfield (`animated`, `pointer`): WGSL from a file descriptor, at most 64 KiB in limen.
- `limen_material_shader_v1`: `destroy`; events `ready` and `failed(message)`, exactly one of them in answer to `create_shader`, and `failed` once after `ready` when the compositor switches the shader off. Refusal is never a protocol error: a sandboxed client, too many shaders, a source that breaks a rule all get `failed`.
- `limen_material_region_v1.set_shader(shader)` (null: the built-in material), `set_parameter(index, x, y, z, w)` (binary32 bit patterns) and `set_parameter_colour(index, r, g, b, a)` (the protocol's colour encoding, given to the shader in linear light, premultiplied), 128 `vec4` slots; the `invalid_parameter` error for an index of 128 or more, `invalid_value` for a value that is not finite.
- The shader interface (`fn material(m: MaterialIn) -> vec4<f32>`, `backdrop`, `backdrop_blur`, `material_param`, and optionally `fn material_outline(p: vec2<f32>) -> f32`, the region's shape) as text in the crate: `materials::shader::INTERFACE` and `CHECK_STUBS`.

### Materials version 4: groups

From the shell's look: a bar island, a neck and a panel hanging from it drawn as one pane of glass. Compatible; `limen_window_management_v1` is unchanged.

`limen_materials_v1`:

- Version 4 (`materials::VERSION`), on top of version 3: a compositor at 4 has the backdrop's tone too. The new requests go at the end of their interfaces (no opcode moves).
- `limen_surface_materials_v1.get_group` and `limen_material_group_v1` (`destroy`): regions of one surface drawn as one piece of glass.
- `limen_material_region_v1.set_group(group, fillet)` and the `invalid_group` error: joining a group (or leaving it with null), melting into the members before it with a smooth union of width `fillet`; a group of another materials object is the error.
- The outline is the smooth union `smin(a, b, k) = min(a, b) − h²k/4`, `h = max(k − |a − b|, 0)/k`, folded over the members in drawing order; touching sides are joined without a seam; the first member's material is the group's, its version-3 tone included; at most 8 members, fillets up to 64, refraction limited by the largest member; same surface only (`materials.md`, "Groups").

### `limen_materials_v1` version 3

From the shell's look, which follows an earlier glass design for niri: legibility from dimming under the content rather than from a heavy tint, and a livelier backdrop. Compatible, materials only; the window-management revision stays the sixth.

- `limen_material_region_v1.set_saturation(saturation, vibrance)` (`since="3"`): the backdrop's saturation around its own luminance in linear light (0 to 2, clamped at 2) and vibrance (0 to 1), which lifts muted colours more.
- `limen_material_region_v1.set_luminance_range(floor, ceiling)` (`since="3"`): two grey levels, sRGB-encoded 32-bit values like the colours; the backdrop's luminance brought between theirs per pixel, with a soft knee on the sRGB lightness, white to exactly the ceiling and black to exactly the floor; before the tint and the rim light.
- Both go at the end of the interface (no opcode moves); defaults leave the backdrop as it is. A client knows the compositor draws them from the version it bound (3); no capability bit.

### Sixth revision

From metator's needs (its `docs/architecture.md`: "Settling", the place where it had to guess which proposal a commit answers, and the fractional-scale layout of the niri study), and scaena's (its `victi/runtime.md`, "Submenus": nested popups of a panel's menu kept off because no compositor said it takes them).

`limen_window_management_v1`:

- Every interface is at version 6, the revision. `limen_window_manager_v1.error.revision`: the global bound at another version than the compositor's revision (a window manager of an earlier revision binds version 1); the message names both. A window manager of this revision does not bind a global advertised below 6 and says that the compositor is older.
- `limen_window_manager_v1.capabilities(capabilities)` with the `capabilities` bitfield (`nested_popups`): the compositor's optional features, the first event after the bind.
- `limen_window_v1.propose_size(width, height, serial)` and `dimensions(width, height, serial)`: a serial of the window manager's choosing, reported back with the size that answers the proposal (the newest one whose configure the window acknowledged before that commit; 0 for a size of its own). `dimensions` is also sent when a commit answers a newer proposal with the size the window already had (not held).
- `limen_output_v1.scale(scale)` is a `uint` in 120ths (it was `fixed`, whose 1/256 steps do not hold 1.1 or 4/3); the compositor keeps output scales multiples of 1/120, so this is the scale it draws at, and integer logical coordinates on multiples of `120 / gcd(scale, 120)` from the output's position are whole physical pixels.

`limen_materials_v1`, compatible:

- Version 2: `limen_material_manager_v1.capabilities(capabilities)` (`since="2"`), the same bits as the window manager's, sent at bind before `contrast`, so that ordinary clients (scaena's panels and their menus) learn them; a client or compositor of version 1 has none.

It is incompatible with the fifth revision for the window manager: a window manager and a compositor must be of the same revision, and now they find out at bind with a message rather than by a broken message later. limen, metator and everything built on `limen-protocols` move to it together; materials clients of either version keep working with either compositor.

Not in it: "conditional selection" (no description of it was found in the repositories; the nearest is victi-shell's wish for a clipboard selection set "only if still empty", which would belong to a data-control extension rather than to window management).

### Fifth revision

From the shell's needs (victi-shell `docs/architecture.md`, "What the overlays need from elsewhere": the bar and the on-screen display showing Caps Lock and Num Lock while another client has the keyboard) and the window manager's bindings (keys that work on the lock screen or past a remote desktop's shortcuts inhibitor, the inhibitor toggle, the lid and tablet-mode switches).

`limen_window_management_v1`:

- `limen_seat_v1.keyboard_locks(locks)` with the `keyboard_locks` bitfield (`caps_lock`, `num_lock`): which locks are on, by xkb's indicators of the seat's keyboard state; sent after `keyboard_layout` in the seat's first update and on change, a change alone starting an update.
- `limen_key_binding_v1.set_switches(flags)` with the `switches` bitfield (`when_locked`, `not_inhibitable`): update state; a binding may trigger while the session is locked, within the compositor's rule that no binding takes a key the lock could need for a password (only chords with Ctrl, Alt or Super, or keys that type no character and are neither editing nor modifier keys; no input hold while locked), or past an active keyboard-shortcuts inhibitor; default 0, as before.
- `limen_seat_v1.toggle_shortcuts_inhibitor()`: update state; releases the active shortcuts inhibitor of the surface with keyboard focus (or activates again one released this way), kept per surface across focus changes until toggled again; ignored while locked or without an inhibitor.
- `limen_seat_v1.switch_toggled(kind, state)` with the `switch_kind` (`lid`, `tablet_mode`) and `switch_state` (`off`, `on`) enums: the lid and tablet-mode switches, once in the seat's first update for each switch a device has, then on every change; the compositor's own lid policy is unchanged.

It is incompatible with the fourth revision: a window manager and a compositor must be of the same revision. The new messages renumber the opcodes after them (the seat's requests after `get_gesture_binding`, its events after `keyboard_layout`), so either side built on the fourth revision fails on the other's messages. limen, metator and everything built on `limen-protocols` move to it together.

### Fourth revision (2026-12-01)

From metator's needs (its `docs/architecture.md`: touchpad scrolling of the strip, window swallowing) and the shell's (the bar's keyboard layout).

`limen_window_management_v1`:

- `limen_seat_v1.get_gesture_binding(kind, fingers, modifiers)` and `limen_gesture_binding_v1` (`enable`, `disable`; `begin(window, x, y)`, `update(dx, dy, dx_unaccelerated, dy_unaccelerated, scale, rotation)` with totals since begin, `end(cancelled, velocity_x, velocity_y)`), with the `gesture_kind` enum (swipe, pinch, hold): a bound gesture reaches no client; its events come with updates, merged between them.
- `limen_window_manager_v1.get_group` and `limen_node_v1.set_group` (with the `invalid_group` error): a node with only a position, added to its members' positions, so one direct position per update scrolls a strip and one `end_direct` hands it to a spring; destroying it folds its offset into its members.
- `limen_window_v1.pid(pid, uid, gid)`: the client's credentials, before the first update, not for sandboxed clients; X11 windows carry xwayland-satellite's.
- `limen_seat_v1.keyboard_layouts`, `keyboard_layout_name`, `keyboard_layout` and `set_keyboard_layout`: the keymap's layouts, the active one, switching.
- `limen_node_v1.set_output(output, area)` with the `confine_area` enum (output, usable area): a node (or every member of a group) drawn and hit only within that output, cut at its edge, popups excepted; for keeping a scrolling strip on its monitor.
- `limen_output_v1.primary`: whether the output is the primary one (the user's choice, else the one at the layout's origin), where the WM's first workspace and unplaced new windows go; sent first and on change.

### Third revision (2026-11-30)

From the window frames of metator (its `docs/architecture.md`, "What drawing needs from elsewhere") and the session wiring.

`limen_window_management_v1`:

- `limen_seat_v1.pointer_op_started(x, y)`: where an operation starts, the press of the held button, from which `pointer_op_motion` is measured (it was the pointer when the update was applied).
- `move_requested` and `resize_requested` carry `x, y`, where the drag starts.
- `start_pointer_op`: the surface under the pointer gets `wl_pointer.leave`, its implicit grab ends, the release reaches no client.
- `limen_window_v1.get_view` and `limen_view_v1` (with `get_node`): a window's content shown a second time, live, through a node; no input; drawn while the window has a buffer, whether its own node is shown or not; not while locked.
- `limen_window_v1.modal`, `icon`, `icon_image`: modal dialogs, the window's own icon (name, and copied images in a file descriptor).
- `limen_window_manager_v1.bell(window)`: the system bell.
- `limen_window_v1.set_tag` and `tag` (with the `invalid_tag` error): a string of the WM's own kept with the window and told to the next WM.
- `sync_next_commit`: a synced decoration commit that waits for its buffer (explicit sync, implicit fences) keeps the window's buffer held until it is ready.

### Second revision (2026-11-29)

From the first integration of limen, metator and scaena and the questions of limen's implementer.

`limen_window_management_v1`:

- `limen_output_v1.name` (the connector, `DP-1`, `HEADLESS-1`) and `limen_output_v1.identity` (make, model, serial number; each may be null), sent once, so a WM can remember outputs.
- `limen_window_v1.current_node` and `current_clip`: what a previous WM (or the fallback policy) left of a placed window's node (targets of position, box size, scale, opacity, clip, and whether it is shown), in the first update.
- `limen_seat_v1.focused_window`: the window keyboard focus is on, in the first update.
- `window` events come in stacking order, bottom to top (placed windows first), so a WM that takes over learns the order without restating it.
- A node starts shown even if the previous WM hid it; motion parameters of a new node object start at the default.
- A new node goes on top when its `get_node` takes effect, in request order, before stacking requests on it later in the same update.
- Destroying a node: earlier requests of the update still apply, direct mode ends with velocity 0, and `get_node` may be made again at once.
- Destroying a window, output, seat or layer object before it is gone: not announced again to that WM.
- When creation requests take effect: nodes with the next `update_finish`; decorations, shell-surface roles and bindings at once.
- Focus: a focused window is activated in its next configure, gets the keyboard once it has a buffer; `hide` does not move focus.
- Key bindings: only the completing key is withheld, modifiers reach the client; which modifiers count (xkb effective without lock and mod2) and which are consumed (`XKB_CONSUMED_MODE_XKB`).
- Timeouts: holds a few hundred milliseconds, unresponsive several seconds; what bounds a commit held by `sync_next_commit`.
- The layer namespace is how a WM tells layer surfaces apart.
- `limen_seat_v1.set_pointer_tracking` and `pointer_window`: the window under the pointer, a change of which starts an update (focus follows mouse).
- `limen_pointer_binding_v1.pressed` carries the window under the pointer and the pointer's position.
- `limen_window_v1.activation_requested(seat)` for an accepted xdg-activation request, and `urgent` for one that is not.
- `start_pointer_op` with no button held sends `pointer_op_release` at once.
- `limen_decoration_v1.get_popup` and `limen_shell_surface_v1.get_popup`: WM surfaces as parents of xdg_popups (with an `invalid_popup` error); the bindings now use xdg-shell from `wayland-protocols`.
- `minimize_requested`: limen does nothing by itself.

`limen_materials_v1`:

- `set_rounded_rect` takes `wl_fixed` coordinates and sizes.
- `limen_material_region_v1.set_opacity`, multiplied with the node's opacity.
- `contrast` carries the high-contrast fill colour; every region is filled with that one colour.
- Colour space and transfer of every colour and amount; what frost (roughness, no grain), refraction (depth and width, clamped to half the smaller side), blur (σ, clamped to 64) and rim light (linear white) mean; regions larger than the surface are cut, not reshaped; values beyond a limit are clamped, not errors.

### First revision

The protocols as first written for milestone 1.

## First milestone

`limen_window_management_v1` with windows, nodes with a position and size target and springs, one decoration per window in sync, outputs, the layer geometry of the bar and key bindings. `limen_materials_v1` with the rounded rectangle, blur and tint (limen now draws every parameter). No capture protocol yet. The exact subset is listed in window-management.md; everything else in the XML is specified so the WM can be written against it, and limen accepts it before it implements it.

## Decided since the first sketch

- Layers are part of the window-management protocol. limen arranges them by the layer-shell rules and reports the result; the WM may override positions and hide them.
- The material parameter set and its units (materials.md).

## Open

- How window rules that assign a material to an application window are expressed. Until then: a decoration below the window, with a material region.
- Touch in direct mode, direct mode for scale and opacity (a pinch into the overview), and an event for settled motion.
