// A window moved by the pointer: its grid lags behind on springs (the
// compositor's, from the effect's stiffness and damping), more the farther
// a point is from where it was grabbed.

fn move_deform(grid: vec2<f32>, lag: vec2<f32>, anim: WindowAnim) -> vec2<f32> {
    return grid + lag;
}

fn move_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {
    return window_picture(coords);
}
