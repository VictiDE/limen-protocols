// A window closing: it dissolves in blocks of a few pixels, in random
// order, with an edge of the accent colour where it burns.
// params[0].x: the block size in pixels (0 means 4).

fn fx_hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + vec2<f32>(33.33));
    return fract((r.x + r.y) * r.x);
}

fn close_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {
    var block = anim.params[0].x;
    if block <= 0.0 {
        block = 4.0;
    }
    let cell = floor(coords * anim.size / max(block, 1.0));
    let n = fx_hash(cell + vec2<f32>(anim.seed * 97.0, anim.seed * 41.0));
    let t = anim.progress * 1.1;
    let c = window_picture(coords);
    // 1 where the block is gone.
    let gone = step(n, t);
    let edge = (1.0 - smoothstep(t, t + 0.06, n)) * (1.0 - gone) * (1.0 - anim.progress);
    return c * (1.0 - gone) + anim.palette.accent * edge * c.a;
}
