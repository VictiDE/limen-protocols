// SPDX-FileCopyrightText: © 2026 The VictiDE authors
// SPDX-License-Identifier: MIT

//! The contract of the compositor's effect shaders: WGSL a look, a plugin
//! or the person writes for fixed hook points (a window opening, closing,
//! minimised, sent to another workspace, focused, a workspace switch, the
//! lock's entrance and the unlock's fade, a window drawn through a shader
//! all the time: a post-process), as WGSL text and limits, so that whoever checks a shader
//! (`victi-look verify`, the shell before it applies a look, the
//! compositor when it loads one) checks it with the same declarations.
//! With the `check` feature, [`crate::check`] has the checker itself.
//!
//! limen's `docs/animation-shaders.md` and victi-session's `docs/looks.md`
//! ("Effects") say it in prose.

/// The largest shader source accepted, in bytes.
pub const MAX_SOURCE: usize = 64 * 1024;

/// The most reads of the pictures (`window_picture`, `window_prev_picture`)
/// one pixel's function makes, counted statically (a read in a loop counts
/// once per step).
pub const MAX_READS: u64 = 16;

/// The most steps one loop may take (a `for` loop with constant bounds).
pub const MAX_LOOP_STEPS: u64 = 64;

/// The most steps loops inside each other take together (calls included).
pub const MAX_NESTED_STEPS: u64 = 256;

/// The most expressions and statements a shader's own functions may hold
/// together, as naga reads them: a cap on its size beyond its bytes.
pub const MAX_INSTRUCTIONS: usize = 8192;

/// How many numbers a shader's declared parameters give it
/// (`anim.params[i / 4][i % 4]`).
pub const PARAMETERS: usize = 16;

/// The densest grid a deformation draws a window with, per side
/// (`[effects.HOOK] grid`).
pub const MAX_GRID: u32 = 32;

/// The longest an effect may run, whatever its timing says: the end of
/// every effect is the plain window by then.
pub const MAX_DURATION_MS: u32 = 1500;

/// A point where an effect may be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Hook {
    /// A window opening (from its first frame).
    Open,
    /// A window closing (its last picture).
    Close,
    /// A window taking a new size (its old and new pictures).
    Resize,
    /// A window minimised, towards where its taskbar entry is.
    Minimize,
    /// A minimised window shown again, from there.
    Restore,
    /// A window sent to another workspace (it leaves this one).
    ToWorkspace,
    /// A window that takes the keyboard: a short highlight.
    Focus,
    /// One workspace replacing another on an output (both pictures).
    Switch,
    /// The lock's entrance: its own picture, over black.
    Lock,
    /// The unlock: the lock's last picture going from over the session.
    Unlock,
    /// A window being moved with the pointer, and settling after
    /// (a deformation driven by the compositor's springs).
    Move,
    /// A window drawn through the shader all the time (a post-process: a
    /// tint, unfocused windows desaturated, an outline).
    Post,
}

impl Hook {
    /// Every hook, in the order of their bits in [`Hook::bit`].
    pub const ALL: [Hook; 12] = [
        Hook::Open,
        Hook::Close,
        Hook::Resize,
        Hook::Minimize,
        Hook::Restore,
        Hook::ToWorkspace,
        Hook::Focus,
        Hook::Switch,
        Hook::Lock,
        Hook::Unlock,
        Hook::Move,
        Hook::Post,
    ];

    /// Its name in `[effects]` of a look and `[motion]` of limen.toml.
    pub fn name(self) -> &'static str {
        match self {
            Hook::Open => "open",
            Hook::Close => "close",
            Hook::Resize => "resize",
            Hook::Minimize => "minimize",
            Hook::Restore => "restore",
            Hook::ToWorkspace => "to_workspace",
            Hook::Focus => "focus",
            Hook::Switch => "workspace",
            Hook::Lock => "lock",
            Hook::Unlock => "unlock",
            Hook::Move => "move",
            Hook::Post => "post",
        }
    }

    /// The hook of a name, if there is one.
    pub fn from_name(name: &str) -> Option<Hook> {
        Hook::ALL.into_iter().find(|h| h.name() == name)
    }

    /// Its bit in `limen_window_v1.set_effect_hooks` and the manager's
    /// `effect_hooks` event.
    pub fn bit(self) -> u32 {
        1 << (self as u32)
    }

    /// The function the shader declares for it.
    pub fn function(self) -> &'static str {
        match self {
            Hook::Open => "open_color",
            Hook::Close => "close_color",
            Hook::Resize => "resize_color",
            Hook::Minimize => "minimize_color",
            Hook::Restore => "restore_color",
            Hook::ToWorkspace => "to_workspace_color",
            Hook::Focus => "focus_color",
            Hook::Switch => "workspace_color",
            Hook::Lock => "lock_color",
            Hook::Unlock => "unlock_color",
            Hook::Move => "move_color",
            Hook::Post => "post_color",
        }
    }

    /// The vertex function a shader may declare for it (a deformation of
    /// the window's grid), if the hook can have one.
    pub fn deform(self) -> Option<&'static str> {
        match self {
            Hook::Open => Some("open_deform"),
            Hook::Close => Some("close_deform"),
            Hook::Minimize => Some("minimize_deform"),
            Hook::Restore => Some("restore_deform"),
            Hook::ToWorkspace => Some("to_workspace_deform"),
            Hook::Move => Some("move_deform"),
            _ => None,
        }
    }

    /// Whether the hook belongs to one window (a look's window rules may
    /// choose the windows); the others are the desktop's.
    pub fn per_window(self) -> bool {
        !matches!(self, Hook::Switch | Hook::Lock | Hook::Unlock)
    }

    /// Whether the hook is an animation (off with reduced motion): every
    /// hook but the post-process.
    pub fn animates(self) -> bool {
        self != Hook::Post
    }
}

/// What a shader is given, after its own code (the compositor wraps it so;
/// a shader names none of it itself). `window_picture(coords)` is the
/// window as drawn (for a workspace switch the incoming workspace, for the
/// lock and the unlock the lock's picture), `window_prev_picture(coords)`
/// the picture before (a resize's old size, a switch's outgoing workspace;
/// else transparent). Both premultiplied, linear light, transparent
/// outside the picture.
pub const INTERFACE: &str = r#"
struct EffectPalette {
    accent: vec4<f32>,
    fg: vec4<f32>,
    bg: vec4<f32>,
    surface: vec4<f32>,
    edge: vec4<f32>,
    danger: vec4<f32>,
    warning: vec4<f32>,
    success: vec4<f32>,
}
struct WindowAnim {
    progress: f32,
    progress_raw: f32,
    time: f32,
    seed: f32,
    size: vec2<f32>,
    size_from: vec2<f32>,
    size_to: vec2<f32>,
    scale: f32,
    focused: f32,
    window: vec4<f32>,
    output: vec4<f32>,
    origin: vec2<f32>,
    direction: vec2<f32>,
    params: array<vec4<f32>, 4>,
    palette: EffectPalette,
}
"#;

/// Stand-ins for the picture functions, to check a shader alone (with
/// [`INTERFACE`]): they read nothing.
pub const CHECK_STUBS: &str = r#"
fn window_picture(coords: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(coords, 0.0, 0.0);
}
fn window_prev_picture(coords: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(coords, 0.0, 0.0);
}
"#;

/// The functions that read a picture: each call is one read.
pub const READS: [&str; 2] = ["window_picture", "window_prev_picture"];

/// Names a shader may not declare (beyond every name starting with
/// `limen_`).
pub const RESERVED: [&str; 4] = ["WindowAnim", "EffectPalette", "window_picture", "window_prev_picture"];

/// The colour function's signature, for messages.
pub fn signature(hook: Hook) -> String {
    format!(
        "fn {}(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32>",
        hook.function()
    )
}

/// The deformation's signature, for messages, if the hook has one.
pub fn deform_signature(hook: Hook) -> Option<String> {
    hook.deform()
        .map(|name| format!("fn {name}(grid: vec2<f32>, lag: vec2<f32>, anim: WindowAnim) -> vec2<f32>"))
}

/// The effects limen ships (`shader = "builtin:NAME"` in a look's
/// `[effects]`): (name, hook, WGSL).
pub const LIBRARY: [(&str, Hook, &str); 8] = [
    (
        "scale-fade-open",
        Hook::Open,
        include_str!("../effects/scale-fade-open.wgsl"),
    ),
    (
        "scale-fade-close",
        Hook::Close,
        include_str!("../effects/scale-fade-close.wgsl"),
    ),
    (
        "dissolve-close",
        Hook::Close,
        include_str!("../effects/dissolve-close.wgsl"),
    ),
    (
        "genie-minimize",
        Hook::Minimize,
        include_str!("../effects/genie-minimize.wgsl"),
    ),
    (
        "genie-restore",
        Hook::Restore,
        include_str!("../effects/genie-restore.wgsl"),
    ),
    ("glide", Hook::Switch, include_str!("../effects/glide.wgsl")),
    ("push", Hook::Switch, include_str!("../effects/push.wgsl")),
    ("wobbly", Hook::Move, include_str!("../effects/wobbly.wgsl")),
];

/// The WGSL of a shipped effect for `hook`, by name.
pub fn library(name: &str, hook: Hook) -> Option<&'static str> {
    LIBRARY
        .iter()
        .find(|(n, h, _)| *n == name && *h == hook)
        .map(|(_, _, s)| *s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hooks_have_distinct_names_bits_and_functions() {
        let mut names = std::collections::BTreeSet::new();
        let mut functions = std::collections::BTreeSet::new();
        let mut bits = 0u32;
        for h in Hook::ALL {
            assert!(names.insert(h.name()));
            assert!(functions.insert(h.function()));
            assert_eq!(bits & h.bit(), 0);
            bits |= h.bit();
            assert_eq!(Hook::from_name(h.name()), Some(h));
        }
        assert_eq!(Hook::from_name("nope"), None);
    }
}
