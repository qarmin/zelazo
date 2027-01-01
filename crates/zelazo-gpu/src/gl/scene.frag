// The fragment stage of ../scene/shader.wgsl; see there for what each kind of quad is. Written in what GLSL ES 1.00,
// GLSL ES 3.00 and GLSL 3.30 share (`program.rs` defines the words that differ): whole numbers are floats, taken
// apart with floor and mod, and nothing here needs a varying to arrive bit for bit, so it may be interpolated.
// Every program is built for one class of quads (`kinds.rs` defines CLASS_*), so a weak GPU runs only its branch.

uniform vec4 u_target;
uniform sampler2D u_atlas;
uniform sampler2D u_media;

FROM_VERTEX vec4 v_bounds;
FROM_VERTEX vec4 v_shape;
FROM_VERTEX vec4 v_clip;
FROM_VERTEX vec4 v_color;
FROM_VERTEX vec4 v_params;
FROM_VERTEX vec4 v_radii;
FROM_VERTEX vec4 v_clip_radii;

const float KIND_STROKE = 1.0;
const float KIND_SHADOW = 2.0;
const float KIND_GLYPH = 3.0;
const float KIND_MEDIA = 4.0;
const float KIND_SEGMENT = 5.0;
const float KIND_TRIANGLE = 6.0;
const float KIND_GRADIENT = 8.0;

// A whole number that came through a varying. From 2^23 on a float holds nothing but whole numbers, and adding a
// half there would round to the even neighbour.
float whole(float value) {
    return value < 8388608.0 ? floor(value + 0.5) : value;
}

// Whether `flags` has the bit worth `value` (a power of two).
bool has_bit(float flags, float value) {
    return mod(floor(flags / value), 2.0) > 0.5;
}

// Signed distance to a box with rounded corners: negative inside. `radii`: top left, top right, bottom right,
// bottom left.
float box_distance(vec2 point, vec2 origin, vec2 size, vec4 radii) {
    vec2 half_size = size * 0.5;
    vec2 from_centre = point - origin - half_size;
    vec2 side = from_centre.x > 0.0 ? radii.yz : radii.xw;
    float r = clamp(from_centre.y > 0.0 ? side.y : side.x, 0.0, min(half_size.x, half_size.y));
    vec2 q = abs(from_centre) - half_size + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// As `corner_coverage` in ../scene/shader.wgsl.
float corner_coverage(vec2 q, float r) {
    bool along_x = q.y >= q.x;
    float across = along_x ? q.x : q.y;
    float low = (along_x ? q.y : q.x) - 0.5;
    float sum = 0.0;
    for (int i = 0; i < 8; i++) {
        float u = across - 0.5 + (float(i) + 0.5) / 8.0;
        float top = u <= 0.0 ? r : sqrt(max(r * r - u * u, 0.0));
        sum += u > r ? 0.0 : clamp(top - low, 0.0, 1.0);
    }
    return sum / 8.0;
}

float box_coverage(vec2 point, vec2 origin, vec2 size, vec4 radii) {
    vec2 half_size = size * 0.5;
    vec2 from_centre = point - origin - half_size;
    vec2 side = from_centre.x > 0.0 ? radii.yz : radii.xw;
    float r = clamp(from_centre.y > 0.0 ? side.y : side.x, 0.0, min(half_size.x, half_size.y));
    vec2 q = abs(from_centre) - half_size + vec2(r);
    if (r > 0.0 && q.x > -0.5 && q.y > -0.5 && abs(from_centre.x) >= 0.5 && abs(from_centre.y) >= 0.5) {
        return corner_coverage(q, r);
    }
    return clamp(0.5 - box_distance(point, origin, size, radii), 0.0, 1.0);
}

#if defined(CLASS_SHADOW)
// Abramowitz and Stegun 7.1.27, error below 5e-4.
float erf(float x) {
    float a = abs(x);
    float t = 1.0 + a * (0.278393 + a * (0.230389 + a * (0.000972 + a * 0.078108)));
    float t2 = t * t;
    return sign(x) * (1.0 - 1.0 / (t2 * t2));
}

// One row of the blurred box: its ends curved by their corners' radii (top left, top right, bottom right, bottom left).
float shadow_row(float x, float y, float sigma, vec4 corners, vec2 half_size) {
    vec2 ends = y > 0.0 ? corners.wz : corners.xy;
    vec2 delta = min(vec2(half_size.y) - ends - vec2(abs(y)), vec2(0.0));
    vec2 reach = vec2(half_size.x) - ends + sqrt(max(vec2(0.0), ends * ends - delta * delta));
    float scale = 0.70710678 / sigma;
    return 0.5 * (erf((x + reach.x) * scale) - erf((x - reach.y) * scale));
}

float shadow_coverage(vec2 point, vec2 origin, vec2 size, vec4 radii, float sigma) {
    vec2 half_size = size * 0.5;
    vec4 corners = clamp(radii, vec4(0.0), vec4(min(half_size.x, half_size.y)));
    vec2 p = point - origin - half_size;
    float low = p.y - half_size.y;
    float high = p.y + half_size.y;
    float start = clamp(-3.0 * sigma, low, high);
    float end = clamp(3.0 * sigma, low, high);
    float step_size = (end - start) / 8.0;
    float y = start + step_size * 0.5;
    float value = 0.0;
    for (int i = 0; i < 8; i++) {
        float weight = exp(-0.5 * y * y / (sigma * sigma)) / (2.5066283 * sigma);
        value += shadow_row(p.x, p.y - y, sigma, corners, half_size) * weight * step_size;
        y += step_size;
    }
    return value;
}

#endif

#if defined(CLASS_TRIANGLE)
// As in `scene/shader.wgsl`, which says why it measures from the nearer end.
vec2 edge_distance(vec2 point, vec2 a, vec2 b, vec2 inside) {
    vec2 start = a;
    vec2 end = b;
    if (b.x < a.x || (b.x == a.x && b.y < a.y)) {
        start = b;
        end = a;
    }
    vec2 direction = end - start;
    float side = sign(direction.x * (inside.y - start.y) - direction.y * (inside.x - start.x));
    vec2 offset = point - (distance(point, end) < distance(point, start) ? end : start);
    float raw = direction.x * offset.y - direction.y * offset.x;
    return vec2(raw * side / max(length(direction), 1e-6), side);
}

// As in `scene/shader.wgsl`, which says why.
float outline_coverage(vec2 point, vec2 a, vec2 b, float distance_in) {
    vec2 direction = b - a;
    float reach = length(direction);
    float along = dot(point - a, direction) / max(reach, 1e-6);
    if (distance_in < 0.0 && (along < -1.5 || along > reach + 1.5)) {
        return 0.0;
    }
    return clamp(0.5 + distance_in, 0.0, 1.0);
}

float between_edges(float a, float b, float facing) {
    float strip = max(a + b - 1.0, 0.0);
    return mix(a * b, facing < 0.0 ? strip : min(a, b), abs(facing));
}

vec2 unpacked_direction(float code) {
    float angle = code * (6.28318530718 / 4096.0);
    return vec2(cos(angle), sin(angle));
}

const float FOREIGN = -1.0;
const float OUTSIDE = 0.0;
const float INSIDE = 1.0;

// The coverage (x), the direction of the edge that cuts the most (yz) and FOREIGN, OUTSIDE or INSIDE (w).
vec4 turn_coverage(vec2 offset, float code, bool arrives, bool leaves) {
    vec2 back = unpacked_direction(floor(code / 4096.0));
    vec2 onward = unpacked_direction(mod(code, 4096.0));
    float before = offset.x * back.y - offset.y * back.x;
    float after = onward.x * offset.y - onward.y * offset.x;
    bool convex = onward.x * back.y - onward.y * back.x >= 0.0;
    // A pixel exactly at the corner belongs where one a little further down does, as the split along the diagonals has it.
    vec2 owned = offset == vec2(0.0) ? vec2(-1.0 / 1024.0, 1.0) : offset;
    float owned_before = owned.x * back.y - owned.y * back.x;
    float owned_after = onward.x * owned.y - onward.y * owned.x;
    bool inside = convex
        ? owned_before >= 0.0 && owned_after >= 0.0
        : owned_before >= 0.0 || owned_after >= 0.0;
    bool nearer_onward = dot(owned, onward - back) > 0.0;
    bool foreign = inside
        ? (arrives && owned_before < 0.0) || (leaves && owned_after < 0.0)
        : !(arrives && !nearer_onward) && !(leaves && nearer_onward);
    float state = foreign ? FOREIGN : (inside ? INSIDE : OUTSIDE);
    vec2 shares = clamp(vec2(0.5 + before, 0.5 + after), vec2(0.0), vec2(1.0));
    float facing = -dot(back, onward);
    if (convex) {
        return vec4(between_edges(shares.x, shares.y, facing), shares.x < shares.y ? -back : onward, state);
    }
    return vec4(1.0 - between_edges(1.0 - shares.x, 1.0 - shares.y, facing), 0.0, 0.0, state);
}

// One edge of a triangle: the coverage so far (x) cut by it, or -1 when the point is on the other side of a cut
// diagonal, and the direction (yz) of the edge that cut the most. `d` is what `edge_distance` says of it, `state` is that of the pixel at a corner the edge meets.
vec3 edge_coverage(vec3 so_far, vec2 point, vec2 a, vec2 b, vec2 d, bool outlined, float state) {
    if (so_far.x < 0.0 || state == OUTSIDE || (outlined && state == INSIDE)) {
        return so_far;
    }
    if (outlined) {
        vec2 along = normalize(b - a);
        float share = outline_coverage(point, a, b, d.x);
        float combined = between_edges(so_far.x, share, dot(so_far.yz, along));
        return vec3(combined, share < so_far.x ? along : so_far.yz);
    }
    if (d.x < 0.0 || (d.x == 0.0 && d.y < 0.0)) {
        return vec3(-1.0, so_far.yz);
    }
    return so_far;
}

float triangle_coverage(vec2 point, vec2 a, vec2 b, vec2 c, vec4 turns, float outline) {
    vec2 side_ab = edge_distance(point, a, b, c);
    vec2 side_bc = edge_distance(point, b, c, a);
    vec2 side_ca = edge_distance(point, c, a, b);
    float innermost = min(side_ab.x, min(side_bc.x, side_ca.x));
    if (innermost <= -1.5 || innermost >= 0.75) {
        return innermost > 0.0 ? 1.0 : 0.0;
    }
    const float AWAY = 2.0;
    bool ab = has_bit(outline, 1.0);
    bool bc = has_bit(outline, 2.0);
    bool ca = has_bit(outline, 4.0);
    // A corner out of whose reach the pixel is counts as further than any other.
    vec3 reaches = mod(floor(whole(turns.w) / vec3(16384.0, 128.0, 1.0)), 128.0) / 8.0;
    vec3 away = vec3(distance(point, a), distance(point, b), distance(point, c));
    away = mix(away, vec3(16.0), step(reaches, away));
    float nearest = min(away.x, min(away.y, away.z));
    vec4 turn = vec4(1.0, 0.0, 0.0, AWAY);
    // What each edge meets at the corner the pixel is near.
    vec3 states = vec3(AWAY);
    if (nearest < 16.0) {
        if (away.x == nearest) {
            turn = turn_coverage(point - a, whole(turns.x), ca, ab);
            states = vec3(turn.w, AWAY, turn.w);
        } else if (away.y == nearest) {
            turn = turn_coverage(point - b, whole(turns.y), ab, bc);
            states = vec3(turn.w, turn.w, AWAY);
        } else {
            turn = turn_coverage(point - c, whole(turns.z), bc, ca);
            states = vec3(AWAY, turn.w, turn.w);
        }
    }
    if (turn.w == FOREIGN) {
        return 0.0;
    }
    vec3 so_far = edge_coverage(turn.xyz, point, a, b, side_ab, ab, states.x);
    so_far = edge_coverage(so_far, point, b, c, side_bc, bc, states.y);
    so_far = edge_coverage(so_far, point, c, a, side_ca, ca, states.z);
    return max(so_far.x, 0.0);
}

#endif

#if defined(CLASS_SEGMENT)
// As `capsule_coverage` in ../scene/shader.wgsl.
float capsule_coverage(vec2 point, vec2 a, vec2 b, float width, float cut) {
    vec2 ab = b - a;
    float length_squared = dot(ab, ab);
    float along = 0.0;
    float ends = 1.0;
    if (length_squared > 0.0) {
        float raw = dot(point - a, ab) / length_squared;
        float reach = sqrt(length_squared);
        float low = 0.0;
        float high = 1.0;
        float span_start = raw * reach - 0.5;
        float span_end = raw * reach + 0.5;
        if (has_bit(cut, 1.0)) {
            low = -1.0e6;
            span_start = max(span_start, 0.0);
        }
        if (has_bit(cut, 2.0)) {
            high = 1.0e6;
            span_end = min(span_end, reach);
        }
        ends = clamp(span_end - span_start, 0.0, 1.0);
        along = clamp(raw, low, high);
    }
    float distance_to_line = length(point - (a + ab * along));
    return clamp(max(width * 0.5, 0.5) + 0.5 - distance_to_line, 0.0, 1.0) * min(width, 1.0) * ends;
}

// As the segment kind in ../scene/shader.wgsl: topped up over the segment before it.
float segment_coverage(vec2 point) {
    float width = v_params.x;
    float coverage = capsule_coverage(point, v_shape.xy, v_shape.zw, width, whole(v_params.y));
    if (v_radii.z > 0.5) {
        float before = capsule_coverage(point, v_radii.xy, v_shape.xy, width, whole(v_radii.z) - 1.0);
        coverage = max(coverage - before, 0.0) / max(1.0 - v_color.a * before, 1.0e-6);
    }
    return coverage;
}

#endif

#if defined(CLASS_MEDIA)
// As `nearest_texel` in ../scene/shader.wgsl.
vec2 nearest_texel(vec2 local, vec2 size, vec2 texels) {
    vec2 along = local * texels;
    vec2 texel = floor(along / size);
    texel += vec2(lessThanEqual((texel + 1.0) * size, along));
    texel -= vec2(greaterThan(texel * size, along));
    return clamp(texel, vec2(0.0), texels - 1.0);
}
#endif

void main() {
    vec2 point = vec2(gl_FragCoord.x, u_target.z > 0.5 ? u_target.y - gl_FragCoord.y : gl_FragCoord.y);
    float kind = whole(v_params.z);
    float coverage = 0.0;
    vec4 color = v_color;
#if defined(CLASS_MEDIA)
    vec2 local = point - v_shape.xy;
    if (all(greaterThan(local, vec2(0.0))) && all(lessThanEqual(local, v_shape.zw))) {
        coverage = 1.0;
    }
    if (v_params.w < 0.0) {
        vec2 texels = vec2(whole(v_params.x), whole(v_params.y));
        color *= TEXTURE(u_media, (nearest_texel(local, v_shape.zw, texels) + 0.5) / texels);
    } else {
        color *= TEXTURE(u_media, v_params.xy + local / v_shape.zw * v_params.zw);
    }
#elif defined(CLASS_SEGMENT)
    coverage = segment_coverage(point);
#elif defined(CLASS_GRADIENT)
    float code = kind - KIND_GRADIENT;
    float stretch = floor(mod(code, 65536.0) / 256.0);
    float stretches = mod(code, 256.0);
    float rgb_bits = whole(v_params.w);
    float alpha_and_angle = whole(v_params.y);
    vec4 to = vec4(
        floor(rgb_bits / 65536.0),
        mod(floor(rgb_bits / 256.0), 256.0),
        mod(rgb_bits, 256.0),
        mod(alpha_and_angle, 256.0)
    ) / 255.0;
    float steps = floor(alpha_and_angle / 256.0);
    vec2 from_centre = point - (v_shape.xy + v_shape.zw * 0.5);
    float along = length(from_centre) / max(length(v_shape.zw) * 0.5, 1e-6);
    if (steps < 5760.0) {
        float angle = radians(steps / 16.0);
        vec2 direction = vec2(cos(angle), sin(angle));
        float reach = max((v_shape.z * abs(direction.x) + v_shape.w * abs(direction.y)) * 0.5, 1e-6);
        along = dot(from_centre, direction) / (2.0 * reach) + 0.5;
    } else if (steps > 5760.0) {
        float turned = atan(from_centre.y, from_centre.x + 1e-9) - radians((steps - 5761.0) / 16.0);
        along = fract(turned / 6.28318530718);
    }
    float local = along * stretches - stretch;
    bool first = stretch == 0.0;
    bool last = stretch == stretches - 1.0;
    if ((local >= 0.0 || first) && (local < 1.0 || last)) {
        vec4 mixed = mix(v_color, to, clamp(local, 0.0, 1.0));
        color = vec4(mixed.rgb * mixed.a, mixed.a);
        coverage = box_coverage(point, v_shape.xy, v_shape.zw, v_radii);
    }
#elif defined(CLASS_TRIANGLE)
    coverage = triangle_coverage(point, v_shape.xy, v_shape.zw, v_params.xy, v_radii, whole(v_params.w));
#elif defined(CLASS_PICTURE)
    // A glyph in color: red and green over blue and alpha, planes as large as the glyph.
    vec2 texel = v_shape.xy + floor(point - v_bounds.xy) + vec2(0.5);
    vec2 plane = vec2(whole(v_params.x), whole(v_params.y));
    color *= vec4(
        TEXTURE(u_atlas, texel / u_target.w).r,
        TEXTURE(u_atlas, (texel + vec2(plane.x, 0.0)) / u_target.w).r,
        TEXTURE(u_atlas, (texel + vec2(0.0, plane.y)) / u_target.w).r,
        TEXTURE(u_atlas, (texel + plane) / u_target.w).r
    );
    coverage = 1.0;
#elif defined(CLASS_SHADOW)
    float sigma = v_params.y;
    if (sigma > 0.0) {
        coverage = shadow_coverage(point, v_shape.xy, v_shape.zw, v_radii, sigma);
    } else {
        coverage = box_coverage(point, v_shape.xy, v_shape.zw, v_radii);
    }
#else
    if (kind == KIND_GLYPH) {
        // The centre of the glyph's texel, which an unfiltered texture returns as it is.
        vec2 texel = v_shape.xy + floor(point - v_bounds.xy) + vec2(0.5);
        coverage = TEXTURE(u_atlas, texel / u_target.w).r;
    } else {
        coverage = box_coverage(point, v_shape.xy, v_shape.zw, v_radii);
        if (kind == KIND_STROKE) {
            float width = v_params.y;
            vec2 hole = v_shape.zw - vec2(2.0 * width);
            if (hole.x > 0.0 && hole.y > 0.0) {
                float inner = box_coverage(point, v_shape.xy + vec2(width), hole, max(v_radii - vec4(width), vec4(0.0)));
                coverage = max(coverage - inner, 0.0);
            }
        }
    }
#endif
    vec2 edges = clamp(point + vec2(0.5) - v_clip.xy, vec2(0.0), vec2(1.0))
        * clamp(v_clip.zw - point + vec2(0.5), vec2(0.0), vec2(1.0));
    // A clip with round corners (a menu's) cuts along them too.
    float rounded = 1.0;
    if (max(max(v_clip_radii.x, v_clip_radii.y), max(v_clip_radii.z, v_clip_radii.w)) > 0.0) {
        // Not box_coverage: Vivante miscompiles its loop called a second time (EXTERNAL_DEPS.md Tools).
        rounded = clamp(0.5 - box_distance(point, v_clip.xy, v_clip.zw - v_clip.xy, v_clip_radii), 0.0, 1.0);
    }
    o_color = color * (coverage * edges.x * edges.y * rounded);
}
