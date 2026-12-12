// The quads every pixel of which is fully in or fully out: boxes without corners and glyphs on whole pixels, under
// clips on whole pixels (`kinds.rs` picks them). The clip cuts the quad here, and the texel of a glyph is
// interpolated from its corners, so the fragment stage only reads it; the pixels are those of scene.frag.

// As in scene.vert: width and height, 1 for a window (first row at the bottom) and 0 for a texture, the atlas side.
uniform vec4 u_target;

ATTRIBUTE vec2 a_corner;
ATTRIBUTE vec4 a_bounds;
ATTRIBUTE vec4 a_shape;
ATTRIBUTE vec4 a_clip;
ATTRIBUTE vec4 a_color;
ATTRIBUTE vec4 a_params;

TO_FRAGMENT vec4 v_color;
// The texel of the atlas, normalized, and 1 for a box, which reads none.
SMOOTH_TO_FRAGMENT vec3 v_texel;

const float KIND_GLYPH = 3.0;

void main() {
    vec2 pixel = clamp(a_bounds.xy + a_corner * a_bounds.zw, a_clip.xy, a_clip.zw);
    float down = pixel.y / u_target.y * 2.0 - 1.0;
    gl_Position = vec4(pixel.x / u_target.x * 2.0 - 1.0, u_target.z > 0.5 ? -down : down, 0.0, 1.0);
    v_color = a_color;
    bool glyph = floor(a_params.z + 0.5) == KIND_GLYPH;
    v_texel = glyph ? vec3((a_shape.xy + pixel - a_bounds.xy) / u_target.w, 0.0) : vec3(0.0, 0.0, 1.0);
}
