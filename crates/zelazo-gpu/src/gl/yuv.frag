// The planes of one YUV video frame into the RGBA texture the scene samples, at the shown size of a level of the frame,
// as ../scene/yuv.wgsl does (a pixel of level L the rounded mean Y, U and V of its block of 2^L by 2^L stored pixels).
// TEXEL reads one texel of a plane and PAIR names the two channels of an interleaved one, in the way the level has.
uniform sampler2D u_y;
uniform sampler2D u_u;
uniform sampler2D u_v;
// y_offset, y_scale, c_scale, rv
uniform vec4 u_a;
// gu, gv, bu, where the chroma is: 0 U and V planes, 1 interleaved in the second plane, 2 none (grey), 3 an RGBA plane
// with premultiplied alpha, copied as it is
uniform vec4 u_b;
// pixels across and down that share one chroma sample, then 1 where interleaved chroma is in red and green (a plane
// imported from a DMA-BUF) whatever the level reads uploaded pairs from
uniform vec4 u_c;
// the size of the luma plane, then of a chroma plane
uniform vec4 u_size;
// how a shown pixel's x and y make the stored pixel's x (first two) and y (last two), and where the shown pixel (0, 0)
// is stored
uniform vec4 u_d;
uniform vec2 u_t;
// the side of a level's block (at most 32), then the stored frame's width and height
uniform vec4 u_e;

void main() {
    vec2 shown = floor(gl_FragCoord.xy);
    vec2 stored = vec2(dot(u_d.xy, shown), dot(u_d.zw, shown)) + u_t;
    if (u_b.w > 2.5) {
        o_color = TEXEL(u_y, stored, u_size.xy);
        return;
    }
    // OpenGL ES 2.0 loops only to a constant: up to 32, left where the block ends.
    vec3 sums = vec3(0.0);
    float count = 0.0;
    for (int j = 0; j < 32; j++) {
        if (float(j) >= u_e.x) {
            break;
        }
        for (int i = 0; i < 32; i++) {
            if (float(i) >= u_e.x) {
                break;
            }
            vec2 pixel = stored * u_e.x + vec2(float(i), float(j));
            if (pixel.x >= u_e.y || pixel.y >= u_e.z) {
                continue;
            }
            vec2 chroma = floor(pixel / u_c.xy);
            vec2 uv = vec2(128.0);
            if (u_b.w < 0.5) {
                uv = vec2(TEXEL(u_u, chroma, u_size.zw).r, TEXEL(u_v, chroma, u_size.zw).r) * 255.0;
            } else if (u_b.w < 1.5) {
                vec4 texel = TEXEL(u_u, chroma, u_size.zw);
                uv = (u_c.z > 0.5 ? texel.rg : texel.PAIR) * 255.0;
            }
            // A byte comes back as a number a hair off the whole one where the level gives no exact read.
            sums += floor(vec3(TEXEL(u_y, pixel, u_size.xy).r * 255.0, uv) + 0.5);
            count += 1.0;
        }
    }
    vec3 yuv = floor(sums / max(count, 1.0) + 0.5);
    float luma = u_a.y * (yuv.x - u_a.x);
    float cu = u_a.z * (yuv.y - 128.0);
    float cv = u_a.z * (yuv.z - 128.0);
    vec3 rgb = vec3(luma + u_a.w * cv, luma - (u_b.x * cu + u_b.y * cv), luma + u_b.z * cu);
    o_color = vec4(clamp(floor(rgb + 0.5), vec3(0.0), vec3(255.0)) / 255.0, 1.0);
}
