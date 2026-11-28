# limen-protocols architecture

The interface lists below are the starting point for the XML; once it is written, the XML is the protocol.

## Role

This repository is the contract between `limen` and everything that talks to it in ways standard Wayland does not cover. It changes together with both sides, so it is small, has no logic, and is the first repository a cross-cutting change touches.

## Layout

```
limen-protocols/
  xml/
    limen-window-management-v1.xml
    limen-materials-v1.xml
    limen-capture-v1.xml
  src/
    lib.rs             generated bindings; features `client` and `server`
  docs/
    architecture.md
    window-management.md   the model in prose: sequences, ownership, errors
    materials.md
    capture.md
  tests/
    lint.rs            every XML parses, every request and event is documented
```

## The three protocols

### limen_window_management_v1

Between `limen` and the one window manager. Starts from `river-window-management-v1` and adds motion, decorations and layers.

Sketch of objects:

| Object | Holds |
|---|---|
| `limen_window_manager_v1` | the global; one client may bind it; the update sequence |
| `limen_window_v1` | a toplevel: app id, title, size hints, requests from the client (move, resize, fullscreen) |
| `limen_node_v1` | what is placed: targets for position, size, scale, opacity; stacking; clip shape; motion parameters |
| `limen_decoration_v1` | a WM surface attached to a window, moving and resizing in sync with it |
| `limen_output_v1` | an output and its usable area |
| `limen_layer_v1` | a layer-shell surface: where the WM puts it, and its final position |
| `limen_seat_v1` | focus, key and pointer bindings, the direct-positioning mode |

Rules to keep:

- All changes between `update_start` and `update_finish` apply in one frame.
- A target is where a node should end up; motion parameters say how it gets there. The compositor does the movement.
- Direct mode takes a node out of the springs while a drag or gesture lasts, and returns it with a velocity.
- A window and its decoration resize as one: the compositor holds the new frame until both have committed, with a timeout.

### limen_materials_v1

Between `limen` and any client that wants glass under its surface.

- `limen_material_manager_v1` — the global.
- `limen_surface_materials_v1` — per surface: a list of regions, each a rounded shape with material parameters. Applied on the surface's commit.

Parameters to settle: blur strength, refraction, frost, tint colour and amount, rim light. High contrast is the compositor's switch, not a parameter.

### limen_capture_v1

Between `limen` and `victi-portal`. Lists what can be captured (outputs, windows), and delivers frames as dmabuf with damage. Restricted to the portal.

## Versioning

Until the first VictiDE release the protocols may change in incompatible ways, and the other repositories pin an exact revision of this one. After that release, the usual Wayland rule holds: a `v1` interface only grows, and a breaking change means `v2`.

## First milestone

`limen_window_management_v1` with windows, nodes with a position and size target, one decoration per window, outputs and key bindings. `limen_materials_v1` with one region type. No capture protocol yet.

## Open

- Whether layers are part of the window-management protocol or a separate one.
- How window rules that assign a material to an application window are expressed.
- The parameter set and units for materials.
