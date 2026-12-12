// One pass of a backdrop's blur: a gaussian along `step` of the window-sized `source`, pixels past the window
// repeating its edge (the CPU reference blurs so). The downward pass also cuts the result to the rounded box.

struct Blur {
    origin: vec2<f32>,
    step: vec2<f32>,
    limit: vec2<f32>,
    sigma: f32,
    reach: f32,
    rect: vec4<f32>,
    radii: vec4<f32>,
    mask: f32,
    unused_x: f32,
    unused_y: f32,
    unused_z: f32,
};

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> blur: Blur;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
}

// As `box_distance` in shader.wgsl.
fn box_distance(point: vec2<f32>, origin: vec2<f32>, size: vec2<f32>, radii: vec4<f32>) -> f32 {
    let half = size * 0.5;
    let from_centre = point - origin - half;
    let side = select(radii.xw, radii.yz, from_centre.x > 0.0);
    let r = clamp(select(side.x, side.y, from_centre.y > 0.0), 0.0, min(half.x, half.y));
    let q = abs(from_centre) - half + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    // The window pixel's centre: `origin` is where the target's first texel lies in the window.
    let point = position.xy + blur.origin;
    let pixel = floor(point);
    let reach = i32(blur.reach);
    let spread = max(blur.sigma * blur.sigma, 1e-6);
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var tap = -reach; tap <= reach; tap++) {
        let along = f32(tap);
        let weight = exp(-0.5 * along * along / spread);
        let at = clamp(pixel + blur.step * along, vec2<f32>(0.0), blur.limit);
        sum += weight * textureLoad(source, vec2<i32>(at), 0);
        total += weight;
    }
    var color = sum / total;
    if blur.mask > 0.5 {
        let distance = box_distance(point, blur.rect.xy, blur.rect.zw, blur.radii);
        color *= clamp(0.5 - distance, 0.0, 1.0);
    }
    return color;
}
