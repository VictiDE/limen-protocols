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
                         limen-capture-v1.xml comes later
  src/
    lib.rs               generated bindings, `window_management` and `materials`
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
- `limen_protocols::xml::{WINDOW_MANAGEMENT_V1, MATERIALS_V1}`: the XML as strings.

The `client` feature builds on `wayland-client`, `server` on `wayland-server`. The version floors are the ones smithay 0.7.0 (and wayland-protocols 0.32.8, which smithay requires) declare: `wayland-client` 0.31.10, `wayland-server` 0.31.9, `wayland-backend` 0.3.10, `wayland-scanner` 0.31.6. Cargo then resolves `limen` (with smithay) and `limen-protocols` to one copy of each. `Cargo.lock` is not committed; the applications pin the versions.

## The protocols

### limen_window_management_v1

Between `limen` and the one window manager. Started from `river-window-management-v1` (MIT; its notice is kept in the XML) and adds motion, decorations in sync and layers.

| Object | Holds |
|---|---|
| `limen_window_manager_v1` | the global; one client may bind it (`already_bound` error otherwise); the update sequence |
| `limen_window_v1` | a toplevel: app id, title, parent, size hints, content size, decoration hint; the client's wishes (move, resize, maximize, fullscreen, minimize) arrive as events; the WM closes it, proposes a size, tells it its states |
| `limen_node_v1` | what is placed: targets for position, size, scale, opacity and a rounded clip; stacking; show and hide; motion parameters; the direct-positioning mode |
| `limen_decoration_v1` | a WM surface attached to a window, moving with it and resized in sync with it |
| `limen_shell_surface_v1` | a WM surface placed on its own through a node (overview backdrop, switcher) |
| `limen_output_v1` | an output: geometry, scale, usable area |
| `limen_layer_v1` | a layer-shell surface: what it is, where limen put it; the WM can override its position and hide it |
| `limen_seat_v1` | focus, key and pointer bindings, pointer operations for drags |
| `limen_key_binding_v1`, `limen_pointer_binding_v1` | one binding each: enable, disable, pressed, released |

Rules to keep:

- One update sequence: the compositor sends changes and `update_start`; the WM sends its changes and `update_finish`; all of them apply in one frame. River's split into manage and render sequences is not needed, because the compositor does the moving (the reasoning is in window-management.md).
- A target is where a node should end up; motion parameters (spring, timed curve or instant) say how it gets there. The compositor does the movement and never waits for the WM in its frame loop.
- Direct mode takes a node's position out of the motion while a drag or gesture lasts, and returns it with a velocity.
- A window and its decoration resize as one: the compositor holds the window's buffer with the new size until the WM has finished the update that reported it, in which the WM commits the redrawn decoration with `sync_next_commit`; both appear in the same frame. The hold has a timeout.

Differences from the first sketch of this page: the direct-positioning mode lives on the node, with the pointer motion that drives it on the seat; the client's move/resize/fullscreen wishes are events, not requests; bindings and shell surfaces are objects of their own; the resize sync holds the window's buffer rather than waiting for both sides to commit.

### limen_materials_v1

Between `limen` and any client that wants glass under its surface.

- `limen_material_manager_v1`: the global; tells clients whether high-contrast mode is on.
- `limen_surface_materials_v1`: one per surface, holding a list of regions.
- `limen_material_region_v1`: one region, a rounded rectangle with blur, refraction, frost, tint (colour and amount) and rim light. Double-buffered, applied on the surface's commit.

Regions are objects rather than one "set the list" request, so parameters can be added later as new requests without changing the existing ones. High contrast is the compositor's switch, not a parameter; the protocol only reports it.

### limen_capture_v1

Between `limen` and `victi-portal`. Lists what can be captured (outputs, windows), and delivers frames as dmabuf with damage. Restricted to the portal. Not written yet.

## Versioning

Until the first VictiDE release the protocols may change in incompatible ways, and the other repositories pin an exact revision of this one. After that release, the usual Wayland rule holds: a `v1` interface only grows, and a breaking change means `v2`.

## First milestone

`limen_window_management_v1` with windows, nodes with a position and size target and springs, one decoration per window in sync, outputs, the layer geometry of the bar and key bindings. `limen_materials_v1` with the rounded rectangle, blur and tint. No capture protocol yet. The exact subset is listed in window-management.md; everything else in the XML is specified so the WM can be written against it, and limen accepts it before it implements it.

## Decided since the first sketch

- Layers are part of the window-management protocol. limen arranges them by the layer-shell rules and reports the result; the WM may override positions and hide them.
- The material parameter set and its units (materials.md).

## Open

- How window rules that assign a material to an application window are expressed. Until then: a decoration below the window, with a material region.
- Gestures and touch in direct mode, and an event for settled motion.
