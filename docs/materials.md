# limen_materials_v1

Lets any client ask `limen` to draw a material, such as blurred, refracting glass, under parts of its surface. The XML in `xml/limen-materials-v1.xml` is the protocol; this page explains it.

Why the compositor draws it: only the compositor knows what is behind a surface in the current frame. A client that captures the screen itself is a frame late, pays for the copy, and gets it wrong when it does not know exactly where its surface is (the trials with pleamar's lens under niri showed exactly that).

## Objects

| Interface | Requests | Events |
|---|---|---|
| `limen_material_manager_v1` (global) | `destroy`, `get_surface_materials` | `contrast` |
| `limen_surface_materials_v1` (one per wl_surface) | `destroy`, `get_region` | — |
| `limen_material_region_v1` (one per region) | `destroy`, `set_rounded_rect`, `set_blur`, `set_refraction`, `set_frost`, `set_tint`, `set_rim_light` | — |

## Model

A surface has a list of **regions**. Each region is a rounded rectangle in surface-local logical coordinates with its own material parameters. The compositor draws each region *under* the surface's own pixels: the client draws its text and icons as usual and leaves the glass areas transparent or translucent.

- **Order.** A region created later is drawn above the ones created before it.
- **Backdrop.** Every region of a surface samples the same backdrop: what is drawn behind the surface in this frame. For a subsurface that includes its parent. Overlapping regions do not see each other.
- **Clipping.** Regions are clipped to the surface's size.
- **Transform.** Regions move, scale and fade with the surface, for example when the WM animates the node the surface belongs to, or changes its opacity.

### Double buffering

Every region request, and creating or destroying a region, is pending state applied on the surface's next `wl_surface.commit`, like a buffer or a damage region. For a synchronized subsurface it is applied with the cached state. A client that changes its layout and its material in the same commit gets both in the same frame.

### Typical use: a bar

```
materials = manager.get_surface_materials(surface)
region    = materials.get_region()
region.set_rounded_rect(0, 0, width, 36, 0, 0, 14, 14)   # bottom corners rounded
region.set_blur(24)
region.set_tint(r, g, b, 0xffffffff, 0.35)
region.set_rim_light(0.4, 1)
surface.attach(buffer); surface.commit()
```

When the bar resizes, it sends a new `set_rounded_rect` with the buffer it commits next.

## Parameters and units

Lengths are surface-local logical pixels; amounts are fractions from 0 to 1, sent as `wl_fixed`. A new region starts with every parameter at zero, which draws the backdrop unchanged.

| Request | Arguments | Meaning | Valid |
|---|---|---|---|
| `set_rounded_rect` | `x, y, width, height` (int), four corner radii (fixed) | the shape; radii are clamped so adjacent ones fit their side; 0 width or height draws nothing | sizes and radii ≥ 0 |
| `set_blur` | `radius` | Gaussian standard deviation in logical pixels, like CSS `backdrop-filter: blur()` | ≥ 0; the compositor may cap it |
| `set_refraction` | `depth`, `width` | within a band `width` px wide along the edge the backdrop bends inward, by up to `depth` px at the edge | ≥ 0 |
| `set_frost` | `amount` | fine static grain and diffusion, 0 clear to 1 fully frosted | 0 to 1 |
| `set_tint` | `red, green, blue, alpha` (32-bit each), `amount` | colour mixed over the blurred backdrop with factor `alpha × amount` | amount 0 to 1 |
| `set_rim_light` | `intensity`, `width` | highlight along the inside of the edge | intensity 0 to 1, width ≥ 0 |

Colours are sRGB-encoded with straight (not premultiplied) alpha; each channel is a 32-bit value where `0xffffffff` is 100% (the convention river uses for border colours). The compositor converts them into its linear working space.

This settles the parameter set that `victi-session/docs/architecture.md` lists as not decided. The first milestone needs the shape, blur and tint; refraction, frost and rim light are specified now so clients can send them, and limen may draw them as no-ops until the material pass supports them.

## High contrast

High contrast is the compositor's switch, not a parameter. The manager sends `contrast(normal | high)` once after binding and whenever it changes. In `high`, every region is drawn as an opaque fill in a colour limen chooses (it may use the region's tint colour at full opacity), so text on glass stays readable. Clients may adapt their own colours when they see it.

## Ownership and lifetime

- One `limen_surface_materials_v1` per surface; a second one while the first exists is the `already_exists` error. Destroying it removes every region on the next commit; then a new one may be created.
- Destroying a region removes it on the next commit.
- If the wl_surface is destroyed, its materials object and regions become inert.
- Any client may bind the global. A WM decoration is an ordinary surface of the WM, so the WM can give its frames glass the same way.

## Errors

| Interface | Error | When |
|---|---|---|
| manager | `already_exists` | a second materials object for one surface |
| region | `invalid_shape` | negative width, height or radius |
| region | `invalid_value` | a parameter outside the ranges above |

## Deferred

- Saturation and brightness of the backdrop (the "vibrancy" of some glass designs).
- Rim light colour and light direction; shadows.
- Continuous-curvature (squircle) corners and shapes other than rounded rectangles.
- Reordering regions without recreating them; per-region opacity.
- Assigning a material to another client's surface (an application window, by WM rule): see the decoration workaround in `window-management.md`.
- Mapping `ext-background-effect` onto this pass is limen's business, not this protocol's.
