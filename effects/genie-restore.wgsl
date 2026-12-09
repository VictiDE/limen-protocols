// A minimised window shown again: the minimise played backwards, out of
// where its taskbar entry is (or the bottom middle of the screen).

fn genie_target(anim: WindowAnim) -> vec2<f32> {
    return (anim.origin - anim.window.xy) / max(anim.window.zw, vec2<f32>(1.0));
}

fn restore_deform(grid: vec2<f32>, lag: vec2<f32>, anim: WindowAnim) -> vec2<f32> {
    let goal = genie_target(anim);
    var lead = grid.y;
    if goal.y < 0.5 {
        lead = 1.0 - grid.y;
    }
    let behind = 1.0 - lead;
    let back = 1.0 - anim.progress;
    let t = clamp(back * 1.7 - behind * 0.7, 0.0, 1.0);
    let e = t * t * (3.0 - 2.0 * t);
    let narrow = goal.x + (grid.x - 0.5) * 0.1;
    let x = mix(grid.x, narrow, smoothstep(0.0, 0.6, back) * (0.4 + 0.6 * e));
    let y = mix(grid.y, goal.y, e);
    return vec2<f32>(x, y);
}

fn restore_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {
    return window_picture(coords) * smoothstep(0.0, 0.15, anim.progress);
}
