// One instanced quad per drawing: a filled or stroked rounded box, a blurred box (shadow), a glyph from the atlas or
// an image. The clip of a command is evaluated per pixel, so the display list is drawn in paint order with one draw
// call, plus one for every change of the image texture.

struct Globals {
    size: vec2<f32>,
    unused: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(1) @binding(0) var media: texture_2d<f32>;
@group(1) @binding(1) var media_sampler: sampler;

struct Instance {
    @location(0) bounds: vec4<f32>,
    @location(1) shape: vec4<f32>,
    @location(2) clip: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) params: vec4<f32>,
    @location(5) radii: vec4<f32>,
    @location(6) clip_radii: vec4<f32>,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) bounds: vec4<f32>,
    @location(1) @interpolate(flat) shape: vec4<f32>,
    @location(2) @interpolate(flat) clip: vec4<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) params: vec4<f32>,
    @location(5) @interpolate(flat) radii: vec4<f32>,
    @location(6) @interpolate(flat) clip_radii: vec4<f32>,
};

const KIND_FILL: f32 = 0.0;
const KIND_STROKE: f32 = 1.0;
const KIND_SHADOW: f32 = 2.0;
const KIND_GLYPH: f32 = 3.0;
const KIND_MEDIA: f32 = 4.0;
const KIND_SEGMENT: f32 = 5.0;
const KIND_TRIANGLE: f32 = 6.0;
const KIND_PICTURE: f32 = 7.0;
const KIND_GRADIENT: f32 = 8.0;

@vertex
fn vs(@builtin(vertex_index) index: u32, instance: Instance) -> Varyings {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let pixel = instance.bounds.xy + corners[index] * instance.bounds.zw;
    var out: Varyings;
    out.position = vec4<f32>(pixel.x / globals.size.x * 2.0 - 1.0, 1.0 - pixel.y / globals.size.y * 2.0, 0.0, 1.0);
    out.bounds = instance.bounds;
    out.shape = instance.shape;
    out.clip = instance.clip;
    out.color = instance.color;
    out.params = instance.params;
    out.radii = instance.radii;
    out.clip_radii = instance.clip_radii;
    return out;
}

// A capsule of `width` around the segment from `a` to `b`, feathered as `Capsule::coverage` in zelazo-scene: a ramp a
// pixel wide centred on each edge, a line thinner than a pixel a pixel wide with its width as opacity. An end cut
// square (`cut`: 1 the start, 2 the end) is cut across at the end point.
fn capsule_coverage(point: vec2<f32>, a: vec2<f32>, b: vec2<f32>, width: f32, cut: u32) -> f32 {
    let ab = b - a;
    let length_squared = dot(ab, ab);
    var along = 0.0;
    var ends = 1.0;
    if length_squared > 0.0 {
        let raw = dot(point - a, ab) / length_squared;
        let reach = sqrt(length_squared);
        var low = 0.0;
        var high = 1.0;
        // How much of the pixel's span along the line lies between the cut ends: a piece shorter than a pixel
        // covers only its share of it.
        var span_start = raw * reach - 0.5;
        var span_end = raw * reach + 0.5;
        if (cut & 1u) != 0u {
            low = -1.0e6;
            span_start = max(span_start, 0.0);
        }
        if (cut & 2u) != 0u {
            high = 1.0e6;
            span_end = min(span_end, reach);
        }
        ends = clamp(span_end - span_start, 0.0, 1.0);
        along = clamp(raw, low, high);
    }
    let distance = length(point - (a + ab * along));
    return clamp(max(width * 0.5, 0.5) + 0.5 - distance, 0.0, 1.0) * min(width, 1.0) * ends;
}

// The radius of the corner of the quarter `from_centre` lies in; `radii`: top left, top right, bottom right, bottom
// left.
fn corner_radius(from_centre: vec2<f32>, radii: vec4<f32>) -> f32 {
    let side = select(radii.xw, radii.yz, from_centre.x > 0.0);
    return select(side.x, side.y, from_centre.y > 0.0);
}

// Signed distance to a box with rounded corners: negative inside.
fn box_distance(point: vec2<f32>, origin: vec2<f32>, size: vec2<f32>, radii: vec4<f32>) -> f32 {
    let half = size * 0.5;
    let from_centre = point - origin - half;
    let r = clamp(corner_radius(from_centre, radii), 0.0, min(half.x, half.y));
    let q = abs(from_centre) - half + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// How much of the pixel around `q` (from the centre of a corner's circle of radius `r`, folded into its quarter) lies
// inside: the area in eight columns across the flatter direction of the arc, as the reference rasterizer covers it,
// where the distance ramp gives a corner pixel of a small radius about a third more.
fn corner_coverage(q: vec2<f32>, r: f32) -> f32 {
    let along_x = q.y >= q.x;
    let across = select(q.y, q.x, along_x);
    let low = select(q.x, q.y, along_x) - 0.5;
    var sum = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let u = across - 0.5 + (f32(i) + 0.5) / 8.0;
        let top = select(sqrt(max(r * r - u * u, 0.0)), r, u <= 0.0);
        sum += select(clamp(top - low, 0.0, 1.0), 0.0, u > r);
    }
    return sum / 8.0;
}

fn box_coverage(point: vec2<f32>, origin: vec2<f32>, size: vec2<f32>, radii: vec4<f32>) -> f32 {
    let half = size * 0.5;
    let from_centre = point - origin - half;
    let r = clamp(corner_radius(from_centre, radii), 0.0, min(half.x, half.y));
    let q = abs(from_centre) - half + vec2<f32>(r);
    // A pixel across the middle of the box would fold onto itself; the ramp is close enough there.
    if r > 0.0 && all(q > vec2<f32>(-0.5)) && all(abs(from_centre) >= vec2<f32>(0.5)) {
        return corner_coverage(q, r);
    }
    return clamp(0.5 - box_distance(point, origin, size, radii), 0.0, 1.0);
}

// Abramowitz and Stegun 7.1.27, error below 5e-4.
fn erf(x: f32) -> f32 {
    let a = abs(x);
    let t = 1.0 + a * (0.278393 + a * (0.230389 + a * (0.000972 + a * 0.078108)));
    let t2 = t * t;
    return sign(x) * (1.0 - 1.0 / (t2 * t2));
}

// The part of a rounded box's blurred coverage that lies on one horizontal line `y` below the box centre: the box
// spans from `left` to `right` of the centre there, each end curved by its corner's radius (`corners`: top left, top
// right, bottom right, bottom left), and the blur along x of a span has a closed form.
fn shadow_row(x: f32, y: f32, sigma: f32, corners: vec4<f32>, half: vec2<f32>) -> f32 {
    var ends = corners.xy;
    if y > 0.0 {
        ends = corners.wz;
    }
    let delta = min(vec2<f32>(half.y) - ends - vec2<f32>(abs(y)), vec2<f32>(0.0));
    let reach = vec2<f32>(half.x) - ends + sqrt(max(vec2<f32>(0.0), ends * ends - delta * delta));
    let scale = 0.70710678 / sigma;
    return 0.5 * (erf((x + reach.x) * scale) - erf((x - reach.y) * scale));
}

// Gaussian blur of a rounded box, after Evan Wallace's "fast rounded rectangle shadows": exact along x, a few
// samples of the Gaussian along y. `radii` as for `box_distance`.
fn shadow_coverage(point: vec2<f32>, origin: vec2<f32>, size: vec2<f32>, radii: vec4<f32>, sigma: f32) -> f32 {
    let half = size * 0.5;
    let corners = clamp(radii, vec4<f32>(0.0), vec4<f32>(min(half.x, half.y)));
    let p = point - origin - half;
    let low = p.y - half.y;
    let high = p.y + half.y;
    let start = clamp(-3.0 * sigma, low, high);
    let end = clamp(3.0 * sigma, low, high);
    let samples = 8;
    let step = (end - start) / f32(samples);
    var y = start + step * 0.5;
    var value = 0.0;
    for (var i = 0; i < samples; i++) {
        let weight = exp(-0.5 * y * y / (sigma * sigma)) / (2.5066283 * sigma);
        value += shadow_row(p.x, p.y - y, sigma, corners, half) * weight * step;
        y += step;
    }
    return value;
}

// Signed distance of `point` from the line through `a` and `b`, positive on the side of `inside`. The endpoints are
// put in one order first, so the two triangles sharing a diagonal compute bit-identical values with opposite signs. Measured
// from the nearer end, a point at a corner is exactly on every line through it, also where the graphics card fuses a product
// with the sum: noise of either sign there gives the pixel to two triangles or to none.
fn edge_distance(point: vec2<f32>, a: vec2<f32>, b: vec2<f32>, inside: vec2<f32>) -> vec2<f32> {
    var start = a;
    var end = b;
    if b.x < a.x || (b.x == a.x && b.y < a.y) {
        start = b;
        end = a;
    }
    let direction = end - start;
    let side = sign(direction.x * (inside.y - start.y) - direction.y * (inside.x - start.x));
    let offset = point - select(start, end, distance(point, end) < distance(point, start));
    let raw = direction.x * offset.y - direction.y * offset.x;
    return vec2<f32>(raw * side / max(length(direction), 1e-6), side);
}

// How much of a pixel lies inside an edge from `a` to `b` whose inner side is `distance` away (negative outside). An
// edge goes on past its ends as a line does, so outside the triangle it counts only a little past them (a piece also draws the pixels
// at the ends of its neighbour's edge): two lines that meet at a sharp corner stay within half a pixel of each other for
// many pixels past it.
fn outline_coverage(point: vec2<f32>, a: vec2<f32>, b: vec2<f32>, distance: f32) -> f32 {
    let direction = b - a;
    let reach = length(direction);
    let along = dot(point - a, direction) / max(reach, 1e-6);
    if distance < 0.0 && (along < -1.5 || along > reach + 1.5) {
        return 0.0;
    }
    return clamp(0.5 + distance, 0.0, 1.0);
}

// How much of a pixel lies inside two edges that hold the shares `a` and `b` of it, `facing` the dot product of their
// inner normals: the strip left between two edges that face each other, the smaller share when they run the same way,
// the product at a right angle, and in between what lies between those.
fn between_edges(a: f32, b: f32, facing: f32) -> f32 {
    let strip = max(a + b - 1.0, 0.0);
    return mix(a * b, select(min(a, b), strip, facing < 0.0), abs(facing));
}

// The direction of an edge as `turn` in triangles.rs packs it.
fn unpacked_direction(code: f32) -> vec2<f32> {
    let angle = code * (6.28318530718 / 4096.0);
    return vec2<f32>(cos(angle), sin(angle));
}

struct Turn {
    coverage: f32,
    // The edge that cuts the most of the pixel.
    direction: vec2<f32>,
    // The pixel's centre lies in the polygon.
    is_inside: bool,
    // Another triangle at this corner draws the pixel.
    is_foreign: bool,
};

// A pixel within the reach of a corner of the polygon, `offset` from it: how much the polygon's own two edges there leave of it, also
// where this triangle has one of them or none. `arrives` and `leaves` say which of them it has. A pixel outside belongs to
// the triangle that has the edge on its side of the corner.
fn turn_coverage(offset: vec2<f32>, code: f32, arrives: bool, leaves: bool) -> Turn {
    let back = unpacked_direction(floor(code / 4096.0));
    let onward = unpacked_direction(code % 4096.0);
    let before = offset.x * back.y - offset.y * back.x;
    let after = onward.x * offset.y - onward.y * offset.x;
    let convex = onward.x * back.y - onward.y * back.x >= 0.0;
    // A pixel exactly at the corner belongs where one a little further down does, as the split along the diagonals has it.
    let owned = select(offset, vec2<f32>(-1.0 / 1024.0, 1.0), all(offset == vec2<f32>(0.0)));
    let owned_before = owned.x * back.y - owned.y * back.x;
    let owned_after = onward.x * owned.y - onward.y * owned.x;
    var turn: Turn;
    turn.is_inside = select(
        owned_before >= 0.0 || owned_after >= 0.0,
        owned_before >= 0.0 && owned_after >= 0.0,
        convex,
    );
    let nearer_onward = dot(owned, onward - back) > 0.0;
    turn.is_foreign = select(
        !(arrives && !nearer_onward) && !(leaves && nearer_onward),
        (arrives && owned_before < 0.0) || (leaves && owned_after < 0.0),
        turn.is_inside,
    );
    let shares = clamp(vec2<f32>(0.5 + before, 0.5 + after), vec2<f32>(0.0), vec2<f32>(1.0));
    let facing = -dot(back, onward);
    if convex {
        turn.coverage = between_edges(shares.x, shares.y, facing);
        turn.direction = select(onward, -back, shares.x < shares.y);
    } else {
        turn.coverage = 1.0 - between_edges(1.0 - shares.x, 1.0 - shares.y, facing);
        turn.direction = vec2<f32>(0.0);
    }
    return turn;
}

// A piece of a filled polygon: antialiased along the polygon's own edges (bits of `outline`), at its corners by
// `turns`, a hard split along the cut diagonals, where a pixel centre exactly on the line goes to the triangle on one fixed
// side of it.
fn triangle_coverage(point: vec2<f32>, corners: array<vec2<f32>, 3>, turns: vec4<f32>, outline: u32) -> f32 {
    let sides = array<vec2<f32>, 3>(
        edge_distance(point, corners[0], corners[1], corners[2]),
        edge_distance(point, corners[1], corners[2], corners[0]),
        edge_distance(point, corners[2], corners[0], corners[1]),
    );
    // Most pixels of the quad lie wholly beside the triangle or in it, and with it in the polygon.
    let innermost = min(sides[0].x, min(sides[1].x, sides[2].x));
    if innermost <= -1.5 || innermost >= 0.75 {
        return f32(innermost > 0.0);
    }
    let reaches = floor(turns.w / vec3<f32>(16384.0, 128.0, 1.0)) % 128.0 / 8.0;
    var near = 3u;
    var nearest = 16.0;
    for (var i = 0u; i < 3u; i++) {
        let away = distance(point, corners[i]);
        if away < nearest && away < reaches[i] {
            near = i;
            nearest = away;
        }
    }
    var coverage = 1.0;
    var direction = vec2<f32>(0.0);
    var is_outside = false;
    if near < 3u {
        let arrives = (outline & (1u << ((near + 2u) % 3u))) != 0u;
        let leaves = (outline & (1u << near)) != 0u;
        let turn = turn_coverage(point - corners[near], turns[near], arrives, leaves);
        if turn.is_foreign {
            return 0.0;
        }
        coverage = turn.coverage;
        direction = turn.direction;
        is_outside = !turn.is_inside;
    }
    for (var i = 0u; i < 3u; i++) {
        let meets_near = near < 3u && i != (near + 1u) % 3u;
        let is_outline = (outline & (1u << i)) != 0u;
        if meets_near && (is_outline || is_outside) {
            continue;
        }
        let d = sides[i];
        if is_outline {
            let a = corners[i];
            let b = corners[(i + 1u) % 3u];
            let along = normalize(b - a);
            let share = outline_coverage(point, a, b, d.x);
            let combined = between_edges(coverage, share, dot(direction, along));
            if share < coverage {
                direction = along;
            }
            coverage = combined;
        } else if d.x < 0.0 || (d.x == 0.0 && d.y < 0.0) {
            return 0.0;
        }
    }
    return coverage;
}

// The texel of `texels` stretched over `size` under the point `local` from its corner, exactly where the products
// are whole floats: a point on the edge between two texels takes the later one, as the CPU reference does. A
// sampler's own rounding of `local / size` goes either way there.
fn nearest_texel(local: vec2<f32>, size: vec2<f32>, texels: vec2<f32>) -> vec2<f32> {
    let along = local * texels;
    var texel = floor(along / size);
    texel = select(texel, texel + 1.0, (texel + 1.0) * size <= along);
    texel = select(texel, texel - 1.0, texel * size > along);
    return clamp(texel, vec2<f32>(0.0), texels - 1.0);
}

@fragment
fn fs(in: Varyings) -> @location(0) vec4<f32> {
    let point = in.position.xy;
    let kind = in.params.z;
    var coverage = 0.0;
    var color = in.color;
    if kind == KIND_MEDIA {
        // Premultiplied pixels stretched over the box, with hard edges like the reference: a pixel is in or out, and
        // an edge through a pixel's centre leaves the pixel to the box on its left.
        let local = point - in.shape.xy;
        if all(local > vec2<f32>(0.0)) && all(local <= in.shape.zw) {
            coverage = 1.0;
        }
        var at = local / in.shape.zw;
        if in.params.w < 0.0 {
            at = (nearest_texel(local, in.shape.zw, in.params.xy) + 0.5) / in.params.xy;
        }
        color *= textureSampleLevel(media, media_sampler, at, 0.0);
    } else if kind == KIND_SEGMENT {
        coverage = capsule_coverage(point, in.shape.xy, in.shape.zw, in.params.x, u32(in.params.y));
        // The segment before this one was blended already (radii: its start, 1 + its cut): what it covered is
        // topped up to the larger of the two coverages, as the reference covers a line by the most any segment does.
        if in.radii.z > 0.0 {
            let before = capsule_coverage(point, in.radii.xy, in.shape.xy, in.params.x, u32(in.radii.z - 1.0));
            coverage = max(coverage - before, 0.0) / max(1.0 - in.color.a * before, 1.0e-6);
        }
    } else if kind >= KIND_GRADIENT {
        // One stretch of a gradient (see `gradient` in instances.rs); both colors arrive unpremultiplied: mix, then
        // premultiply. The first stretch also takes what lies before the line, the last what lies after it.
        let code = u32(kind - KIND_GRADIENT);
        let stretch = f32((code % 65536u) / 256u);
        let stretches = f32(code % 256u);
        let packed = u32(in.params.w);
        let to = vec4<f32>(
            f32((packed >> 16u) & 255u),
            f32((packed >> 8u) & 255u),
            f32(packed & 255u),
            f32(u32(in.params.y) % 256u),
        ) / 255.0;
        // Sixteenths of a degree; one past the last real angle marks a radial gradient (centre to the corners), and
        // past that a conic one's start angle (around the centre).
        let steps = u32(in.params.y) / 256u;
        let from_centre = point - (in.shape.xy + in.shape.zw * 0.5);
        var along = length(from_centre) / max(length(in.shape.zw) * 0.5, 1e-6);
        if steps < 5760u {
            let angle = radians(f32(steps) / 16.0);
            let direction = vec2<f32>(cos(angle), sin(angle));
            let reach = max((in.shape.z * abs(direction.x) + in.shape.w * abs(direction.y)) * 0.5, 1e-6);
            along = dot(from_centre, direction) / (2.0 * reach) + 0.5;
        } else if steps > 5760u {
            let turned = atan2(from_centre.y, from_centre.x + 1e-9) - radians(f32(steps - 5761u) / 16.0);
            along = fract(turned / 6.28318530718);
        }
        let local = along * stretches - stretch;
        let first = stretch == 0.0;
        let last = stretch == stretches - 1.0;
        if (local >= 0.0 || first) && (local < 1.0 || last) {
            let mixed = mix(in.color, to, clamp(local, 0.0, 1.0));
            color = vec4<f32>(mixed.rgb * mixed.a, mixed.a);
            coverage = box_coverage(point, in.shape.xy, in.shape.zw, in.radii);
        }
    } else if kind == KIND_TRIANGLE {
        let corners = array<vec2<f32>, 3>(in.shape.xy, in.shape.zw, in.params.xy);
        coverage = triangle_coverage(point, corners, in.radii, u32(in.params.w));
    } else if kind == KIND_GLYPH {
        let texel = in.shape.xy + floor(point - in.bounds.xy);
        coverage = textureLoad(atlas, vec2<i32>(texel), 0).r;
    } else if kind == KIND_PICTURE {
        // A glyph in color: red and green over blue and alpha, planes as large as the glyph.
        let texel = vec2<i32>(in.shape.xy + floor(point - in.bounds.xy));
        let plane = vec2<i32>(in.params.xy);
        color *= vec4<f32>(
            textureLoad(atlas, texel, 0).r,
            textureLoad(atlas, texel + vec2<i32>(plane.x, 0), 0).r,
            textureLoad(atlas, texel + vec2<i32>(0, plane.y), 0).r,
            textureLoad(atlas, texel + plane, 0).r,
        );
        coverage = 1.0;
    } else if kind == KIND_SHADOW {
        let sigma = in.params.y;
        if sigma > 0.0 {
            coverage = shadow_coverage(point, in.shape.xy, in.shape.zw, in.radii, sigma);
        } else {
            coverage = box_coverage(point, in.shape.xy, in.shape.zw, in.radii);
        }
    } else {
        coverage = box_coverage(point, in.shape.xy, in.shape.zw, in.radii);
        if kind == KIND_STROKE {
            let width = in.params.y;
            let hole = in.shape.zw - vec2<f32>(2.0 * width);
            if hole.x > 0.0 && hole.y > 0.0 {
                let inner = box_coverage(
                    point,
                    in.shape.xy + vec2<f32>(width),
                    hole,
                    max(in.radii - vec4<f32>(width), vec4<f32>(0.0)),
                );
                coverage = max(coverage - inner, 0.0);
            }
        }
    }
    let edges = clamp(point + vec2<f32>(0.5) - in.clip.xy, vec2<f32>(0.0), vec2<f32>(1.0))
        * clamp(in.clip.zw - point + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
    // A clip with round corners (a menu's) cuts along them too.
    var rounded = 1.0;
    if any(in.clip_radii > vec4<f32>(0.0)) {
        // Not box_coverage: Vivante miscompiles its loop called a second time (EXTERNAL_DEPS.md EN-25).
        rounded = clamp(0.5 - box_distance(point, in.clip.xy, in.clip.zw - in.clip.xy, in.clip_radii), 0.0, 1.0);
    }
    return color * (coverage * edges.x * edges.y * rounded);
}
