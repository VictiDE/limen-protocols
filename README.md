# limen-protocols

The Wayland protocols that `limen` adds, as XML, and a Rust crate with generated client and server bindings.

- License: MIT (so any window manager or client can include them)
- Design: [docs/architecture.md](docs/architecture.md); the protocols in prose: [window management](docs/window-management.md), [materials](docs/materials.md) and its [shaders](docs/material-shaders.md)
- Rust: `limen-protocols` crate, features `client` (wayland-client) and `server` (wayland-server)

Status: sixth revision for milestone 1, materials version 5 (see the changelog in [docs/architecture.md](docs/architecture.md#changelog)). `limen_window_management_v1` and `limen_materials_v1` are written, with bindings and tests; `limen_capture_v1` is not written yet. Expect incompatible changes until the first VictiDE release.
