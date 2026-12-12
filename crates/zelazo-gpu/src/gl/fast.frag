// See fast.vert.

uniform sampler2D u_atlas;

FROM_VERTEX vec4 v_color;
SMOOTH_FROM_VERTEX vec3 v_texel;

void main() {
    o_color = v_color * mix(TEXTURE(u_atlas, v_texel.xy).r, 1.0, v_texel.z);
}
