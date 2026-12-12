// One quad per drawing, as in ../scene/shader.wgsl: both shaders must compute the same pixels. Written in what
// GLSL ES 1.00, GLSL ES 3.00 and GLSL 3.30 share; `program.rs` defines the words that differ.

// Width and height of the target; z is 1 for a window, whose first row is its bottom one, and 0 for a texture,
// which is drawn with its first row as the top one; w is the side of the glyph atlas.
uniform vec4 u_target;

ATTRIBUTE vec2 a_corner;
ATTRIBUTE vec4 a_bounds;
ATTRIBUTE vec4 a_shape;
ATTRIBUTE vec4 a_clip;
ATTRIBUTE vec4 a_color;
ATTRIBUTE vec4 a_params;
ATTRIBUTE vec4 a_radii;
ATTRIBUTE vec4 a_clip_radii;

TO_FRAGMENT vec4 v_bounds;
TO_FRAGMENT vec4 v_shape;
TO_FRAGMENT vec4 v_clip;
TO_FRAGMENT vec4 v_color;
TO_FRAGMENT vec4 v_params;
TO_FRAGMENT vec4 v_radii;
TO_FRAGMENT vec4 v_clip_radii;

void main() {
    vec2 pixel = a_bounds.xy + a_corner * a_bounds.zw;
    float down = pixel.y / u_target.y * 2.0 - 1.0;
    gl_Position = vec4(pixel.x / u_target.x * 2.0 - 1.0, u_target.z > 0.5 ? -down : down, 0.0, 1.0);
    v_bounds = a_bounds;
    v_shape = a_shape;
    v_clip = a_clip;
    v_color = a_color;
    v_params = a_params;
    v_radii = a_radii;
    v_clip_radii = a_clip_radii;
    // A picture: where it lies in its texture, as fractions of the texture's side. One in a texture shared with other
    // small pictures has its corner and size packed in twelve bits each and the side last (`Place` in instances).
    if (floor(a_params.z + 0.5) == 4.0) {
        if (a_params.w > 0.0) {
            vec2 corner = vec2(floor(a_params.x / 4096.0), mod(a_params.x, 4096.0));
            vec2 size = vec2(floor(a_params.y / 4096.0), mod(a_params.y, 4096.0));
            v_params = vec4(corner, size) / a_params.w;
        } else if (a_params.w == 0.0) {
            v_params = vec4(0.0, 0.0, 1.0, 1.0);
        }
    }
}
