// A window opening: it grows from a little smaller and fades in.
// params[0].x: the scale it starts at (0.5 to 1; 0 means 0.92).

fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {
    let p = anim.progress;
    var small = anim.params[0].x;
    if small <= 0.0 {
        small = 0.92;
    }
    let s = mix(clamp(small, 0.5, 1.0), 1.0, p);
    let c = (coords - vec2<f32>(0.5)) / s + vec2<f32>(0.5);
    return window_picture(c) * p;
}
