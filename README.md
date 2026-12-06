# limen-protocols

The Wayland protocols that `limen` adds, as XML, and a Rust crate with generated client and server bindings.

- License: MIT (so any window manager or client can include them)
- Design: [docs/architecture.md](docs/architecture.md); the protocols in prose: [window management](docs/window-management.md), [materials](docs/materials.md) and its [shaders](docs/material-shaders.md); `limen_pointer_position_v1` in the architecture page
- Rust: `limen-protocols` crate, features `client` (wayland-client) and `server` (wayland-server)

Status: sixth revision for milestone 1, materials version 6 (see the changelog in [docs/architecture.md](docs/architecture.md#changelog)). `limen_window_management_v1` (with workspaces for bars, taskbars' requests, output details and window effects added within the sixth revision behind capabilities), `limen_materials_v1` and `limen_pointer_position_v1` (the pointer anywhere, for trusted clients) are written, with bindings and tests; `limen_capture_v1` is not written yet. Expect incompatible changes until the first VictiDE release.

## Protocol versions are not VictiDE's version

The crate's own version is VictiDE's (every VictiDE crate carries the release's, from victi-session's `VERSION`). The numbers below belong to the protocols and the formats of VictiDE's parts; each moves when its own format changes and is independent of the release, and the release does not change them. victi-session's manual (chapter 9, "Versions") has the same table.

| What | Number | What it means |
|---|---|---|
| `limen_window_management_v1` | revision 6 (`window_management::REVISION`) | every revision is incompatible with the one before (what is added within one goes behind a capability, as workspaces, taskbars' requests, output details and window effects): limen refuses a window manager of another revision, so limen and metator are upgraded together; the interfaces' `version` attributes say the revision |
| `limen_materials_v1` | version 6 | Wayland's usual versioning: a client may bind an older version and still be served; 3 added the backdrop's tone, 4 groups, 5 the clients' own shaders, 6 paced shaders (a time in steps, `material_time()`) and 256 parameters a region |
| `limen_pointer_position_v1` | version 1 | Wayland's usual versioning; for trusted clients only |
| limen's launcher channel (`--launcher-fd`) | no number | one role byte per message and per reply; `limen --features` lists what a limen understands |
| metator's IPC socket | version 1 | fields are added without raising it |
| victi-shell's control socket | no number | one line each way; orders are added |
| metator's window tags, state and resume files | tag `v=2`, files version 1 | what a restarted metator reads back |
| Settings files | `version = 1` | victi-config's schema |
| The scene language (scaena) | 0.9 | what a scene can ask for (`language 0.9`) |
