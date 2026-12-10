# limen_window_management_v1

The protocol between `limen` and the one window manager (`metator`). The XML in `xml/limen-window-management-v1.xml` is the protocol; this page explains the model behind it. It started from river's `river-window-management-v1` (MIT, copyright Isaac Freund; the notice is kept in the XML) and promises no compatibility with it.

## Objects

| Interface | Created by | What it is |
|---|---|---|
| `limen_window_manager_v1` | the global | the update sequence; announces windows, outputs, seats and layers |
| `limen_window_v1` | `manager.window` event | a toplevel: what the client says about itself, and what the WM tells it |
| `limen_node_v1` | `window.get_node`, `shell_surface.get_node`, `view.get_node`, `manager.get_group` | what is placed: targets, motion, stacking, clip, direct mode; or a group of nodes |
| `limen_decoration_v1` | `window.get_decoration` | a WM surface attached to a window (frame, title bar, shadow) |
| `limen_shell_surface_v1` | `manager.get_shell_surface` | a WM surface placed on its own (overview backdrop, switcher) |
| `limen_view_v1` | `window.get_view` | a window's content shown a second time (a switcher thumbnail) |
| `limen_window_effects_v1` | `window.get_effects` (capability `window_effects`) | effects drawn on a window of any client: rounded corners, shadow, blur behind, dim, colour, a shader |
| `limen_window_shader_v1` | `manager.create_window_shader` (capability `window_effects`) | a WGSL window shader, shared by any number of windows |
| `limen_output_v1` | `manager.output` event | an output: connector name, monitor identity, geometry, scale, usable area |
| `limen_layer_v1` | `manager.layer` event | a layer-shell surface of some client (the bar) |
| `limen_seat_v1` | `manager.seat` event | keyboard focus, bindings, pointer operations, keyboard layouts and locks, the shortcuts-inhibitor toggle, lid and tablet-mode switches |
| `limen_key_binding_v1` | `seat.get_key_binding` | keysym + modifiers (+ switches: while locked, past an inhibitor) → pressed / released |
| `limen_pointer_binding_v1` | `seat.get_pointer_binding` | button + modifiers → pressed / released |
| `limen_gesture_binding_v1` | `seat.get_gesture_binding` | touchpad swipe, pinch or hold + fingers + modifiers → begin / update / end |

### Requests and events

- **limen_window_manager_v1**: requests `stop`, `destroy`, `update_finish`, `update_dirty`, `get_shell_surface`, `get_group`, `exit_session`, `enable_features`, `get_workspace`, `create_window_shader`; events `capabilities`, `finished`, `update_start`, `window`, `output`, `seat`, `layer`, `session_locked`, `session_unlocked`, `bell`.
- **limen_window_v1**: requests `destroy`, `set_decoration_mode`, `close`, `propose_size`, `set_states`, `get_node`, `get_decoration`, `get_view`, `set_tag`, `get_effects`; events `closed`, `identifier`, `pid`, `app_id`, `title`, `parent`, `size_hints`, `dimensions`, `decoration_hint`, `current_node`, `current_clip`, `tag`, `activation_requested`, `urgent`, `modal`, `icon`, `icon_image`, `move_requested`, `resize_requested`, `maximize_requested`, `unmaximize_requested`, `fullscreen_requested`, `exit_fullscreen_requested`, `minimize_requested`, `capture_identifier`.
- **limen_window_effects_v1**: requests `destroy`, `set_corner_radius`, `set_shape_outset`, `set_shadow`, `set_blur`, `set_dim`, `set_color`, `set_shader`.
- **limen_window_shader_v1**: request `destroy`; events `ready`, `failed`.
- **limen_node_v1**: requests `destroy`, `set_position`, `set_size`, `set_scale`, `set_opacity`, `set_clip`, `show`, `hide`, `place_top`, `place_bottom`, `place_above`, `place_below`, `set_group`, `set_output`, `set_motion_spring`, `set_motion_timed`, `set_motion_instant`, `begin_direct`, `set_direct_position`, `end_direct`; event `direct_started`.
- **limen_decoration_v1**: requests `destroy`, `set_offset`, `get_popup`, `sync_next_commit`.
- **limen_shell_surface_v1**: requests `destroy`, `get_node`, `get_popup`, `sync_next_commit`.
- **limen_view_v1**: requests `destroy`, `get_node`.
- **limen_output_v1**: request `destroy`; events `removed`, `wl_output`, `name`, `identity`, `geometry`, `scale`, `usable_area`, `primary`.
- **limen_layer_v1**: requests `destroy`, `set_position`, `clear_position`, `show`, `hide`; events `closed`, `namespace`, `output`, `layer`, `keyboard_interactivity`, `geometry`.
- **limen_seat_v1**: requests `destroy`, `focus_window`, `focus_shell_surface`, `focus_layer`, `clear_focus`, `get_key_binding`, `get_pointer_binding`, `get_gesture_binding`, `toggle_shortcuts_inhibitor`, `set_pointer_tracking`, `set_pointer_regions`, `set_key_remaps`, `start_pointer_op`, `end_pointer_op`, `set_keyboard_layout`; events `removed`, `wl_seat`, `focused_window`, `pointer_position`, `pointer_window`, `pointer_region`, `window_interaction`, `shell_surface_interaction`, `pointer_op_started`, `pointer_op_motion`, `pointer_op_release`, `keyboard_layouts`, `keyboard_layout_name`, `keyboard_layout`, `keyboard_locks`, `switch_toggled`, `key_panic`.
- **limen_key_binding_v1**: requests `destroy`, `enable`, `disable`, `set_switches`; events `pressed`, `released`.
- **limen_pointer_binding_v1**: requests `destroy`, `enable`, `disable`; events `pressed`, `released`.
- **limen_gesture_binding_v1**: requests `destroy`, `enable`, `disable`; events `begin`, `update`, `end`.

## Revisions and capabilities

Every interface of the protocol has the version of its revision (6 for the sixth; the five before all had version 1). Both sides must speak the same revision, and they find out at bind, before any other message:

| Compositor | Window manager | What happens |
|---|---|---|
| revision 6 | revision 6 | the WM binds version 6; `capabilities`, then the first update |
| revision 6 | revision 5 or earlier | the WM binds version 1; limen posts `revision` ("limen speaks revision 6 … the window manager bound version 1 …"), logs it and sends nothing else; the WM's connection ends with that message |
| revision 5 or earlier | revision 6 | the registry advertises version 1; the WM does not bind and exits saying that the compositor is older (binding at 6 would be a `wl_registry` error without that explanation) |

limen and metator come in one release and are upgraded together; the check is for the moment a running session has one old and one new binary (a window manager restarted after the upgrade under the compositor that was already running).

`capabilities(bits)` is the first event after the bind: features a compositor of this revision may or may not have, so a window manager (and, through `limen_material_manager_v1.capabilities`, any client) can use them without risking a protocol error. Unknown bits are ignored. `nested_popups`: an `xdg_popup` may be the parent of another whatever the root of the chain (a toplevel, a layer surface, a decoration or shell surface of the WM), nested grabs included; limen has it. `pointer_regions`: `limen_seat_v1.set_pointer_regions` and `pointer_region` (below); a compositor without the bit does not know the request, so a WM makes it only with the bit (they were added within the sixth revision, as a capability, rather than as a seventh: no version changes; they are the last request and the last event of `limen_seat_v1`, so every other message keeps its opcode, and a WM and a limen of the sixth revision from before work together as they did). It is a window manager's feature and is not told through `limen_material_manager_v1.capabilities`.

Three more were added the same way within the sixth revision (2026-12-02), for bars and taskbars of other projects (waybar, `lswt`, `wlrctl`, pleamar shells) on limen. Each is a window manager's feature, not told to other clients:

- `workspaces`: `limen_window_manager_v1.get_workspace(id, workspace_id)` and `limen_workspace_v1` (below, "Workspaces for bars").
- `toplevel_management`: limen serves the windows as `wlr-foreign-toplevel-management-unstable-v1`; the `minimized` bit (128) of `limen_window_v1.set_states` tells taskbars a window is minimized (never passed to the window); and, once the WM asked with `enable_features`, a taskbar's requests come as `limen_window_v1.taskbar_request(request, output)` (`activate`, `close`, `minimize`, `unminimize`, `maximize`, `unmaximize`, `fullscreen` with the output it names, `unfullscreen`), which the WM answers as its own bindings would; limen does nothing by itself, not even close. A WM that did not enable it hears them as its windows' own requests (`maximize_requested`, …, `activation_requested` for activate and for unminimizing a minimized window), and limen passes `close` to the window.
- `output_details`: once the WM asked with `enable_features`, each `limen_output_v1` says `transform` (a `wl_output.transform` value), `modes` (every mode the backend offers: width, height, refresh in mHz and flags, int32 each, 1 the preferred one) and `mode` (the current one), at once and on every change, before an `update_start`.

One more, 2026-12-06, the same way, for effects on other programs' windows (limen's `docs/window-effects.md`):

- `window_effects` (32): `limen_window_v1.get_effects(id)` (the last request of `limen_window_v1`), `limen_window_manager_v1.create_window_shader(id, source, size, flags)` (the last request of the manager), and the new interfaces `limen_window_effects_v1` and `limen_window_shader_v1` (below, "Window effects"). It needs no `enable_features`: its only events are on `limen_window_shader_v1`, which only a WM that knows them makes. A WM without the bit makes none of the requests (metator then sends opacity, which is the node's, and nothing else); a WM of before never makes them.

One more, 2026-12-09, the same way, for a look's effects at limen's hooks (limen's `docs/animation-shaders.md`, "A look's effects"):

- `effect_hooks` (64): `limen_window_manager_v1.switch_effect(output, dx, dy)` (the last request of the manager) asks limen to draw the next switch of workspace on that output through the look's `workspace` effect, its windows as they are now going and those the update shows coming, from the direction `dx, dy` (each -1, 0 or 1); sent before the update that hides and shows them. `limen_window_v1.set_effect_hooks(hooks)` (update state; every bit set until the WM says otherwise) says which hooks apply to the window, bit n for the hook of index n (open, close, resize, minimize, restore, to_workspace, focus, workspace, lock, unlock, move, post); `limen_window_v1.effect_transition(hook, dx, dy)` (3 minimize, 4 restore, 5 to_workspace; applied at once) says why the window is about to be hidden or shown, so that limen draws it leaving or coming. Once the WM enabled the bit with `enable_features`, the event `effect_hooks(hooks)` says which hooks have an effect ready (at once and on every change: a look applied, a pipeline made, an effect switched off over its budget); a WM draws its own switch for a hook not in it. A WM without the bit makes none of these requests and gets no event; limen then draws open, close, resize, focus, lock, unlock, move and the post-process by itself, as for any window.

`enable_features(features)` (any time) is the WM's side: events added within a revision go only to a WM that says it knows them, since a WM built before them would read them as a protocol error. Of these, `toplevel_management`, `output_details` and `effect_hooks` need it; `workspaces` does not (its events go only to the workspace objects the WM made). The new requests and events are at the end of their interfaces, so no opcode moved: limen and metator of 0.2.4 and those of this change work together in any pairing (an older WM never sees the bits it does not know used).

## The update sequence

There is one kind of sequence, the **update**:

1. limen sends every change since the last update as events (new windows, titles, new content sizes, outputs, layer geometry, a triggered binding, pointer motion during a drag), then `update_start`.
2. The WM makes the requests it wants (targets, motion, focus, proposed sizes, bindings, decoration offsets), then `update_finish`.
3. limen applies everything from that update at once, together with one frame. New targets start moving in that frame; proposed sizes and states go out to the windows as configures.
4. When something new happens, back to 1. The WM can ask for an update with `update_dirty` when something limen does not know about (a timer, a shell command) should change the state.

limen sends state events only between `update_finish` and the next `update_start`, so the WM's picture of the world does not change while it is working on an update. There is never more than one update in flight.

Requests marked "update state" in the XML may only be made inside an update. Making one outside is the `sequence_order` error on the manager. Object creation (`get_*`), destructors, `stop`, `update_dirty` and `exit_session` may be made at any time.

When a created object takes effect:

| Request | Takes effect |
|---|---|
| `window.get_node`, `shell_surface.get_node`, `view.get_node` | with the next `update_finish` (the current update's, if one is in progress); a never-placed window then goes on top of the stacking order, in the order of the `get_node` requests, before any stacking request made on it later in that update |
| `window.get_decoration` | at once: the decoration is drawn with the window from its surface's first commit with a buffer, at offset 0, 0 until `set_offset` applies. To show a new decoration together with an update, commit its first buffer after `sync_next_commit` |
| `manager.get_shell_surface` | the role at once; the surface is shown once its node has taken effect and it has a buffer |
| `manager.get_group` | with the next `update_finish`, like a node |
| `seat.get_key_binding`, `seat.get_pointer_binding`, `seat.get_gesture_binding` | at once, but disabled until an `enable` is applied |

Destroying a node object (`node.destroy`) leaves the node where it is: requests made on it earlier in the same update still apply at `update_finish`, a direct mode ends with velocity 0, and `get_node` may be made again at once (also in the same update); the new object continues from the node's state.

### Why one sequence and not river's two

river splits the loop into a *manage* sequence (state that goes to windows: sizes, focus) and a *render* sequence (state that only affects the picture: positions, stacking), because in river the WM itself must reposition everything once the windows have answered with their new sizes, in the same frame, to be frame-perfect.

In limen the compositor does the moving. The WM sets a target and the motion parameters once and limen gets the node there; when the window answers a proposed size later, the box follows the new size with the size motion. So there is nothing that has to be re-sent per frame, and the one remaining case where the WM must react to a new size in the same frame — redrawing a decoration — is handled by holding the window's buffer (below). One sequence is simpler for both sides, and the river split can still be added in a v2 if it turns out to be needed.

### What limen holds back, and what it never waits for

limen never waits for the WM inside its frame loop: while an update is in progress it keeps presenting frames with the previous state and keeps running motion going. It holds back only these, each for at most a compositor-defined timeout (limen: 300 ms each), after which the held state is released as if the update had finished:

- **The first configure of a new window**, until the update that announced it is finished, so the window opens at the size and with the states the WM chose.
- **A window buffer with a new size**, until the update that reported it with `dimensions` is finished. That gives the WM the chance to redraw the decoration at the new size; see "Resizing a window and its decoration as one".
- **Input after a triggered binding**, until the update that reported it is finished, so the WM can change focus or bindings without racing later key presses.

If the WM does not finish an update within a much longer timeout (limen: 10 s), limen posts `unresponsive` and disconnects it, releasing everything held.

A commit held by `sync_next_commit` has no timeout of its own: it applies with `update_finish`. If the client never commits, `update_finish` is the `no_commit` error; if it never finishes the update, the unresponsive timeout ends the update and the commit is applied then. The window buffer the decoration is meant to match is held only for the buffer hold time, so with a slow WM the window's new buffer shows first and the decoration follows.

## Nodes, targets and motion

A node is a window (with its popups and decorations) or a shell surface. Its **box** is a position and a size in global logical coordinates. The WM sets targets:

| Request | Target | Notes |
|---|---|---|
| `set_position` | top-left corner of the box | for a window, the content's corner; decorations sit around it |
| `set_size` | box size | `0×0` (default): follow the size the content commits |
| `set_scale` | scale factor around the box's top-left | the window keeps its size, only the picture scales (overview) |
| `set_opacity` | 0 to 1 | the node as a whole, decorations included |
| `set_clip` | rounded rectangle relative to the box | clips content only, not decorations or popups |

and how each property gets there:

- `set_motion_spring(properties, stiffness, damping_ratio)`: a damped spring with unit mass; damping ratio 1 is critical. Springs keep their velocity when a target changes mid-way, so a retarget is smooth.
- `set_motion_timed(properties, duration, x1, y1, x2, y2)`: a fixed duration along a CSS-style cubic Bézier. A retarget starts again from the current value.
- `set_motion_instant(properties)`: no motion.

`properties` is a bitfield of `position`, `size`, `scale`, `opacity` and `clip`. Motion parameters are node state like the targets: they apply to target changes in the same update (whatever the order of the requests) and later ones, and a motion already under way keeps its parameters until its target changes. A property's first value is applied without motion, since there is nothing to move from. In reduced-motion mode limen may replace any motion with an instant change or a short fade.

The WM should think of a node's box as "where it should end up", and of motion as "how it gets there". Layouts in metator return rectangles and never animate.

### Size: proposed vs target

A window has two sizes the WM can influence:

- `limen_window_v1.propose_size` tells the client what size to be. The client picks its own size (a terminal rounds to its cell grid) and limen reports it with `dimensions`, with the proposal's serial (below).
- `limen_node_v1.set_size` sets the box on screen.

The normal case for a window is to use only `propose_size` and leave the box following the content: when the new buffer arrives, the box moves from the old size to the new with the size motion. An explicit box size is for special cases; whenever the box and the committed size differ, limen fits the content (and its decorations) into the box by scaling, which is fine for a moment of motion and blurry if it stays.

### Which proposal a size answers

A client slower than the WM may answer proposal *N* after *N + 1* has gone out, and on sizes alone the WM cannot tell a late answer from the window's own choice: proposals of 500 and 800 px are outstanding and the window commits 790; a client rounding to cells of 10 px answered the newest (follow it), one with an untold minimum of 790 answered the first and will answer 800 next (wait). So `propose_size(w, h, serial)` carries a serial of the WM's choosing (non-zero, new for each proposal, a counter is enough), and `dimensions(w, h, serial)` says which proposal the committed size answers:

- limen remembers, for each configure it sends a window, the newest proposal made so far (the configure carries that size); a proposal that changes nothing the window was last told sends no configure, and its serial then stands for that last configure if the window has not acknowledged it yet;
- on a commit of a buffer, the serial is the one recorded with the newest configure the window acknowledged since its previous commit of a buffer (commits without a buffer in between do not count), 0 if it acknowledged none (a size of its own) or the configure carried no proposal of this WM (before its first, or one of an earlier WM);
- `dimensions` is sent when the size changes (the buffer held, as before) and also when a commit answers a newer proposal with the size the window already had (not held), so a proposal the window could not take is answered too.

The WM follows a size whose serial is its newest proposal's or 0, and takes an older serial as a late answer (what the window draws now, not something to propose back). There is no history to keep and nothing to expire.

### Stacking

All nodes are in one stacking order, changed with `place_top`, `place_bottom`, `place_above` and `place_below`. A new node starts at the top, put there when its `get_node` takes effect, in request order and before stacking requests on it later in the same update. A node of a window that was placed before keeps its place. Within one update, `window` events come in stacking order, bottom to top (placed windows first, in their order, then never-placed ones in the order they appeared), so a WM that binds later learns the existing order from the order of announcement and need not restate it. Layer surfaces are outside it: background and bottom layers below every node, top and overlay layers above. To show a fullscreen window over the bar, the WM hides the bar's layer (`limen_layer_v1.hide`).

### Direct mode

For a drag or a gesture the WM takes a node's position out of the springs:

1. A binding or `move_requested` arrives; the WM calls `seat.start_pointer_op` and `node.begin_direct` in one update.
2. limen freezes the node where it is drawn in that frame and sends `direct_started(x, y)`, and `pointer_op_started(x, y)`: where the drag starts, the point of the press that began it (the button still held). The surface that had the pointer gets `wl_pointer.leave` and its implicit grab ends, so neither the motion nor the release of the drag reach a client.
3. During the drag, limen sends `pointer_op_motion(dx, dy)` (total motion from the start point, merged between updates) in each update; the WM answers with `set_direct_position(start + delta)`. Each position appears in the frame its update is applied in. Because the start is the press, not the pointer when the operation began, the grabbed point stays under the pointer even if the pointer moved while the WM was starting the operation.
4. On release limen sends `pointer_op_release(velocity_x, velocity_y)` with its estimate of the pointer's velocity. The WM decides where the window lands, and in one update calls `set_position` (the landing target), `end_direct(velocity_x, velocity_y)` and `seat.end_pointer_op`. A spring starts from the last direct position with that velocity, so the window keeps its momentum.

Only the position is in direct mode; other properties keep following their targets. `direct_state` is the error for direct requests in the wrong state.

### Groups: many nodes in direct mode at once

Scrolling a strip of columns with a touchpad moves every window of the strip by the same amount, every frame. With nodes alone that is one `set_direct_position` per window per update, and every window's `end_direct` must carry the same velocity in the same update. A **group** is the smallest thing that removes that: `manager.get_group` makes a `limen_node_v1` that has a position and nothing else (no box, nothing drawn, not in the stacking order), and `node.set_group(group)` puts a node into it. A member is drawn at its own position plus the group's; both move with their own motion, so the group's position is the strip's scroll offset, moved by the group's spring, timed curve or direct mode exactly as a node's. The whole strip scrolls with one request per update, and lands with one `end_direct`:

1. A gesture binding's `begin` arrives; the WM calls `group.begin_direct` and gets `direct_started(x, y)`.
2. Each `update` (totals since begin) is answered with `group.set_direct_position(x + dx, y)`.
3. At `end` the WM picks the column to land on, calls `group.set_position(landing)` and `group.end_direct(velocity_x, 0)`: the group's spring starts with the fingers' velocity, so the strip keeps its momentum.

Members keep their own targets and motion; a window opening in the middle of a scroll joins the group with its position in strip coordinates. Joining or leaving changes neither the node's own position nor the group's, so the WM sets the position that is right in the new frame of reference in the same update (a node that leaves a group at offset −800 with own position 1000 jumps from 200 to 1000 unless the WM gives it 200). Destroying a group, and the WM going away, folds the group's offset into its members (value, target and velocity), so nothing jumps and a fling under way finishes. A group in a group is `invalid_group`; the other node requests on a group are accepted and change nothing.

### Confining a node to an output

`node.set_output(output, output | usable_area)` draws the node only inside that output's area (or its usable area, below the bar), and lets it take input only there; null removes it. Set on a workspace strip's group it confines every column: a column scrolled past the monitor's edge is cut there and is visible on no other monitor, at rest, under a spring and in direct mode alike, which a clip on each node cannot do while the compositor animates the positions. A member's own confinement and its group's both apply. Content, subsurfaces, decorations and their glass are confined; popups are not (a window menu near the edge must stay whole). Confined-away parts are drawn nowhere, hide nothing, take no input and do not make the window enter the other output; a window confined away entirely gets frame callbacks as a hidden one does. Window captures show the whole window. Views take their own `set_output` through their node. It follows the output's area as it changes; an output that left the layout confines to nothing until the WM sets another.

The request names an output rather than a rectangle because what a WM wants is "this monitor" (or "what the bar leaves of it"), and that must follow mode, scale and position changes without the WM restating it.

Considered and not chosen: a `scroll` request on the output (too specific: the overview's grid and a workspace switch move other sets of nodes), a group interface of its own (it would repeat the node's motion and direct-mode requests and `direct_started` one by one), node parents in general (nesting, scale and opacity inheritance: more than a strip needs; a group can grow into that later).

## Decorations

A decoration is a WM surface attached to a window with `window.get_decoration(surface, below | above)`. It is part of the window's node: it moves, scales, fades and stacks with it and is not clipped by `set_clip`. `set_offset` places it relative to the top-left corner of the window's content (negative offsets for a frame that surrounds the window). Drawing order inside a window node, bottom to top: decorations below (in creation order), the content and its subsurfaces, decorations above, popups.

### Resizing a window and its decoration as one

They are surfaces of two processes. The sequence:

1. The WM proposes a size in an update.
2. The client commits a buffer with its new size. limen holds that buffer (it keeps showing the old one) and sends `dimensions(w, h)` and `update_start`.
3. The WM redraws the decoration for `w × h`, calls `decoration.sync_next_commit`, commits the decoration surface, and calls `update_finish`.
4. limen shows the window's new buffer and the decoration's new buffer in the same frame.

If the WM takes too long, limen shows the window's buffer anyway after its timeout and the decoration catches up.

A synced decoration commit may wait for its buffer to be ready (an explicit-sync acquire point, `wp_linux_drm_syncobj_surface_v1`, or a dmabuf's implicit fence): then limen keeps holding the window's new buffer after `update_finish` until that commit is ready, so the two still appear in the same frame. The window's buffer hold time bounds this as well.

### Popups of WM surfaces

A decoration or a shell surface can be the parent of an `xdg_popup` (a window menu, a tooltip on a title bar, a switcher's context menu), as with layer-shell: the WM makes the popup with a null parent, calls `decoration.get_popup(popup)` or `shell_surface.get_popup(popup)`, and then commits the popup. The anchor rectangle is relative to that surface; limen keeps the popup inside the output as the positioner allows. The popup is drawn with the node (moving, scaling and fading with it, above all of the node, not clipped); input on a decoration's popup counts as input on the window. A popup that already has a parent is `invalid_popup`. Committing the decoration is required after `sync_next_commit` and before `update_finish` (`no_commit` error). The same sync is available to shell surfaces.

### Views

`window.get_view` makes a `limen_view_v1`: the window's content (and subsurfaces, not decorations or popups) drawn once more, live, from the same buffers, placed through a node of its own in the one stacking order. With an explicit box size (`set_size`) the content is scaled to fill the box, so the WM keeps the aspect by choosing the box. To show a view inside a shell surface (a thumbnail in the switcher's card), the WM stacks the view's node above the shell surface's node at the shell surface's position plus an offset, in the same update and with the same motion. A view never takes input, is drawn whether or not the window's own node is shown (a minimized window keeps a live thumbnail) but only while the window has a buffer, is not drawn while the session is locked, and appears in output captures like any node; window captures show the window only.

This is the smallest thing that fits the node model: no new geometry, a view node has every property and motion of a node, and the WM composes it with its own surfaces through stacking.

## What a window says about itself

`pid` gives the process, user and group id of the window's client from its connection's credentials, once, before the first `update_start` (right after `identifier`), for window swallowing (metator walks `/proc/PID/stat` up to a terminal). It is not sent for clients behind a sandbox's security context (the peer is the proxy) or where the credentials cannot be read. X11 windows come through xwayland-satellite, one client for all of them: their pid is the satellite's.

Besides app id, title, parent, size hints and the decoration hint: `modal` (a modal dialog, `xdg_wm_dialog_v1`), `icon` and `icon_image` (the window's own icon, `xdg_toplevel_icon_v1`: a name in the icon theme and copies of its images as premultiplied ARGB in a file descriptor; a scene can show the name directly, the pixels once written to a file), and `limen_window_manager_v1.bell` (the system bell, for a window or none). limen does nothing with any of them by itself.

`set_tag` keeps a string of the WM's own with the window, told to a WM that binds later with `tag` (before the first `update_start`, with `current_node`), so a restarted WM can put windows back on the workspaces they were on.

## Outputs and layers

`limen_output_v1` reports `wl_output` (the global's name, to match with the wl_output the WM binds), `name` (the connector, `DP-1`; `HEADLESS-1` for limen's headless backend), `identity` (make, model and serial number from EDID, each may be null), `geometry` (global logical area), `scale` (physical pixels per logical pixel times 120, exact; see below) and `usable_area` (the area left after layer surfaces' exclusive zones; where the WM lays out windows). The wl_output global name changes when a monitor is unplugged and comes back; the connector name and the identity do not, so a WM remembers outputs by them. `primary` says which output is the main one (the user's choice in limen.toml, else the one at the layout's origin, else the compositor's first): the compositor puts what belongs to no output there, and the WM puts its first workspace and new windows no rule places there. It is sent with the output's first report and again when it changes; a change moves nothing.

**The physical pixel grid.** limen keeps every output's scale a multiple of 1/120 (a configured 1.33 becomes 160/120), the unit clients get from `wp_fractional_scale_v1`, and reports it exactly as that numerator (it was `wl_fixed` before the sixth revision: steps of 1/256, so 1.1 arrived as 1.1015625). A logical coordinate `x` is at physical pixel `(x - output.x) * scale / 120`, and limen rounds the edges of what it draws to whole pixels. With integer logical coordinates the lines that are whole pixels lie every `120 / gcd(scale, 120)` logical pixels from the output's position: 4 at 1.25 (5 pixels), 2 at 1.5, 4 at 1.75, 3 at 4/3, 5 at 1.2, 10 at 1.1, 1 at integer scales. A WM that puts both edges of a tile on that grid gets crisp edges, whole-pixel widths, and gaps of the same number of pixels between every pair of tiles; with edges off the grid, limen's rounding makes gaps differ by a pixel from one column to the next. A finer grid needs fractional positions on the wire, which this revision does not have.

Layer surfaces are arranged by limen itself, by the layer-shell rules. The WM is told what each one is (`namespace`, `output`, `layer`, `keyboard_interactivity`); the namespace is how it tells the bar from other panels, so clients give each kind of layer surface its own namespace and where limen put it (`geometry`, sent again whenever it changes). The WM can override the position with `set_position` (and drop the override with `clear_position`), and hide or show it. A hidden layer surface keeps its exclusive zone. Keyboard focus: `exclusive` surfaces in the top or overlay layer take focus by themselves; `on_demand` surfaces get it through `seat.focus_layer`.

This answers the open question in the architecture: layers are part of this protocol, with limen doing the layer-shell arithmetic, because the WM needs the result (the usable area) but has no reason to reimplement the rules.

## Workspaces for bars

limen keeps no workspaces; the WM does. With the `workspaces` capability it describes each to clients as a `limen_workspace_v1`, which limen serves as an `ext_workspace_handle_v1` of `ext-workspace-v1`, one workspace group per output of the layout:

- `get_workspace(id, workspace_id)`, any time: a new workspace, with the id clients get (`ext_workspace_handle_v1.id`: stable across sessions as far as the WM can tell; empty for none, a temporary workspace). An id already live goes to the later one as none. At most 1024 are shown.
- Update state: `set_name`, `set_coordinates` (uint32 per dimension), `set_state` (`active`, `urgent`, `hidden`, ext-workspace's values), `set_capabilities` (`activate`, `deactivate`, `remove`, `assign`), `set_output` (the group; null for none). They take effect together at the `update_finish` of their update, and clients get everything that changed then with one `done`. `destroy`: removed at the update's end (at once outside one).
- Events: `activate_requested`, `deactivate_requested`, `remove_requested`, `assign_requested(output)`: what a client asked and committed, only where the capabilities allow it; one-shots before an `update_start`, which they start.
- Groups have no capabilities: `create_workspace` is not offered.

What metator sends (names, coordinates, ids, the hidden empty workspace) is metator's `docs/ipc.md`.

## Window effects

With the capability `window_effects` the WM can have limen draw effects on any window, whatever its client (the person's rules; a client never asks for effects on itself). `window.get_effects` makes the window's one effects object (`effects_exist` for a second live one); its requests are update state and apply together at `update_finish`:

| Request | What is drawn | Off |
|---|---|---|
| `set_corner_radius(tl, tr, br, bl)` | the content (surface and subsurfaces; not popups, not decorations) clipped to the window geometry with these radii, inside the node's clip; input unchanged | all 0 |
| `set_shape_outset(l, t, r, b)` | the shadow's and blur's shape: the window geometry grown by these (a server-side frame) | all 0 |
| `set_shadow(color, radius, dx, dy, spread)` | a Gaussian shadow (σ = radius / 2) of the shape under the whole window, not under the shape itself | alpha 0, or radius and spread 0 |
| `set_blur(sigma, tint, saturation)` | glass under the content in the shape: the backdrop blurred, its saturation, a tint; seen only through the window's translucent pixels | sigma 0 |
| `set_dim(amount, color)` | every surface of the window mixed towards a colour | amount 0 |
| `set_color(saturation, brightness, tint)` | every surface of the window: saturation, brightness, then a tint | 1, 1, alpha 0 |
| `set_shader(shader)` | the window's picture drawn through a `limen_window_shader_v1` | null |

Values are logical pixels (fixed) and scale with the node; colours are `0xAARRGGBB`, sRGB-encoded, straight alpha. Opacity stays the node's (`set_opacity`). Destroying the object removes every effect at the next `update_finish`.

`manager.create_window_shader(id, fd, size, flags)` reads WGSL (at most 64 KiB, a regular file or memfd) declaring `fn window_effect(coords: vec2<f32>, w: WindowEffect) -> vec4<f32>` that reads the window through `window_picture(coords)`; the subset and limits are the material shaders' (`docs/material-shaders.md`). The answer is `ready` or `failed(message)`; a ready shader may later get `failed` (over the GPU time budget, refused by the GPU), after which every window using it is drawn without it. `flags`: `animated` (1) makes `w.time` run and frames keep coming while a window using it is shown; without it `time` is 0 and the shader draws only when something changes.

## Seats, focus and bindings

- Focus: `focus_window`, `focus_shell_surface`, `focus_layer`, `clear_focus`. limen derives the activated state of windows from focus. A focused window is activated in its next configure (for a new window, its first), but gets the keyboard only once it has committed a buffer. Hiding a node does not move focus. `focused_window`, in the first update only, says which window the focus is on (null if none).
- `window_interaction` and `shell_surface_interaction` tell the WM about clicks and touches, for click-to-focus. `pointer_position` is sent with each update when it changed, but a pointer move alone starts no update.
- Focus follows mouse: `set_pointer_tracking(windows)` makes limen report the window under the pointer (`pointer_window`, null over layers, shell surfaces and the background) whenever it changes, from pointer motion or from what moves under it, each change starting an update; nothing is reported during a pointer operation.
- Hot corners (capability `pointer_regions`): `set_pointer_regions(array)` declares rectangles of the layout (x, y, width, height, int32 each, at most 64); limen reports which one the pointer is in with `pointer_region(region, block)` (from 1 in the declared order, 0 for none) whenever that changes, and while the pointer is in one, whenever what holds it changes (`block`: a button held or a pointer operation, a popup grab or a surface of the overlay layer under the pointer, an active pointer constraint, the session lock). Each change starts an update; motion inside a region or outside all of them reports and starts nothing, and with no region declared nothing is checked. The WM times the dwell itself (`update_dirty` when it is due) and decides whether to act; `pointer_position` comes with the update as always. Declared to replace `pointer_position` on every motion, which a WM would have to wake for: a WM with three corners declared is woken only when the pointer crosses one of their edges.
- Key remaps (capability `key_remaps`, added within the sixth revision as `pointer_regions` was: the last request and the last event of `limen_seat_v1`): `set_key_remaps(array)`, update state, replaces the table of remapped keys: four uint32 per rule (source key, source modifiers, target key, target modifiers), keys as Linux input event codes before any keymap, modifiers as bits of their own (1 Super, 2 Ctrl, 4 Alt, 8 Shift), at most 512 rules, no modifier key as a source or a target (else the request is ignored whole); an empty array removes it. The window manager gives the table for the window that has focus in the same update as the focus, so the two never disagree. limen applies it to the keys as they come from the keyboard, before xkb, bindings and clients, and never while the session is locked, while keyboard focus is not on a window, while the focused window is a password, polkit or secret prompt, or to a press that is, or would become, one of the session's own combinations (Escape with modifiers, Ctrl+Alt with F1 to F12, Delete or BackSpace, Alt+SysRq, Super+L, the panic combination, a binding that cannot be inhibited or works at the lock screen); a key held across a change of the table is released as what its press became. `key_panic` (sent once the WM enabled `key_remaps` with `enable_features`; the press is kept from clients either way) says that the person pressed the physical keys Ctrl+Alt+Shift+Escape: limen has removed the table and kept the press from every client; the WM drops what it holds of the keyboard for plugins until the person turns it on again. limen's `docs/architecture.md` ("Key remaps") has the state machine.
- Capture identifiers (capability `capture_identifiers`, added within the sixth revision as `key_remaps` was: the last event of `limen_window_v1`): once the WM enabled it with `enable_features`, each window gets `capture_identifier(identifier)` once, as soon as it has one: the identifier `ext-foreign-toplevel-list-v1` gives the same window (random, not `identifier`'s). The WM hands it to the shell with its own name for the window, so the shell captures the window it means through `ext-image-copy-capture-v1` (a plugin's window thumbnails, victi-session's docs/plugins.md), never another window of the same title and app id.
- Activation: a window that asks to be activated (xdg-activation) with a token limen accepts (made with the serial of a recent input event while the requesting client had the keyboard, used within 10 s) is reported with `activation_requested(seat)`; the WM decides. A request limen does not accept makes the window `urgent(1)` until it gets keyboard focus (`urgent(0)`).
- Key bindings: `get_key_binding(keysym, modifiers)`, then `enable` (and `set_switches`, below) in an update. A matching press goes to the binding instead of the focused client and produces `pressed`, then an update; the release produces `released`. Only the key that completes the binding is withheld: the modifier keys before it reach the focused client, and their release goes to whatever has focus then. Matching is described in the XML: the produced keysym with consumed modifiers removed, or the level-1 keysym with exact modifiers, so both `mod4+exclam` and `mod4+shift+1` work. Active modifiers are xkb's effective ones without lock and mod2; consumed ones are xkb's default (`XKB_CONSUMED_MODE_XKB`) mode. Modifier values are the usual xkb masks (`shift` 1, `ctrl` 4, `mod1` 8, `mod4` 64, ...).
- Pointer bindings: the same with a Linux button code (`BTN_LEFT` = 0x110). `pressed` carries the window under the pointer at the press (as drawn, null if none) and the pointer's position, so the WM needs no hit test of its own against targets that are still moving.
- Pointer operations: if no button is held when `start_pointer_op` is applied (a `move_requested` whose button is already up), `pointer_op_release` with velocity 0 comes at once, so the operation can end. `move_requested` and `resize_requested` carry where the drag starts, and `pointer_op_started` says where the operation's motion is measured from (the press of the held button).
- Gesture bindings: `get_gesture_binding(kind, fingers, modifiers)` for touchpad swipes, pinches and holds. A gesture that matches at its begin belongs to the binding until its end: no client sees it, the WM gets `begin` (what is under the pointer, as `pressed` of a pointer binding), `update` (totals since begin: accelerated and unaccelerated motion, scale, rotation) and `end(cancelled, velocity)`. Like pointer operations' motion, the events come with updates: each is sent before an `update_start`, `begin` and `end` start one, and the totals of several libinput events between two updates are merged into one `update`, because the WM answers them with update state (`set_direct_position`) and should never work through a backlog. Unlike a pointer binding's press, input is not held after `begin`: nothing the WM does then changes where the rest of the gesture goes.
- Keyboard layouts: the seat reports the keymap's layouts (`keyboard_layouts` with the count, then `keyboard_layout_name` per layout, both again when the keymap changes) and the active one (`keyboard_layout`, also when the keymap's own keys switch it); `set_keyboard_layout(index)` switches. This is what the bar's layout indicator and switcher read through the WM.
- Keyboard locks: `keyboard_locks(locks)`, a bitfield of `caps_lock` and `num_lock`, is whether those locks are on, as xkb's indicators (the keyboard's lights) of the seat's keyboard state show them. It is the seat's state, not a client's: `wl_keyboard.modifiers` tells the locked modifiers only to the surface with the keyboard, so a shell that wants to show Caps Lock while another client is typing learns it from here, through the WM. Sent after `keyboard_layout` in the seat's first update and whenever it changes (also while locked); a change alone starts an update.
- Binding switches: `limen_key_binding_v1.set_switches(flags)`, a bitfield of `when_locked` and `not_inhibitable`, update state, made after `get_key_binding` (usually in the update that enables the binding) and whenever it changes; it takes effect like `enable`, for presses from the frame the update is applied in. A binding that never had it has none (0), today's behaviour: it does not trigger while the session is locked, nor while the focused surface has an active keyboard-shortcuts inhibitor (`zwp_keyboard_shortcuts_inhibit_manager_v1`, a remote desktop or a virtual machine that wants every key). With `not_inhibitable` it triggers past an active inhibitor; without it the inhibitor takes the key. With `when_locked` it may trigger while locked, within the lock rule below. A binding that may not trigger is passed over as if it did not exist; of those that may, the one created last wins; if none may, the key and its release go where they would go without bindings (the lock surface, the inhibiting client). A key a binding took stays the binding's until it is released, across disable, new switches, lock and unlock: the release reaches no client and `released` is sent (unless the binding was destroyed).
- The lock rule: while the session is locked, a key press triggers a `when_locked` binding only if the binding's modifiers include `ctrl`, `mod1` (Alt) or `mod4` (Super) and the key is not a modifier key, or the key types no character and is neither an editing key nor a modifier key. "Types no character", "editing key" (BackSpace, Tab, Return, Escape, Delete, Insert, Home, End, Page Up and Down, the arrows, and their keypad forms) and "modifier key" (Shift, Control, the locks, Alt, Super, AltGr, the layout switches) are decided on the keysyms the key produces in the current keyboard state, what the lock would receive; the XML lists the exact keysyms. Volume, brightness, media keys and Print pass; letters, digits and Space without Ctrl, Alt or Super do not. A press that does not pass goes to the lock as if the binding did not exist. While locked, an allowed binding's `pressed` and `released` are sent and `pressed` starts an update as usual, but limen does not hold input for that update: the keys that follow go to the lock at once. An allowed binding triggers also while the lock surface cannot take keys yet and when the lock client has died. Pointer and gesture bindings never trigger while locked.
- What the compositor decides and what the WM decides: the WM decides which of its bindings should work on the lock screen or past an inhibitor (`set_switches`) and what they do; limen alone decides which keys a lock may not lose (the lock rule above, the same for every WM, so a mistaken or hostile WM configuration cannot take the password keys), whether an inhibitor is active (focus, the lock, its own policy for sandboxed clients, and the toggle), and what a lid does to the outputs. The WM is not told when the lock rule passes over one of its bindings.
- Shortcuts-inhibitor toggle: `toggle_shortcuts_inhibitor()`, update state, is what the WM's toggle action sends. When the update is applied, limen looks at the surface with keyboard focus then (after that update's focus requests): an active inhibitor is released (its client gets `inactive`; every binding triggers again while that surface is focused), an inhibitor released this way is activated again (`active`). A release belongs to the surface: it lasts across focus leaving and returning, across the client remaking its inhibitor, and across a WM restart, until toggled again or the surface is destroyed. Ignored while locked, with no focused surface, on a surface without an inhibitor, and on one limen keeps inactive by policy (a sandboxed client). The WM is not told the result. The binding that sends it needs `not_inhibitable`, or the inhibitor takes its key.
- Switches: `switch_toggled(kind, state)` with `kind` `lid` (1) or `tablet_mode` (2) and `state` `off` (0) or `on` (1; lid closed, tablet mode). In the seat's first update, after `keyboard_locks`, once for each kind of switch a device of the seat has (off unless the device reports it on); a desktop without a lid gets no lid event. Then on every change (also a new device with a kind of switch not seen before), each change sent in order and none merged, so a lid closed and reopened between two updates is `on` then `off`; a change alone starts an update; also while locked. limen's own lid rule (the laptop's panel is turned off while the lid is closed and another output is enabled) stays limen's and is applied whatever the WM does; the event only lets the WM run its own bindings or scripts.
- While the session is locked, no binding triggers except `when_locked` key bindings within the lock rule; focus requests and `toggle_shortcuts_inhibitor` are ignored, and focus returns to what the WM last asked for on unlock. Seat state (layouts, locks, switches) is still reported.

## Ownership and lifetime

- **One window manager.** Binding the global while it is bound (by the same or another client) is the `already_bound` error. limen should advertise the global only to the client it trusts as the WM; how is limen's policy (for example, only the client it started itself).
- **Restart.** When the WM disconnects or stops, windows keep their positions, stacking and focus. New windows that appear while no window manager is bound are handled by a fallback policy of limen's own, which may be not to show them until a window manager places them. A new WM that binds gets every current window, output, seat and layer in its first update, and with them what it needs to take over without a visible change:
  - the stacking order, as the order of the `window` events;
  - per placed window, `current_node` (targets of position, box size, scale and opacity, and whether it is shown) and `current_clip` (if clipped);
  - per seat, `focused_window`.

  A node obtained for a window that was placed keeps the window's current values (not its motion parameters, which start at the default), so the new WM's first targets animate from where things are instead of jumping. It starts shown even if the previous WM hid it; the WM hides it in the same update if it should stay hidden.
- **Destroying before the end.** A WM may destroy a window, output, seat or layer object before `closed` / `removed`. limen then treats the object as gone for that WM: no more events, requests on objects made from it ignored, and it is not announced again to that WM (a WM that binds later is told about it).
- **Removal.** `closed` (windows, layers) and `removed` (outputs, seats) mean the compositor sends nothing more and ignores requests other than `destroy` on that object and its children. The client should destroy them.
- **Coordinates** are global logical pixels unless said otherwise; decoration offsets and clips are in unscaled box coordinates.

## Errors

| Interface | Error | When |
|---|---|---|
| manager | `already_bound` | the global is bound a second time |
| manager | `sequence_order` | update state outside an update, or `update_finish` with none in progress |
| manager | `role` | a surface given to `get_shell_surface` / `get_decoration` already has a role or a buffer |
| manager | `unresponsive` | an update was not finished within limen's long timeout |
| manager | `revision` | the global was bound at another version than the compositor's revision (a window manager of another revision) |
| window | `node_exists` | `get_node` twice |
| window | `invalid_size` | negative proposed size |
| window | `invalid_tag` | a tag longer than 1024 bytes |
| view | `node_exists` | `get_node` twice |
| node | `invalid_size`, `invalid_scale`, `invalid_opacity`, `invalid_clip`, `invalid_motion` | values outside their ranges |
| node | `direct_state` | `begin_direct` twice, or `set_direct_position` / `end_direct` outside direct mode |
| node | `invalid_group` | `set_group` on a group, or with a node that is not a group |
| decoration, shell surface | `no_commit` | no commit between `sync_next_commit` and `update_finish` |
| shell surface | `node_exists` | `get_node` twice |

## What the first milestone uses

The thin slice needs this subset; limen should accept every other request and may ignore it until it is implemented (never post an error for something valid that it does not do yet):

- manager: binding exclusivity, `update_start` / `update_finish`, `update_dirty`, `window`, `output`, `seat`, `layer`;
- window: `identifier`, `app_id`, `title`, `size_hints`, `dimensions`, `decoration_hint`, `current_node`, `current_clip`, `closed`; `close`, `propose_size`, `set_decoration_mode`, `get_node`, `get_decoration`;
- node: `set_position`, `set_size`, `place_top`, `show`, `hide`, `set_motion_spring`, `set_motion_instant`;
- decoration: `set_offset`, `sync_next_commit`;
- output: everything (including `name` and `identity`);
- layer: `namespace`, `output`, `layer`, `geometry`, `closed`;
- seat and key bindings: `wl_seat`, `focused_window`, `focus_window`, `clear_focus`, `get_key_binding`, `enable`, `disable`, `pressed`, `released`.

Specified now, implemented later: `set_scale`, `set_opacity`, `set_clip`, timed motion, direct mode and pointer operations, pointer bindings, shell surfaces, the layer overrides and layer focus, interaction and pointer-position events, `parent`, `set_states` and the move / resize / maximize / fullscreen / minimize requests, session lock events, `exit_session`.

## Deferred, not in the XML

Left out because the right shape is not known yet. Until the first VictiDE release each can be added to the interfaces at version 1; after it, with `since="2"`.

- Direct mode for scale and opacity, and touch operations (touchpad gestures are bindings since the fourth revision); a pinch into the overview would want a group's scale too.
- An event when a node's motion has settled (`settled`). Still open: whether it is per node, per property or per update, and whether a WM should be told when a target is reached at all or only ask. Until then, tests and tools that need it use limen's debug socket (`state` reports `settled`); `current_node` reports targets, not whether they are reached.
- Open and close animations (start values for a new node, keeping a closed window's last frame).
- The WM overriding an output's usable area, and layer surfaces as nodes (animating the bar).
- A way to put a material on an application window by rule. Until then the WM can attach a decoration below the window and give that decoration a material region (`limen_materials_v1`), which puts glass behind a translucent window.
- Cursor control during pointer operations, pointer warping, cursor theme.
- Window menu requests (`xdg_toplevel.show_window_menu`), window capabilities, configure bounds, tearing hints, capture session counts.
- A minimized state: `minimize_requested` is reported, but limen does nothing about it and there is no state to tell the window; a WM hides the node if it wants to.
- Key repeat for bindings, pointer and gesture bindings that work while locked (shortcuts inhibitors concern keys only), bindings by keycode.
- Telling the WM whether a surface's shortcuts inhibitor is active or released (`toggle_shortcuts_inhibitor` is blind: the compositor keeps that state).
- How decorations are fitted while a box is being resized (they are scaled with the content for now; nine-slice stretching may follow).
