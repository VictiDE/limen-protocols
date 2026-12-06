# Material shaders (`limen_materials_v1` versions 5 and 6)

A client brings its own WGSL function and limen runs it inside its
compositing pass with the backdrop, as it runs its built-in glass. That is
what other effects need: liquid distortion, ripples, halftone, a pixelated
backdrop, chromatic aberration, grainy frost, other lighting, glass of any
shape inside a region. This page is the design; the XML in
`xml/limen-materials-v1.xml` is the protocol and `materials.md` explains
the rest of it. limen's side (where the code is, what is measured) is in
`limen/docs/material-shaders.md`.

It was written before the code. Differences found while building it are
in "Built" at the end.

## What there was

- `limen_materials_v1` version 4: rounded-rectangle regions under a
  surface with built-in parameters (blur, refraction, frost, tint, rim
  light, the backdrop's tone) and groups of them drawn as one glass.
- limen's window-animation shaders (`limen/docs/animation-shaders.md`):
  one WGSL function written by the user, wrapped by limen with its own
  declarations, checked with naga before wgpu sees it (no entry points, no
  resources, no `override`, the signature, all validation), made into a
  pipeline inside an error scope, falling back to the built-in look on any
  error, one error line per change reported in the log and in a status file
  for the settings window, made again on a new device. Version 5 reuses
  that machinery; there is no second one.

## The protocol

Version 5 only adds; a version-4 client is unchanged. New requests go at
the end of their interfaces, so no opcode moves.

```
limen_material_manager_v1
  request create_shader(id: new_id<limen_material_shader_v1>, name: string,
                        source: fd, size: uint, flags: uint<shader_flags>)   since 5
  enum shader_flags (bitfield): none 0, animated 1, pointer 2                 since 5

limen_material_shader_v1                                                     version 5
  request destroy
  event ready
  event failed(message: string)

limen_material_region_v1
  request set_shader(shader: object<limen_material_shader_v1>, allow-null)   since 5
  request set_parameter(index: uint, x: uint, y: uint, z: uint, w: uint)     since 5
  request set_parameter_colour(index: uint, red: uint, green: uint,
                               blue: uint, alpha: uint)                      since 5
  error invalid_parameter = 3                                                since 5
```

- **The source** comes as a file descriptor the compositor reads `size`
  bytes from (a memfd or any file), not as a string: a Wayland message is
  at most 4 KiB and a shader is often more. At most 64 KiB, UTF-8. `name`
  is what the client calls it (a file name), used in messages only.
- **The answer.** The compositor answers every `create_shader` with
  exactly one of `ready` (checked and compiled: regions given it draw it)
  or `failed(message)` (not used; the message says why, with the line and
  column in the source where there is one). After `ready`, `failed` may
  still come once: the compositor switched the shader off (too slow, the
  GPU refused it, a new device that refused it). After `failed` nothing
  more comes. A region whose shader failed draws the built-in material.
- **Flags.** `animated`: the shader reads the time and wants frames while
  it is shown. `pointer`: it reads the pointer and wants a frame when the
  pointer moves. Without them the shader reads a time of 0 and no pointer,
  and causes no frame by itself.
- **A region's shader** (`set_shader`, double-buffered like everything
  else on a region): the region is drawn by the shader instead of the
  built-in material. Null (the default) is the built-in material. The
  built-in parameters stay and still mean something: `set_blur` is the
  largest blur the shader can read (below) and, with tint, refraction and
  the rest, the look the region falls back to whenever the shader is not
  used. A shader made by another `limen_material_manager_v1` of the same
  client is fine; objects of other clients cannot be named anyway.
- **Parameters**: 128 `vec4<f32>` slots per region (the first eight also
  in `m.params`, every one through `material_param(i)`: room for a
  client's own outline data, such as the 44 shapes of a melted bar), all 0
  to begin with,
  double-buffered, cheap to change every frame (they are copied into a
  uniform buffer; nothing is compiled again). `set_parameter` takes the
  four values as IEEE 754 binary32 bit patterns (a `wl_fixed` steps by
  1/256 and stops at ±8 million; a frequency of 0.003 or a seed of 1e7
  need floats). `set_parameter_colour` takes a colour as the protocol's
  colours are given (sRGB-encoded 32-bit channels, straight alpha) and
  hands the shader linear light with premultiplied alpha, which is what it
  works in. An index of 128 or more is `invalid_parameter`; a value that is
  not finite (NaN, ±∞) is `invalid_value`. Names are the client's
  business: the shader reads slot `i`, and a toolkit maps its names to
  slots (scaena does, in the order a material declares them).
- **Groups**: a group is drawn with its first member's material, so with
  its shader and parameters; the shader sees the group's united outline.
- **Lifetime.** Shader objects belong to the client: destroying one, or
  the client going away, ends it. Regions that use it are then drawn with
  the built-in material from the next frame on (not double-buffered: the
  program is gone), so a client stops using a shader in a commit before it
  destroys it.

### Who may make one

A shader runs inside the compositor's render pass: a heavy or endless one
stalls every output, and what it reads is the screen behind its surface.
So `create_shader` is a privileged request, decided as limen decides its
privileged globals (`protocol::security::is_restricted`):

| Client | `create_shader` |
|---|---|
| unsandboxed (the shell, the window manager, applications started normally) | checked and compiled |
| connected through a `wp_security_context_v1` listener (Flatpak and other sandboxes) | `failed("…sandboxed…")` |
| a test withheld it (`test-withhold-global limen_material_shader_v1`) | the same |

It is the same line as for layer-shell, screen capture, data control and
the virtual keyboard: an unsandboxed client can already read the screen
and cover everything, so a shader gives it nothing new to steal; it can
make frames slow, which the limits below and the watchdog bound. A
sandboxed client is refused at the protocol level (`failed`, never a
protocol error or a disconnection): it binds the global like anyone, gets
version 5, and its regions draw the built-in glass. The global itself
stays visible to everyone, as before.

The rule is the compositor's to tighten; the protocol only says that a
compositor may refuse any client and says why in `failed`.

### Limits

For everyone, whatever their trust:

| Limit | Value | When it is broken |
|---|---|---|
| source size | 64 KiB, UTF-8 | `failed` |
| live shader objects per client | 16 | `failed` for the 17th |
| parameters | 128 × `vec4<f32>` per region (version 6: 256) | `invalid_parameter` |
| a shader's own outline | evaluated once per pixel; its loops count against the same limits; it may not read the backdrop | `failed` |
| `backdrop` and `backdrop_blur` calls | 16 per invocation, counted statically (a call inside a loop counts as many times as the loop runs; through helper functions too) | `failed` |
| loops | only `for` loops with a counter set to a constant, compared with a constant, stepped by a constant and not written inside the loop; at most 64 iterations each and 256 nested | `failed` (`loop`, `while`, and `for` loops limen cannot count) |
| recursion | WGSL has none; naga's front end refuses a function that calls itself, directly or not | `failed` |
| GPU time | the shader's draws in one frame, against a budget (limen: 6 ms); 3 frames over it among its last 10 drawn | switched off: `failed`, the built-in glass, one report |
| what it reads | the backdrop within its region's box grown by 32 logical px; further is clamped to that edge | — |

What these do not catch, and what is left to the watchdog: arithmetic cost
(straight-line code of 64 KiB of transcendental functions; loops of 64 and
256 steps doing a lot each), a region covering a 4K screen, a driver that
compiles or runs something slowly. The watchdog acts only after frames were
slow: up to three slow frames are seen, and a single frame that never ends
is the GPU's to cut (a reset, which limen survives as device loss: a
shader drawn in the last frame before a second loss is switched off as the
likely cause; the first is forgiven, as a suspend or a driver's reset
loses the device too).

## The shader

The client writes one function:

```wgsl
fn material(m: MaterialIn) -> vec4<f32>
```

and limen puts its declarations after it (WGSL declarations may come in any
order, so a message's line and column are the client's own):

```wgsl
struct MaterialIn {
    position: vec2<f32>, // logical px from the top-left corner of the region's box
    uv: vec2<f32>,       // position / size: 0..1 across the box
    size: vec2<f32>,     // the box, logical px (a group: the box around its members)
    distance: f32,       // signed distance to the outline, logical px, negative inside
    normal: vec2<f32>,   // the outline's outward direction there (the distance's gradient)
    scale: f32,          // output pixels per logical pixel
    time: f32,           // seconds; 0 unless `animated`, and 0 with reduced motion
    pointer: vec2<f32>,  // the pointer, in `position`'s coordinates; only with `pointer`
    has_pointer: f32,    // 1 when `pointer` holds one (flag set, pointer on this output)
    blur: f32,           // the most `backdrop_blur` blurs, logical px (σ of set_blur)
    flags: u32,          // MATERIAL_REDUCED_MOTION
    params: array<vec4<f32>, 8>, // the region's first eight parameters
}
const MATERIAL_REDUCED_MOTION: u32 = 1u;
const MATERIAL_PARAMETERS: u32 = 256u;               // 128 on a compositor of version 5
fn backdrop(at: vec2<f32>) -> vec4<f32>              // what is behind, sharp
fn backdrop_blur(at: vec2<f32>, sigma: f32) -> vec4<f32> // blurred with σ (logical px)
fn material_param(i: u32) -> vec4<f32>               // parameter i, 0 to 255 (else 0)
fn material_time() -> f32                            // version 6: m.time, also where there is no MaterialIn
```

### A shader's own outline

A shader may also declare

```wgsl
fn material_outline(p: vec2<f32>) -> f32
```

the signed distance, in logical pixels and negative inside, from the point
`p` (in `m.position`'s coordinates) to the outline the region should
have. The region's rounded rectangle is then only the box it is drawn in
(its radii are not used), and limen cuts, antialiases and lights the
region along the shader's outline instead: `m.distance` is
`material_outline(m.position)` and `m.normal` its gradient (from the
pixel's neighbours, so the outline is evaluated once a pixel), and the
antialiased edge is half a pixel of that gradient. Glass of any shape:
many boxes and ellipses melted with the smooth minimum, drips and necks,
a lobed drop, a wave along the edge, with the shape's data in the
parameters. The outline is a distance, not a mask, so refraction, rim
light and dome effects follow it like the built-in ones follow a rounded
rectangle; an outline that is not an exact distance (a smooth union is
not) only bends a little differently, and its edge is still a pixel wide.
It may not call `backdrop` or `backdrop_blur`, and its loops are held to
the same limits as `material`'s.

- **Outline.** `distance` and `normal` are the ones limen's own glass
  bends and lights with: of the rounded rectangle, or of a group's
  smooth union of its members (`materials.md`, "Groups"). The shader is
  run over the region's box (a pixel beyond the outline for its
  antialiased edge); limen multiplies what it returns by the coverage of
  the outline, the region's and the node's opacity and the node's clip,
  as for its glass. A shader that wants another shape returns alpha 0
  where it wants nothing: glass of any shape inside a region.
- **Backdrop.** `at` is in `position`'s coordinates: `backdrop(m.position)`
  is what is right behind the pixel, `backdrop(m.position + d)` what is
  `d` logical px away. What is behind is what the built-in glass sees:
  everything drawn below the surface in this frame, lower glass and lower
  materials included, never the surface itself. It comes in linear light,
  premultiplied, alpha 1. Reads beyond the reach (the box grown by 32 px)
  are clamped to it. `backdrop_blur` reads limen's blur chain (a ladder of
  Gaussian levels a factor √2 apart, two neighbouring levels mixed to the
  asked variance, each read with a cubic B-spline): σ is clamped to the
  region's `set_blur` value, the largest the chain is made for (so a
  region that blurs says how much with `set_blur`). A blur costs as much
  as a sharp read with one level, eight bilinear fetches with two.
- **Colour.** Linear light, premultiplied alpha, what the backdrop gives
  and what the function returns. limen clamps the result (alpha 0..1,
  colour ≥ 0 and finite), draws a result that is NaN anywhere as
  transparent, and blends it premultiplied over what is below. limen adds
  no dither of its own over a shader's result.
- **Time** is the presentation time of the frame, in seconds since the
  shader object was made. Only with `animated`; with the session's reduced
  motion it is 0 (frozen) and `flags` has `MATERIAL_REDUCED_MOTION`. From
  version 6, `material_time()` is the same time, readable in
  `material_outline`, so an outline can move with it; with `paced` it moves
  in steps (below).
- **The pointer** is where the seat's pointer is, in the region's
  coordinates, also when it is outside the region; only with `pointer`.
  It is the compositor's pointer: a client sees where the pointer is over
  its glass, which it could not see otherwise when the pointer is over
  another surface; it can only draw with it, never read it back.
- **Session flags.** Dark or light is the client's business (it chooses
  its parameters). High contrast and reduced motion are limen's: in high
  contrast no shader runs (below); with reduced motion the time stands.
- **Reserved names**: `MaterialIn`, `material` (the client's),
  `backdrop`, `backdrop_blur`, `MATERIAL_REDUCED_MOTION` and everything
  starting with `limen_`.
- **What a shader may not have**: entry points, resources (`@group`,
  `@binding`, `var<uniform>`, `var<storage>`, `var<workgroup>`),
  `override` declarations; `var<private>` is its own. naga validates the
  whole module with every check, and wgpu's runtime bounds checks stay on
  (indices into arrays are clamped or read zero).

The interface text, and stand-ins to check a shader against it without
limen's declarations, are in the crate (`materials::shader::INTERFACE`,
`materials::shader::CHECK_STUBS`), so that a client can check what it
sends with the same text limen wraps it with.

### The built-in glass as a shader

`limen/examples/materials/glass.wgsl` draws the built-in glass with the
interface alone: the bevel's refraction from `distance` and `normal` (the
displacement profile of the protocol's `set_refraction`, its dispersion),
the blur from `backdrop_blur`, frost's halo, the backdrop's saturation,
the tint and the rim light, each from a parameter. It is what shows that
the interface is enough: a client can make a variant of the built-in look
without limen's help. It is one of the shaders the tests compile.

## Version 6: paced shaders, more parameters

From the Vitreus look (victi-session `docs/look-vitreus.md`):
its Frame layout ripples the glass along the screen's edges, slowly. An
animated shader is drawn at the output's refresh rate for as long as it
is shown, which for a frame round the whole screen is every frame,
forever; and `material_outline` had no time to ripple with. Version 6
only adds:

```
limen_material_manager_v1
  enum shader_flags: paced 4                                                 since 6
fn material_time() -> f32                     (the compositor's, from version 6)
const MATERIAL_FPS: f32 = N;                  (the client's, with paced: 1 to 30)
limen_material_region_v1.set_parameter / set_parameter_colour: index 0 to 255  (from 6)
```

- **paced** (only with `animated`): the time the shader reads is the
  frame's time rounded down to a multiple of 1/N s, N being the source's
  `MATERIAL_FPS`; the compositor schedules frames for it at most N a
  second while it is shown, and none while its output is off (powered
  down), it is behind the lock, off every output or covered by an opaque
  surface. A frame drawn for another reason (a window moving, an animated
  window shader, a capture of the screen) sees the same step of the time
  until the next one, so it repaints nothing of the shader's regions: the
  region's description is its time, which only changes at a step.
  `paced` without `animated`, a source without `MATERIAL_FPS` or with N
  out of 1 to 30 (or not a number): `failed`, never a protocol error.
  With reduced motion the time stands at 0, as for any animated shader.
- **`material_time()`**: the time `m.time` holds, callable anywhere, in
  `material_outline` too. A client sending a shader that reads it to a
  compositor of version 5 (which has no such function) appends
  `materials::shader::TIME_STANDS` (it returns 0) and leaves out `paced`:
  the shader is then still, as version 5 draws it.
- **256 parameters** a region of version 6 (128 for a region of version
  5, whose shaders read the others as 0; `materials::shader::PARAMETERS`
  stays 128, `PARAMETERS_V6` is 256, `parameters(version)` says which).
  The uniform slot of a shader
  region is 4160 bytes instead of 2112 (aligned to 256: 4352 and 2304);
  nothing else grows. Room for a body of about 120 shapes, or a path of
  a few hundred points (scaena's packing).
- **A shader with its own outline that is not used** draws nothing in a
  region of version 6, instead of the built-in material in the region's
  box (the box of a frame round the screen is the screen). The client
  hears `failed` and draws something else; a destroyed shader's regions
  draw the built-in material, as in version 5.

What it costs, measured in limen (`docs/material-shaders.md` there): one
timer wake-up per step while a paced shader is shown, none otherwise, and
the frame of each step.

Rejected: a pace the compositor chooses (`animated` drawn at, say, 30 a
second): the shader's author knows how slow its motion is, and a time
in steps keeps every frame of a step identical, so the damage tracker
does the rest. A pace per region: the time is the shader's, and regions
of one shader would step apart.

## The compositor's side, in short

- **Checking** (`create_shader`, synchronously, before `ready`): the
  animation shaders' steps (size, no entry points or resources or
  overrides, the signature, naga's validation of the whole wrapped module)
  and the limits above (the loop analysis and the static count of backdrop
  reads, on naga's IR); then the pipeline, inside an error scope.
- **Drawing.** A region with a usable shader is one instance of the glass
  pass drawn with that shader's pipeline (the same vertex stage, outline
  and backdrop code as the built-in glass) and a second bind group holding
  its values (time, pointer, parameters). It samples the same backdrop
  capture as built-in glass at its place: glass on glass works, a shader
  sees the materials below it, and a material above sees the shader's
  result.
- **Damage.** A region's drawn description includes its shader, its
  parameters and, only when they are declared, its time and pointer, so a
  change of any repaints it and nothing else does; its backdrop's changes
  repaint it as for built-in glass. A shader that is not `animated` never
  causes a frame by itself: at rest, no frames and no wake-ups.
- **Animated** shaders keep frames coming only while a region of theirs is
  drawn on an output that presents (powered, not covered, not locked away);
  the frames stop when it is hidden, scrolled off, covered by an opaque
  surface or the output is off.
- **High contrast** replaces every region, shader or not, with the
  high-contrast fill. **Lean mode** (the card short of memory) draws every
  region, shader or not, as its tint without capture.
- **Direct scan-out** follows the built-in glass's rule: only a surface
  with nothing drawn over it is scanned out, and its own regions are under
  its opaque buffer, hidden; a shader region anywhere above it composes
  the frame.
- **Device loss**: the pipelines are made again on the new device from the
  checked sources; a shader the new device refuses, or one drawn in the
  last frame before a second loss, is switched off (`failed`).
- **Privacy.** The shader's result goes to the screen only; no request
  returns it. A capture of an output (a screenshot the user allowed) shows
  it like everything on the screen. A capture of one window
  (`ext-image-copy-capture` of a toplevel) renders the window alone over
  the background colour: its materials, shaders included, see only the
  window's own lower surfaces and that colour, never another client's
  pixels.
- **Reporting.** The first error of a shader source is logged once at
  error level; the state of the latest failed or switched-off shaders is in
  a status file next to the animation shaders' one, for the settings
  window. A source switched off by the watchdog stays off for the session:
  making it again answers `failed` at once with the same message, without
  a new report, until the source changes.

## Rejected

- **A string instead of a file descriptor**: Wayland messages are capped
  at 4 KiB.
- **Uniforms by name** (the compositor parsing a struct the shader
  declares): more checking and wire for nothing a toolkit cannot do.
- **Letting the shader draw outside its region**: the region is the unit
  of damage and capture; a glow outside needs a bigger region.
- **Measuring time on the CPU** for the watchdog: what a frame waits for
  depends on everything else in it; the watchdog reads the GPU's
  timestamps around the shader's own draws.
- **Trusting only the window manager and launcher-handed clients**: the
  shell, the main user of materials, is an ordinary unsandboxed client.

## Built

The design above, in limen (`docs/material-shaders.md` there), scaena
(`material`, `victi/materials.md`) and a demo and end-to-end check in
victi-shell (`tests/e2e/materials.scn`, `run.py --materials`). Details
and differences:

- **The source must be a regular file** (a memfd is one): limen reads it
  at offset 0 without waiting on anything the client controls; a pipe or a
  socket is answered `failed`. Not in the first draft: a pipe whose writer
  stays open would have stalled the compositor.
- **Failed objects count** toward a client's 16 while they live, so a
  client cannot make an endless stream of sources for limen to parse.
- **Reporting** uses the animation shaders' own status file,
  `<socket>.shaders`, with a line `material error MESSAGE` for the latest
  shader refused or switched off; victi-settings already shows every
  `error` line of it ("The material shader is not used: …"). The log has
  one error line per source.
- **The withheld name** for tests is `limen_material_shader_v1`
  (`test-withhold-global`); the real rule is the security context.
- **The watchdog**: the budget is 6 ms of GPU time per shader per frame,
  measured with timestamp writes around each shader region's own render
  pass, read back without waiting; 3 frames over it among the shader's last
  10 switch it off. On lavapipe the deliberately heavy test shader (16 × 16
  nested steps of transcendentals over 700 × 350 px) took 36 to 90 ms a
  frame and was switched off after its third; an inverting one over
  200 × 200 px took about 0.2 ms.
- **scaena** sends every parameter with `set_parameter` (it decodes
  colours itself, to linear premultiplied floats), so
  `set_parameter_colour` is exercised by limen's tests and the protocol's
  round trip, not by scaena.
- **After the first build**, from what the Vitreus shell draws
  (a bar of 44 melted
  boxes and ellipses, lobed drops, rims that bulge): a shader's own
  outline (`material_outline`, "A shader's own outline" above) and 128
  parameters instead of 8 (`material_param`), room for the outline's data.
  Both are part of version 5 (nothing was released in between).
- **What a scene's material may not read**: nothing beyond the interface;
  scaena checks a material against `INTERFACE` and `CHECK_STUBS` when the
  scene is read, limen adds the loop and backdrop-read limits when it is
  made, and its answer (`failed: …`) is printed by scaena.
