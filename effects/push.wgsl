// A switch of workspace with depth: the outgoing workspace sinks back
// (smaller, darker) while the incoming one slides over it.
// params[0].x: how small the outgoing one gets (0.5 to 1; 0 means 0.9).

fn push_direction(anim: WindowAnim) -> vec2<f32> {
    if all(anim.direction == vec2<f32>(0.0)) {
        return vec2<f32>(0.0, 1.0);
    }
    return anim.direction;
}

fn workspace_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {
    let dir = push_direction(anim);
    let p = anim.progress;
    var depth = anim.params[0].x;
    if depth <= 0.0 {
        depth = 0.9;
    }
    let s = mix(1.0, clamp(depth, 0.5, 1.0), p);
    let back = (coords - vec2<f32>(0.5)) / s + vec2<f32>(0.5);
    let outgoing = window_prev_picture(back);
    let dim = mix(1.0, 0.55, p);
    let darker = vec4<f32>(outgoing.rgb * dim, outgoing.a) * (1.0 - 0.3 * p);
    let incoming = window_picture(coords - dir * (1.0 - anim.progress_raw));
    return incoming + darker * (1.0 - incoming.a);
}
