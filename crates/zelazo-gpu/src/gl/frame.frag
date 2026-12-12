// Copies the frame texture, whose first row is the top one, to a window, whose first row is the bottom one. The
// texture is sampled at texel centres without filtering, so the pixels arrive as they are.
uniform sampler2D u_frame;
uniform vec2 u_size;

void main() {
    vec2 at = vec2(gl_FragCoord.x, u_size.y - gl_FragCoord.y) / u_size;
    o_color = vec4(TEXTURE(u_frame, at).rgb, 1.0);
}
