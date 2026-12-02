# limen_materials_v1

Lets any client ask `limen` to draw a material, such as blurred, refracting glass, under parts of its surface. The XML in `xml/limen-materials-v1.xml` is the protocol; this page explains it.

Why the compositor draws it: only the compositor knows what is behind a surface in the current frame. A client that captures the screen itself is a frame late, pays for the copy, and gets it wrong when it does not know exactly where its surface is (the trials with pleamar's lens under niri showed exactly that).

## Objects

| Interface | Requests | Events |
|---|---|---|
| `limen_material_manager_v1` (global) | `destroy`, `get_surface_materials`, `create_shader` (version 5) | `capabilities` (version 2), `contrast` |
| `limen_surface_materials_v1` (one per wl_surface) | `destroy`, `get_region`, `get_group` (version 4) | — |
| `limen_material_region_v1` (one per region) | `destroy`, `set_rounded_rect`, `set_opacity`, `set_blur`, `set_refraction`, `set_frost`, `set_tint`, `set_rim_light`, `set_saturation` and `set_luminance_range` (version 3), `set_group` (version 4), `set_shader`, `set_parameter`, `set_parameter_colour` (version 5) | — |
| `limen_material_group_v1` (version 4; regions drawn as one glass) | `destroy` | — |
| `limen_material_shader_v1` (version 5; a client's shader) | `destroy` | `ready`, `failed` |

### Versions and capabilities

Version 2 (the sixth revision of the protocols) adds `capabilities(bits)`, sent once right after a bind at version 2, before `contrast`: the compositor's optional features, with the same bits as `limen_window_manager_v1.capabilities`. It is here because this is the global every client of limen binds anyway (the window-management global is only the window manager's). `nested_popups`: an `xdg_popup` may be the parent of another whatever the root of the chain, a layer surface included, so a panel's menu can open its submenu as a nested popup with a nested grab; scaena does that by default when it hears the bit. A client binds `1..=2`; with a compositor of version 1, or bound at 1, it hears no capabilities and assumes none. Everything else is unchanged, so version-1 clients and compositors keep working with version-2 ones.

Version 3 adds the backdrop's tone to a region: `set_saturation` and `set_luminance_range` (see [Backdrop tone](#backdrop-tone-version-3)). They are requests at the end of `limen_material_region_v1`, so no opcode moves. A client tells that the compositor draws them by the version it bound: a manager bound at 3 or later makes regions of version 3, which take them; on an older object the client must not send them (libwayland refuses a request newer than its object). No capability bit is needed for them: a compositor that advertises version 3 draws them. A client that wants them binds `1..=3` and, given 2 or less, falls back (for example to a stronger tint, as before).

Version 4 adds groups ([below](#groups-one-piece-of-glass)): `limen_surface_materials_v1.get_group`, `limen_material_region_v1.set_group` (after version 3's requests at the end of the interface, so no opcode moves) and the `invalid_group` error, and the interface `limen_material_group_v1`. A compositor that advertises 4 has version 3's requests too. A client binds up to the version it knows and uses groups only when the bound version is at least 4; below that it draws the pieces as separate regions or its own way. Older clients and compositors keep working with newer ones.

Version 5 adds material shaders: a client's WGSL function that the compositor draws a region with instead of the built-in material, with the backdrop, 128 `vec4` parameters per region, an outline of its own if it gives one, and the time and pointer when it asks for them. `limen_material_manager_v1.create_shader` makes one from a file descriptor and is answered with `ready` or `failed`; `limen_material_region_v1.set_shader`, `set_parameter` and `set_parameter_colour` (at the end of the interface, no opcode moves) use it. Who may make one, the shader's interface and the limits are on their own page: [material-shaders.md](material-shaders.md). A client uses them only when the bound version is at least 5; below that its regions keep the built-in material, which is also what limen draws whenever a shader is not used.

## Model

A surface has a list of **regions**. Each region is a rounded rectangle in surface-local logical coordinates (`wl_fixed`, so fractional positions and sizes are fine) with its own material parameters and an opacity. The compositor draws each region *under* the surface's own pixels: the client draws its text and icons as usual and leaves the glass areas transparent or translucent.

- **Order.** A region created later is drawn above the ones created before it.
- **Backdrop.** Every region of a surface samples the same backdrop: what is drawn behind the surface in this frame. For a subsurface that includes its parent. Overlapping regions do not see each other.
- **Clipping.** A region is drawn only within the surface (0, 0 to the surface's size). Its shape is not changed to fit: corners outside the surface are cut off, and refraction and rim light follow the region's own edge even where it lies outside.
- **Transform.** Regions move, scale and fade with the surface, for example when the WM animates the node the surface belongs to, or changes its opacity.
- **Opacity.** `set_opacity` fades the whole region (material and edge); it multiplies with the node's opacity. A fading glass goes from the backdrop as it is to the whole material without a jump, without the client scaling every parameter.

### Double buffering

Every region request, and creating or destroying a region, is pending state applied on the surface's next `wl_surface.commit`, like a buffer or a damage region. For a synchronized subsurface it is applied with the cached state. A client that changes its layout and its material in the same commit gets both in the same frame.

### Typical use: a bar

```
materials = manager.get_surface_materials(surface)
region    = materials.get_region()
region.set_rounded_rect(0, 0, width, 36, 0, 0, 14, 14)   # all wl_fixed; bottom corners rounded
region.set_blur(24)
region.set_tint(r, g, b, 0xffffffff, 0.35)
region.set_rim_light(0.4, 1)
surface.attach(buffer); surface.commit()
```

When the bar resizes, it sends a new `set_rounded_rect` with the buffer it commits next.

## Groups: one piece of glass

A **group** (version 4) joins regions of one surface into one piece of glass: their rounded rectangles melt into one outline with concave fillets where they meet, and that outline has one edge, one refracting bevel, one rim light and one material. It is what lets a panel flow out of a bar island like a drop: the island, a short neck and the panel are three members, and nothing shows where they meet.

```
group  = materials.get_group()
island.set_group(group, 0)           # the first member: its fillet is not used
neck.set_group(group, 10)            # melts into the island with fillet 10
sheet.set_group(group, 10)           # and the sheet into both
surface.attach(buffer); surface.commit()
```

As the panel drops, the client sends new `set_rounded_rect`s for the neck and the sheet with each frame, as for any region.

### The outline

Each member i, in drawing order (creation order), has the signed distance d_i(p) to its rounded rectangle, in surface-local logical pixels, negative inside. The group's distance folds them in that order, with member i's fillet k_i:

```
D_0 = d_0
D_i = smin(D_(i-1), d_i, k_i)

smin(a, b, k) = min(a, b) - h² · k / 4,   h = max(k - |a - b|, 0) / k     (k ≥ 0.5)
smin(a, b, k) = min(a, b)                                                (k < 0.5)
```

The glass covers D < 0, its edge is D = 0 (antialiased like a region's), and refraction, the rim light and the edge's direction follow D (the direction is its gradient, the depth under the edge is −D). The fillet scales with the surface like every length.

Why this function: it is closed-form and cheap, so a client can evaluate the same outline to paint its own highlight, border or text clearance along it (scaena's `blend:` is exactly this fold); it changes the union only where two distances are within k of each other; and it is smooth, so the edge's direction, and with it the bend and the light, turns continuously round a fillet. What it gives:

| Situation | Outline |
|---|---|
| every fillet 0 | the plain union of the members |
| two members meeting at a right angle | a concave fillet that leaves each side k from the corner and passes k/4 from the corner on the diagonal; a circular arc of radius k passes at 0.29 k, so it is close to a round fillet of radius k |
| two members closer than k | they melt across the gap |
| two sides parallel and flush near each other | a bulge outwards of up to k/4 where both are within k: square such joins off, or give that member fillet 0 |

### Touching members

A member's side that lies on the opposite side of another member (within 1/256 px) and does not reach past that side's ends is **joined**: the member is taken to reach on into the other across it, and its two corners on that side count as square. So pieces that only touch, a neck hanging from the bottom of an island, melt with no seam: the shared side is inside the glass and gets no edge, bend or rim. Rounded corners on a joined side leave no notches. Joining is a step: a side that moves off its neighbour by more than 1/256 px is no longer joined, so an animation keeps joined sides on each other (a neck growing out of an island keeps its top on the island's bottom), or lets the pieces overlap. Members that overlap need none of this.

### Material, order and limits

- The group is drawn in the place of its **first member** in drawing order, with that member's whole material: blur, refraction, frost, tint, rim light, opacity, the backdrop's tone of version 3 (saturation, vibrance, luminance range), and the parameters of later versions. So a luminance ceiling dims the whole group alike, members and fillets. The other members' parameters are kept but unused while they are members. Non-members keep their places, so a region created after the first member is drawn above the group.
- At most **8 members** are drawn as the group; a ninth and later member is drawn as a region of its own. A member without a shape or of zero size is skipped.
- Fillets above **64** px are drawn as 64; negative ones are `invalid_value`.
- Refraction depth and width are limited to half the smaller side of the group's **largest member** (by its smaller side), so a thin neck does not limit the bend of the whole drop.
- Clipping, transforms, opacity and high contrast apply to the group as to one region. Input never depends on materials: the surface's input region decides where it takes the pointer.
- Membership (`set_group`, a group's `destroy`) is double-buffered like everything else. Destroying a group returns its members to being ordinary regions with their own materials.

### Only one surface

Regions of different surfaces cannot be members of one group (`invalid_group`). Each surface's glass is drawn at that surface's place in the stacking order, from what is behind that surface; a glass spanning two surfaces would have to be drawn from two backdrops at once, or delay one surface's glass until the other's is drawn, and a popup that moves on its own would tear the join. A shell that wants panels to melt into the bar draws them on the bar's surface: a surface as tall as its panels, anchored to the bar's edge, whose input region lets clicks through where nothing is shown.

## Parameters and units

Every argument is a `wl_fixed` except the colour channels. Lengths are surface-local logical pixels; amounts are fractions from 0 to 1. A new region starts with its material at zero (which draws the backdrop unchanged) and its opacity at 1. A value outside a request's valid range is a protocol error; a valid value beyond a stated limit is clamped, never an error.

| Request | Arguments | Meaning | Valid | Limit (clamped) |
|---|---|---|---|---|
| `set_rounded_rect` | `x, y, width, height`, four corner radii | the shape; radii are scaled down together so adjacent ones fit their side; 0 width or height draws nothing | sizes and radii ≥ 0 | — |
| `set_opacity` | `opacity` | fades the whole region; × the node's opacity | 0 to 1 | — |
| `set_blur` | `radius` | Gaussian standard deviation σ of the backdrop blur, in logical pixels, like CSS `backdrop-filter: blur()` | ≥ 0 | σ ≤ 64 (beyond 2 output px per logical px, the compositor may draw the largest blurs smaller) |
| `set_refraction` | `depth`, `width` | within a band `width` px wide along the edge, the backdrop seen through the glass comes from further inside, `depth` px at the very edge, falling to 0 at the band's inner side: what is behind the edge is magnified outwards | ≥ 0 | each ≤ half the region's smaller side; a deep bend is kept from folding over and may be softened |
| `set_frost` | `amount` | roughness of the surface, 0 polished to 1 the roughest drawn: scattering softens the backdrop beyond the blur and spreads a growing share of the light wide (bright areas glow). No grain, no noise | 0 to 1 | — |
| `set_tint` | `red, green, blue, alpha` (32-bit each), `amount` | `backdrop + (colour − backdrop) × alpha × amount`, in linear light, over the blurred, bent and frosted backdrop | amount 0 to 1 | — |
| `set_rim_light` | `intensity`, `width` | white light added in linear light along the inside of the edge, falling to 0 at `width`; less on edges facing away from the compositor's light. Intensity 1 adds at most the compositor's full rim light, at most full white (limen: 0.55) | intensity 0 to 1, width ≥ 0 | a width beyond half the smaller side lights the whole region |
| `set_saturation` (v3) | `saturation`, `vibrance` | the backdrop's saturation around its own luminance, in linear light: 0 grey, 1 unchanged, 2 twice as colourful; vibrance lifts muted colours more than saturated ones | saturation ≥ 0, vibrance 0 to 1 | saturation ≤ 2 |
| `set_luminance_range` (v3) | `floor`, `ceiling` (32-bit each, sRGB-encoded grey levels) | the backdrop's luminance brought between those of the two greys, per pixel, with a soft knee; before the tint | any | a floor above the ceiling is the ceiling |

### Colour

- Colours (the tint, the high-contrast fill) are sRGB-encoded, with the sRGB transfer function; alpha is straight (not premultiplied). Each channel is a 32-bit value where `0xffffffff` is 100% (the convention river uses for border colours).
- The compositor decodes them to linear light and mixes in linear light: blur, the tint mix (`alpha × amount` is a linear-light mix factor), rim light (an amount of linear white) and frost are all computed on linear values; the result is encoded for the output.
- Amounts that are not colours (opacity, frost, tint amount, rim intensity, saturation, vibrance) are plain fractions, not encoded. The luminance floor and ceiling are grey levels, so they are given as colours are: sRGB-encoded 32-bit values (a `wl_fixed` has steps of 1/256, too coarse for a dark level: the luminance of an encoded step near black is 1/3300, of 1/256 in linear light about thirteen of them).
- The order for each pixel: the backdrop blurred, bent and frosted; its saturation; its luminance range; the tint mixed over; the rim light added.

This settles the parameter set that `victi-session/docs/architecture.md` lists as not decided. limen draws all of them.

## Backdrop tone (version 3)

Two requests change the backdrop itself, before the client's tint goes over it. They exist for legibility and for life: a glass with a light tint keeps light text readable over a white window when its backdrop is kept under a ceiling, instead of being tinted almost opaque (VictiDE's shell tinted 46 to 96 % for this before); and a glass can make what it shows a little more colourful, or grey.

Both work per pixel on the backdrop as blurred, bent and frosted. Neither looks at an average over the region: a ceiling must hold under every glyph, also where a small bright window lies behind a glass that is mostly over a dark one, and a per-pixel curve costs nothing more than a few arithmetic operations on the colour already read.

### Saturation and vibrance

With the pixel's colour `c` in linear light, its relative luminance `Y = 0.2126 R + 0.7152 G + 0.0722 B` and its chroma `C = E(max) − E(min)` (E the sRGB encoding, so C is 0 for grey and 1 for a full primary or secondary):

```
factor = saturation × (1 + vibrance × (1 − C))
c'     = max(Y + (c − Y) × factor, 0)
```

The luminance is kept (the mix is around the colour's own grey, in linear light), so saturation does not change what the luminance range sees. Saturation 0 is grey, 1 unchanged, 2 twice as far from grey (the limit). Vibrance (0 to 1) lifts muted colours more than saturated ones, so a backdrop comes alive without strong colours turning garish. Saturation 1 and vibrance 0, the default, leave the backdrop bit for bit as it is.

### Luminance range: a ceiling and a floor

The limits are grey levels, sRGB-encoded like the protocol's colours (32-bit, `0xffffffff` white). Their luminance `D(level)` is the Y above, which is also WCAG's relative luminance. Light text of luminance L, drawn opaque on a glass without tint, reads at a contrast of at least `(L + 0.05) / (D(ceiling) + 0.05)` over any backdrop: for white text at 4.5:1, a ceiling of luminance 0.183, the grey level 0.465 (`0x77054d63`); at 7:1, luminance 0.1, level 0.349. A dark tint over it only raises the contrast.

They are encoded rather than linear because the curve works on the encoded lightness anyway, because a client thinks of them as greys (the darkest and brightest the glass shows), and for precision: the 32-bit channel keeps a floor near black exact, where a `wl_fixed` in linear light would step by 1/256.

The curve is a soft minimum, worked on the backdrop's lightness `l = E(min(Y, 1))` so that its knee is soft where the eye sees it as soft, with `c` the ceiling and `f` the floor (at most `c`), as fractions:

```
below the ceiling   l1 = l / (1 + k·l³)^(1/3),   k = 1/c³ − 1
above the floor     l2 = (f³ + l1³·(1 − f³/c³))^(1/3)
Y' = D(l2)                                        (D: sRGB decoding)
darker:  c' = c × Y'/Y                (the colour kept)
lighter: c' = c + (1 − c)·(Y' − Y)/(1 − Y)   (a veil of white light)
```

- White, and anything brighter, comes to exactly the ceiling; black to exactly the floor; nothing leaves the range, and brighter stays brighter.
- Dark colours are hardly touched by the ceiling, bright ones hardly by the floor: at a ceiling of level 0.465 (luminance 0.183), a mid grey of Y 0.18 comes to 0.115 and a dark one of 0.02 to 0.0196.
- A ceiling of white and a floor of black (the default) leave the backdrop bit for bit as it is; a ceiling of black makes it black.
- Everything is continuous in both limits, so a client animates a dim by sending new limits with its frames.

The curve is that of an earlier glass design for niri (`adaptive-dim`, `L' = L / (1 + k·L³)^(1/3)` with white brought to `1 − dim`), which worked on the luma of sRGB-encoded values; here it works on the lightness of the true luminance, so that the ceiling has a luminance a client can compute a contrast from. That design's `adaptive-dim d` is a ceiling of level `1 − d`: 0.21 (its glass) is 0.79 (luminance 0.59), 0.60 (its widgets) is 0.40 (luminance 0.133). Its `adaptive-boost b`, a uniform veil of `0.15 b` white over encoded values, is close to a floor of level `0.15 b`; the floor here is a soft one that leaves bright colours alone.

### With the rest

- **Blur, refraction, frost**: the tone works on what they give.
- **Tint and rim light** come after it, so the client's own colour is not dimmed or saturated, and the rim may be brighter than the ceiling.
- **Glass on glass**: a region's backdrop includes the glass below it, already toned; the upper one applies its own range again (still within its limits).
- **Opacity** fades the toned glass like the rest of the material.
- **High contrast** replaces the region with its fill: saturation and range have no effect.

## High contrast

High contrast is the compositor's switch, not a parameter. The manager sends `contrast(mode, fill_red, fill_green, fill_blue)` once after binding and whenever the mode or the colour changes. In `high`, every region is drawn as an opaque fill of that colour (sRGB-encoded, opaque) instead of its material, whatever its parameters; its shape, its opacity and the node's opacity still apply. Clients pick foreground colours that are readable on the fill. In `normal` the colour is the one high contrast would use, so a client can prepare. (limen's fill is dark grey, sRGB `#202020`.)

## Ownership and lifetime

- One `limen_surface_materials_v1` per surface; a second one while the first exists is the `already_exists` error. Destroying it removes every region on the next commit; then a new one may be created.
- Destroying a region removes it on the next commit (and from its group).
- Destroying a group returns its members to ordinary regions on the next commit.
- If the wl_surface is destroyed, its materials object, regions and groups become inert; so do the groups of a destroyed materials object.
- Shader objects (version 5) belong to their client and end with it or with `destroy`; regions that used one draw their built-in material from the next frame.
- Any client may bind the global. A WM decoration is an ordinary surface of the WM, so the WM can give its frames glass the same way.

## Errors

| Interface | Error | When |
|---|---|---|
| manager | `already_exists` | a second materials object for one surface |
| region | `invalid_shape` | negative width, height or radius |
| region | `invalid_value` | a parameter outside the ranges above (also a negative fillet, and a shader parameter that is not finite) |
| region | `invalid_group` | `set_group` with a group of another materials object (version 4) |
| region | `invalid_parameter` | `set_parameter` or `set_parameter_colour` with an index of 8 or more (version 5) |

## Deferred

- Rim light colour and light direction; shadows.
- Continuous-curvature (squircle) corners and shapes other than rounded rectangles and their groups (a shader of version 5 can draw any shape inside a region, with its own edge).
- Groups across surfaces (see "Only one surface").
- Reordering regions without recreating them.
- Assigning a material to another client's surface (an application window, by WM rule): see the decoration workaround in `window-management.md`.
- Mapping `ext-background-effect` onto this pass is limen's business, not this protocol's.
