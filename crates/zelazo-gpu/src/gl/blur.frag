// One pass of a backdrop's blur, as blur.wgsl: a gaussian along `u_step` of the window-sized `u_source`, pixels past
// the window repeating its edge; the downward pass (`u_blur.z`) also cuts the result to the rounded box. Targets are
// textures, so a fragment's row is the window's row.
uniform sampler2D u_source;
uniform vec2 u_size;
uniform vec2 u_origin;
uniform vec2 u_step;
// The standard deviation, the taps on each side, whether to cut to the box.
uniform vec4 u_blur;
uniform vec4 u_rect;
// The radius of each corner of the box: top left, top right, bottom right, bottom left.
uniform vec4 u_radii;

// The most taps on each side: three times `MAX_BACKDROP_BLUR`.
#define MOST_TAPS 96

// As `box_distance` in scene.frag.
float box_distance(vec2 point, vec2 origin, vec2 size, vec4 radii) {
    vec2 half_size = size * 0.5;
    vec2 from_centre = point - origin - half_size;
    vec2 side = from_centre.x > 0.0 ? radii.yz : radii.xw;
    float r = clamp(from_centre.y > 0.0 ? side.y : side.x, 0.0, min(half_size.x, half_size.y));
    vec2 q = abs(from_centre) - half_size + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

void main() {
    vec2 point = gl_FragCoord.xy + u_origin;
    vec2 pixel = floor(point);
    float spread = max(u_blur.x * u_blur.x, 1e-6);
    vec4 sum = vec4(0.0);
    float total = 0.0;
    // GLSL ES 1.00 wants loops of a constant length.
    for (int i = -MOST_TAPS; i <= MOST_TAPS; i++) {
        float along = float(i);
        if (abs(along) <= u_blur.y) {
            float weight = exp(-0.5 * along * along / spread);
            vec2 at = clamp(pixel + u_step * along, vec2(0.0), u_size - 1.0);
            sum += weight * TEXEL(u_source, at, u_size);
            total += weight;
        }
    }
    vec4 color = sum / total;
    if (u_blur.z > 0.5) {
        color *= clamp(0.5 - box_distance(point, u_rect.xy, u_rect.zw, u_radii), 0.0, 1.0);
    }
    o_color = color;
}
