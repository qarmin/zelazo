// Converts the planes of one YUV video frame into the RGBA texture the scene samples, at the shown size of a level of
// the frame (a turned frame reads each shown pixel from where it is stored). A pixel of level L takes the rounded mean
// Y, U and V of its block of 2^L by 2^L stored pixels (fewer at the right and bottom edges), each pixel bringing the
// chroma sample it is shown with, exactly as the CPU's `yuv_level`; level 0 is the frame's own pixels.

struct Params {
    // y_offset, y_scale, c_scale, rv
    a: vec4<f32>,
    // gu, gv, bu, where the chroma is: 0 U and V planes, 1 interleaved in the second plane, 2 none (grey)
    b: vec4<f32>,
    // pixels across and down that share one chroma sample, then where the shown pixel (0, 0) is stored
    c: vec4<f32>,
    // how a shown pixel's x and y make the stored pixel's x (first two) and y (last two)
    d: vec4<f32>,
    // the side of a level's block, then the stored frame's width and height
    e: vec4<f32>,
}

@group(0) @binding(0) var y_plane: texture_2d<f32>;
@group(0) @binding(1) var u_plane: texture_2d<f32>;
@group(0) @binding(2) var v_plane: texture_2d<f32>;
@group(0) @binding(3) var<uniform> params: Params;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let shown = vec2<i32>(at.xy);
    let m = vec4<i32>(params.d);
    let stored = vec2<i32>(m.x * shown.x + m.y * shown.y, m.z * shown.x + m.w * shown.y) + vec2<i32>(params.c.zw);
    let block = i32(params.e.x);
    let size = vec2<i32>(params.e.yz);
    let subsampling = vec2<i32>(params.c.xy);
    var sums = vec3<f32>(0.0);
    var count = 0.0;
    for (var j = 0; j < block; j++) {
        for (var i = 0; i < block; i++) {
            let pixel = stored * block + vec2<i32>(i, j);
            if pixel.x >= size.x || pixel.y >= size.y {
                continue;
            }
            let chroma = pixel / subsampling;
            var uv = vec2<f32>(128.0);
            if params.b.w < 0.5 {
                uv = vec2<f32>(textureLoad(u_plane, chroma, 0).r, textureLoad(v_plane, chroma, 0).r) * 255.0;
            } else if params.b.w < 1.5 {
                uv = textureLoad(u_plane, chroma, 0).rg * 255.0;
            }
            sums += vec3<f32>(round(textureLoad(y_plane, pixel, 0).r * 255.0), round(uv));
            count += 1.0;
        }
    }
    let yuv = floor(sums / max(count, 1.0) + 0.5);
    let luma = params.a.y * (yuv.x - params.a.x);
    let cu = params.a.z * (yuv.y - 128.0);
    let cv = params.a.z * (yuv.z - 128.0);
    let rgb = vec3<f32>(
        luma + params.a.w * cv,
        luma - (params.b.x * cu + params.b.y * cv),
        luma + params.b.z * cu,
    );
    return vec4<f32>(clamp(round(rgb), vec3<f32>(0.0), vec3<f32>(255.0)) / 255.0, 1.0);
}
