<p align="center">
  <img src="docs/pictures/victide-logo.svg" alt="VictiDE logo" height="112">
</p>

<h1 align="center">limen-protocols</h1>

<p align="center">The <code>limen_*</code> Wayland protocols of VictiDE, as XML and generated Rust bindings.</p>

limen-protocols holds the Wayland protocols that VictiDE's compositor, [limen](https://github.com/VictiDE/limen), adds to the standard ones: the XML, and a Rust crate with generated client and server bindings. VictiDE is a Wayland desktop environment written in Rust; these protocols are how its window manager and its shell ask the compositor for things no standard protocol covers. They are under the MIT licence so that any window manager or client can use them.

```mermaid
flowchart TD
    victi_session["victi-session<br/>launcher: starts the parts, keeps them running"]
    apps["applications<br/>X11 programs through xwayland-satellite"]
    limen["limen<br/>compositor"]
    limen_protocols["limen-protocols<br/>the limen_* protocol XML that limen and its clients share"]
    metator["metator<br/>window manager"]
    victi_shell["victi-shell<br/>bar, dock, lock, ..."]
    victi_portal["victi-portal<br/>screenshots, screen casts"]
    xdp["xdg-desktop-portal"]
    scaena["scaena<br/>scene runtime: draws their frames, panels and dialogs"]
    victi_settings["victi-settings<br/>the Settings window"]
    victi_config["victi-config<br/>settings schema and defaults"]
    files[("~/.config/victi/*.toml")]

    victi_session -->|"starts"| limen
    victi_session -.->|"starts"| metator
    victi_session -.->|"starts"| victi_shell
    victi_session -.->|"starts"| victi_portal
    apps -->|"Wayland"| limen
    metator -->|"window management, one client only"| limen
    victi_shell -->|"layer shell, glass"| limen
    victi_portal -->|"screen capture"| limen
    victi_portal <-->|"D-Bus"| xdp
    limen --- limen_protocols
    metator -->|"drawn with"| scaena
    victi_shell -->|"drawn with"| scaena
    victi_portal -->|"drawn with"| scaena
    victi_settings -->|"drawn with"| scaena
    victi_settings -->|"writes"| files
    files -->|"read by every part through"| victi_config

    classDef here stroke:#888,stroke-width:4px
    class limen_protocols here
```

You are here: **limen-protocols** (the node with the thick border). Solid arrows point from a client to what it uses; the launcher starts every part.

## Status

Version 0.3.0 (all nine VictiDE repositories carry the same version and are released together). Linux on Wayland, x86_64. Tested by the project's own suites on software Vulkan (lavapipe) and on one desktop computer: an NVIDIA GeForce RTX 4060 with NVIDIA's proprietary driver, one monitor, an Arch-based system. **Not tested:** AMD and Intel graphics (Mesa's drivers), laptops, more than one real monitor, sleep and resume, and a real screen reader. The protocols have only been exercised between limen and VictiDE's own clients.

## What is here

| Protocol | File | Number | For |
|---|---|---|---|
| `limen_window_management_v1` | `xml/limen-window-management-v1.xml` | revision 6 | the one window manager: windows, nodes and their motion, decorations, focus, bindings, outputs, workspaces, window effects |
| `limen_materials_v1` | `xml/limen-materials-v1.xml` | version 6 | any client: glass and other materials under parts of a surface, groups, the client's own shaders |
| `limen_pointer_position_v1` | `xml/limen-pointer-position-v1.xml` | version 1 | trusted clients: where the pointer is on the whole desktop |

These numbers are the protocols' own and move independently of VictiDE's version. A revision of the window-management protocol is incompatible with the one before (limen refuses a window manager of another revision; what is added within a revision goes behind a capability). The other two follow Wayland's usual versioning: a client may bind an older version.

The Rust crate `limen-protocols` has two features, `client` (on wayland-client) and `server` (on wayland-server); neither is on by default.

## Install

limen-protocols is installed as one of VictiDE's packages, together with the others and at the same version. On Arch Linux, from the AUR:

```
yay -S victi          # the meta package: builds and installs every part
```

This repository becomes the package `limen-protocols`, which installs the XML files in `/usr/share/limen/protocols/`. Without an AUR helper, building from source and the build dependencies: [victi-session, "Install"](https://github.com/VictiDE/victi-session#install).

From source, the repositories build against each other by relative path, so they sit side by side:

```
git clone https://github.com/VictiDE/victi-session.git
sh victi-session/dev/setup.sh       # clones the other eight repositories next to it
cd limen-protocols && cargo build --all-features
```

This crate depends on no other VictiDE repository and also builds on its own.

## Use

From Rust, as the other parts do:

```toml
[dependencies]
limen-protocols = { path = "../limen-protocols", features = ["client"] }
```

From another language, generate bindings from the XML with your scanner, for example:

```
wayland-scanner client-header xml/limen-materials-v1.xml limen-materials-v1-client-protocol.h
```

## Documentation

| | |
|---|---|
| [docs/architecture.md](docs/architecture.md) | overview of the protocols, how they are versioned, and their changelog |
| [docs/window-management.md](docs/window-management.md) | the model behind `limen_window_management_v1` |
| [docs/materials.md](docs/materials.md) | `limen_materials_v1` explained |
| [docs/material-shaders.md](docs/material-shaders.md) | a client's own material shader (materials versions 5 and 6) |

## Tests

```
cargo test --all-features    # round trips between a test server and a client, a lint of the XML, every feature set
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

## Known limits

- A capture protocol of limen's own (`limen_capture_v1`) is not written; capture uses the standard protocols.
- No stability promise yet: expect incompatible changes while VictiDE's major version is 0.

## Contributing and security

Report a problem in the issue tracker of the repository it belongs to; when it is not clear which part is at fault, use [victi-session's](https://github.com/VictiDE/victi-session/issues) and attach the output of `victi-session --version --all`. Changes come as pull requests against `main`. `cargo fmt --check`, `cargo clippy` and `cargo test --all-features` should pass.

Do not open a public issue for a vulnerability. Use GitHub's private vulnerability reporting on this repository: the Security tab, "Report a vulnerability".

## Licence

MIT: see [LICENSE](LICENSE). Copyright (c) 2026 The VictiDE authors.

Logo: the VictiDE logo (`docs/pictures/victide-logo.svg`) is VictiDE's own artwork, Copyright (C) 2026 The VictiDE authors, under the GNU General Public License, version 3, as victi-settings (where it ships) records it. The logo is not under the MIT licence of the protocols.
