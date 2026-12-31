// Measures what is behind each glass element: mean luminance and contrast.
// The CPU reads the result a frame or two later and adapts tint, shadow and
// label color. One workgroup per element.

struct Probe {
    rect: vec4f,    // pixels
};

struct Stat {
    mean: f32,
    dev: f32,
};

struct Info {
    tex_size: vec2f,
    size: vec2f,
    first: u32,
    behind_r: f32,
    behind_g: f32,
    behind_b: f32,
};

@group(0) @binding(0) var<storage, read> probes: array<Probe>;
@group(0) @binding(1) var<storage, read_write> stats: array<Stat>;
@group(0) @binding(2) var backdrop: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var<uniform> info: Info;

struct BackdropInfo {
    data: vec4f,    // x: first level of the whole blur chain that the texture holds
};
@group(0) @binding(5) var<uniform> backdrop_info: BackdropInfo;

const N: i32 = 8;

@compute @workgroup_size(1)
fn main(@builtin(workgroup_id) id: vec3u) {
    let i = info.first + id.x;
    let r = probes[i].rect;
    let size = max(r.zw - r.xy, vec2f(1.0));
    let lod = clamp(log2(max(size.x, size.y) / f32(N)), 0.0, 4.0);
    var m = 0.0;
    var m2 = 0.0;
    for (var y = 0; y < N; y++) {
        for (var x = 0; x < N; x++) {
            let t = (vec2f(f32(x), f32(y)) + 0.5) / f32(N);
            let p = clamp(mix(r.xy, r.zw, t), vec2f(0.5), info.size - 0.5);
            let b = textureSampleLevel(backdrop, samp, p / info.tex_size, lod - backdrop_info.data.x);
            let c = b.rgb + (1.0 - b.a) * vec3f(info.behind_r, info.behind_g, info.behind_b);
            let l = dot(c, vec3f(0.299, 0.587, 0.114));
            m += l;
            m2 += l * l;
        }
    }
    let k = f32(N * N);
    m /= k;
    stats[i] = Stat(m, sqrt(max(m2 / k - m * m, 0.0)));
}
