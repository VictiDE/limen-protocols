// SPDX-FileCopyrightText: © 2026 The VictiDE authors
// SPDX-License-Identifier: MIT

//! The crate builds with each feature alone, with both, and with none.
//!
//! Runs `cargo check` on this package once per feature set, in a target
//! directory of its own so it does not wait for the lock of the outer build.

use std::path::Path;
use std::process::Command;

fn check(features: &str) {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = manifest_dir.join("target").join("feature-check");
    let output = Command::new(env!("CARGO"))
        .current_dir(manifest_dir)
        .args(["check", "--offline", "--quiet", "--lib", "--no-default-features"])
        .args(["--features", features])
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("RUSTFLAGS", "-D warnings")
        .output()
        .expect("cannot run cargo");
    assert!(
        output.status.success(),
        "cargo check with features {features:?} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn builds_with_each_feature_set() {
    for features in ["client", "server", "client,server", ""] {
        check(features);
    }
}

/// Names a few generated types of both protocols on both sides, so that a
/// rename in the XML that breaks users shows up here.
#[cfg(all(feature = "client", feature = "server"))]
#[test]
fn generated_types_exist() {
    use limen_protocols::{materials, pointer_position, window_management};

    fn interface_name<I: wayland_client::Proxy>() -> &'static str {
        I::interface().name
    }
    fn resource_name<I: wayland_server::Resource>() -> &'static str {
        I::interface().name
    }

    use materials::client::limen_material_manager_v1::LimenMaterialManagerV1 as ClientMaterials;
    use materials::server::limen_material_region_v1::LimenMaterialRegionV1 as ServerRegion;
    use pointer_position::client::limen_pointer_watch_v1::LimenPointerWatchV1 as ClientWatch;
    use pointer_position::server::limen_pointer_position_manager_v1::LimenPointerPositionManagerV1 as ServerPointerManager;
    use window_management::client::limen_node_v1::LimenNodeV1 as ClientNode;
    use window_management::server::limen_view_v1::LimenViewV1 as ServerView;
    use window_management::server::limen_window_manager_v1::LimenWindowManagerV1 as ServerManager;
    use window_management::server::limen_workspace_v1::LimenWorkspaceV1 as ServerWorkspace;

    assert_eq!(interface_name::<ClientMaterials>(), "limen_material_manager_v1");
    assert_eq!(interface_name::<ClientNode>(), "limen_node_v1");
    assert_eq!(resource_name::<ServerRegion>(), "limen_material_region_v1");
    assert_eq!(resource_name::<ServerManager>(), "limen_window_manager_v1");
    assert_eq!(resource_name::<ServerView>(), "limen_view_v1");
    assert_eq!(resource_name::<ServerWorkspace>(), "limen_workspace_v1");
    assert_eq!(interface_name::<ClientWatch>(), "limen_pointer_watch_v1");
    assert_eq!(
        resource_name::<ServerPointerManager>(),
        "limen_pointer_position_manager_v1"
    );
}
