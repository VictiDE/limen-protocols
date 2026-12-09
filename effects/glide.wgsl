// A switch of workspace: one sheet, the outgoing workspace moving out and
// the incoming one coming in from the side it is on (below for the next
// one), as the built-in slide draws it.

fn glide_direction(anim: WindowAnim) -> vec2<f32> {
    if all(anim.direction == vec2<f32>(0.0)) {
        return vec2<f32>(0.0, 1.0);
    }
    return anim.direction;
}

fn workspace_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {
    let dir = glide_direction(anim);
    let p = anim.progress_raw;
    let outgoing = window_prev_picture(coords + dir * p);
    let incoming = window_picture(coords - dir * (1.0 - p));
    return incoming + outgoing * (1.0 - incoming.a);
}
