// Everything that is not glass: fills, strokes, shadows, text, icons, images.

struct Shape {
    rect: vec4f,
    uv: vec4f,          // texture coords, or gradient direction in xy
    color: vec4f,
    color2: vec4f,
    radius: vec2f,
    stroke: f32,
    soft: f32,
    clip: vec4f,
    kind: u32,
    mask: u32,
    power: f32,
    turn: f32,          // around the center, fills and images only
};

@group(0) @binding(3) var<storage, read> shapes: array<Shape>;
@group(1) @binding(0) var glyphs: texture_2d<f32>;
@group(1) @binding(1) var sprites: texture_2d<f32>;
@group(2) @binding(0) var image: texture_2d<f32>;

const RRECT: u32 = 0u;
const GLYPH: u32 = 1u;
const SPRITE: u32 = 2u;
const IMAGE: u32 = 3u;
const ARC: u32 = 4u;
const LINE: u32 = 5u;
// The inside of glass drawn at half resolution: premultiplied, scaled up.
const HALF: u32 = 6u;
const NV12: u32 = 7u;
const WAVES: u32 = 8u;
// An image that leans in space. color2 is how far around both axes, the distance of the eye and the light.
const LEANING: u32 = 9u;
// An image with progressive blur, top scrim, and tint fade sampled from its mipmap pyramid in one pass.
const SOFT_IMAGE: u32 = 10u;

fn bicubic_image(uv: vec2f, lod: u32) -> vec4f {
    let dim = vec2f(textureDimensions(image, i32(lod)));
    let x = uv * dim - 0.5;
    let f = fract(x);
    let i = floor(x);
    let w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
    let w1 = (4.0 - 6.0 * f * f + 3.0 * f * f * f) / 6.0;
    let w3 = f * f * f / 6.0;
    let w2 = 1.0 - w0 - w1 - w3;
    let g0 = w0 + w1;
    let g1 = w2 + w3;
    let h0 = (i - 0.5 + w1 / g0) / dim;
    let h1 = (i + 1.5 + w3 / g1) / dim;
    let fl = f32(lod);
    let a = textureSampleLevel(image, samp, vec2f(h0.x, h0.y), fl);
    let b = textureSampleLevel(image, samp, vec2f(h1.x, h0.y), fl);
    let c = textureSampleLevel(image, samp, vec2f(h0.x, h1.y), fl);
    let d = textureSampleLevel(image, samp, vec2f(h1.x, h1.y), fl);
    return mix(mix(d, c, g0.x), mix(b, a, g0.x), g0.y);
}

// Same palette and resting curves as the software wallpaper. Only the
// wave geometry and the position of the highlights change over time.
fn waves(uv: vec2f, dark: f32, m: vec4f, pixel: vec2f) -> vec3f {
    let a = mix(vec3f(228,246,255), vec3f(11,22,51), dark);
    let b = mix(vec3f(202,192,255), vec3f(33,24,88), dark);
    let c = mix(vec3f(100,155,255), vec3f(24,77,157), dark);
    let d = mix(vec3f(236,255,255), vec3f(113,217,255), dark);
    let e = mix(vec3f(131,117,248), vec3f(117,93,250), dark);
    let f = mix(vec3f(190,234,255), vec3f(8,15,40), dark);
    let x = uv.x - 0.5;
    let t = vec4f(0,1,2,3);
    let glow = (uv - vec2f(0.12 + 0.065*m.y, 0.52 + 0.045*m.w)) * vec2f(3., 2.44949);
    var col = mix(mix(a, b, dot(uv,vec2f(0.68,0.32))), c, exp(-dot(glow,glow))*0.9);
    let bend = sin(x*4.6 + t*1.6 + m*0.25);
    let v = uv.y - (0.34 + 0.15*t + bend*(0.13 + 0.012*m.wxyz)
        - x*(0.16 + t*0.04) + 0.013*m.zwxy);
    let light = 0.5 + 0.5*cos(x*6.0 + t*2.0 + m.yzwx*0.56);
    let shine = light*light;
    let edge = array<vec3f,4>(d,d,e,d);
    let base = array<vec3f,4>(c,e,f,c);
    let rim = exp(-abs(v)*45.) * (0.08 + 0.32*shine);
    let silk = exp(-max(v,vec4f(0.))*9.) * (0.12 + 0.5*shine);
    let cover = clamp(v*G.size.y + 0.5, vec4f(0.), vec4f(1.)) * (0.26 + 0.15*t);
    for (var i = 0; i < 4; i++) {
        col = mix(col, mix(base[i], edge[i], silk[i]), cover[i]);
        col = mix(col, edge[i], rim[i]);
    }
    // Screen-space dither keeps long gradients smooth without temporal noise.
    let noise = fract(52.982 * fract(dot(pixel, vec2f(0.06711056, 0.00583715)))) - 0.5;
    return (col + noise) / 255.;
}

struct VOut {
    @builtin(position) pos: vec4f,
    @location(0) p: vec2f,
    @location(1) t: vec2f,
    @location(2) @interpolate(flat) i: u32,
    @location(3) q: vec2f,   // where p is on the screen
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    let s = shapes[ii];
    let c = quad_corner(vi);
    var lo = s.rect.xy;
    var hi = s.rect.zw;
    if (s.kind == LINE) {
        let r = s.stroke + 1.0;
        lo = min(s.rect.xy, s.rect.zw) - r;
        hi = max(s.rect.xy, s.rect.zw) + r;
    } else if (s.kind == RRECT || s.kind == ARC) {
        let e = s.soft * 2.5 + 1.0;
        lo -= e;
        hi += e;
    }
    var o: VOut;
    o.p = mix(lo, hi, c);
    o.t = mix(s.uv.xy, s.uv.zw, c);
    o.q = o.p;
    if (s.turn != 0.0) {
        if (s.kind == IMAGE) {
            // Room for the soft edge, which no longer runs along the pixels.
            let e = (c * 2.0 - 1.0) * 1.0;
            o.p += e;
            o.t += e * (s.uv.zw - s.uv.xy) / max(s.rect.zw - s.rect.xy, vec2f(1.0));
        }
        let m = (s.rect.xy + s.rect.zw) * 0.5;
        let d = o.p - m;
        let r = vec2f(cos(s.turn), sin(s.turn));
        o.q = m + vec2f(d.x * r.x - d.y * r.y, d.x * r.y + d.y * r.x);
    }
    o.pos = to_ndc(o.q);
    if (s.kind == LEANING) {
        let e = c * 2.0 - 1.0;
        o.p += e;
        o.t += e * (s.uv.zw - s.uv.xy) / max(s.rect.zw - s.rect.xy, vec2f(1.0));
        let m = (s.rect.xy + s.rect.zw) * 0.5;
        let d = o.p - m;
        // Around the vertical axis first, and then around the horizontal one, as in CSS.
        let x = d.x * cos(s.color2.y);
        let back = -d.x * sin(s.color2.y);
        let y = d.y * cos(s.color2.x) - back * sin(s.color2.x);
        let z = d.y * sin(s.color2.x) + back * cos(s.color2.x);
        let w = max(1.0 - z / max(s.color2.z, 1.0), 0.05);
        // With `w` the GPU spreads the picture as a plate in space needs.
        o.q = m + vec2f(x, y) / w;
        o.pos = vec4f(to_ndc(o.q).xy * w, 0.0, w);
    }
    o.i = ii;
    return o;
}

@fragment
fn fs(in: VOut) -> @location(0) vec4f {
    let s = shapes[in.i];
    let p = in.p;
    var cov = 1.0;
    var color = s.color;
    let center = (s.rect.xy + s.rect.zw) * 0.5;
    let half = (s.rect.zw - s.rect.xy) * 0.5;

    if (s.kind == WAVES) {
        let rgb = waves(in.t, s.color.r, s.color2, p);
        return vec4f(rgb, 1.) * s.color.a * clip_coverage(s.clip, p) * mask_coverage(s.mask, p);
    }
    if (s.kind == NV12) {
        // The aligned Y plane is followed by interleaved CbCr at half resolution.
        // Clamp to visible texel centres so the driver padding cannot bleed in.
        let dims = textureDimensions(image);
        let xy = clamp(in.t, vec2f(0.5), s.uv.zw - 0.5);
        // Full-range BT.709, matching the native video processor.
        let y = textureSampleLevel(image, samp, xy / vec2f(dims), 0.0).r;
        let uv = vec2i(i32(xy.x * 0.5)*2, i32(dims.y / 3u * 2u) + i32(xy.y * 0.5));
        let u = textureLoad(image, uv, 0).r - 128.0/255.0;
        let v = textureLoad(image, uv + vec2i(1,0), 0).r - 128.0/255.0;
        let rgb = clamp(vec3f(y + 1.5748*v, y - 0.187324*u - 0.468124*v, y + 1.8556*u), vec3f(0.), vec3f(1.));
        return vec4f(rgb, 1.) * s.color.a * clip_coverage(s.clip, p) * mask_coverage(s.mask, p);
    }
    if (s.kind == HALF) {
        let t = textureSampleLevel(image, samp, in.t, 0.0);
        return t * clip_coverage(s.clip, p) * mask_coverage(s.mask, p);
    }
    if (s.kind == SOFT_IMAGE) {
        let size = max(s.rect.zw - s.rect.xy, vec2f(1.0));
        let v = clamp((p.y - s.rect.y) / size.y, 0.0, 1.0);
        // Once the tint fade reaches 100%, skip texture sampling completely.
        if (s.color2.w >= 0.999 || (s.power < 1.0 && v >= 0.999)) {
            let a = s.color.a * clip_coverage(s.clip, p) * mask_coverage(s.mask, p);
            return vec4f(s.color.rgb * a, a);
        }
        let bt = clamp((v - s.color2.z) / max(1.0 - s.color2.z, 0.001), 0.0, 1.0);
        // Smooth progressive blur curve matching the stepped hero blur without banding.
        let r_px = max(s.color2.x, s.color2.y * pow(bt, 1.25));
        let texels = abs(s.uv.zw - s.uv.xy) * vec2f(textureDimensions(image));
        let ratio = max(texels.x / size.x, texels.y / size.y);
        var t: vec4f;
        if (r_px < 0.35) {
            let lod = max(log2(max(ratio, 0.001)), 0.0);
            if (lod > 0.0) {
                let fine = max(lod - 1.25, 0.0);
                let q = (s.uv.zw - s.uv.xy) / size * 0.2 * min(lod, 1.0);
                let r = vec2f(q.x, -q.y);
                t = (textureSampleLevel(image, samp, in.t + q, fine) + textureSampleLevel(image, samp, in.t - q, fine)
                    + textureSampleLevel(image, samp, in.t + r, fine) + textureSampleLevel(image, samp, in.t - r, fine)) * 0.25;
            } else {
                t = textureSampleLevel(image, samp, in.t, 0.0);
            }
        } else {
            let max_lod_u = max(textureNumLevels(image), 1u) - 1u;
            let max_lod = f32(max_lod_u);
            let lod = clamp(log2(max(ratio, 0.001) * (1.0 + r_px * 0.95)), 0.0, max_lod);
            if (G.quality > 1.5) {
                t = textureSampleLevel(image, samp, in.t, lod);
            } else {
                let l0 = u32(floor(lod));
                let l1 = min(l0 + 1u, max_lod_u);
                let frac = lod - f32(l0);
                let a = select(bicubic_image(in.t, l0), textureSampleLevel(image, samp, in.t, 0.0), l0 == 0u);
                if (frac < 0.02 || l0 == l1) {
                    t = a;
                } else {
                    t = mix(a, bicubic_image(in.t, l1), frac);
                }
            }
        }
        var rgb = t.rgb;
        let scrim_h = s.radius.x;
        let py = p.y - s.rect.y;
        if (scrim_h > 0.0 && py < scrim_h) {
            let sa = s.radius.y * (1.0 - clamp(py / scrim_h, 0.0, 1.0));
            rgb *= 1.0 - sa;
        }
        if (s.power < 1.0) {
            let gt = clamp((v - s.power) / max(1.0 - s.power, 0.001), 0.0, 1.0);
            rgb = mix(rgb, s.color.rgb, gt);
        }
        if (s.color2.w > 0.0) {
            rgb = mix(rgb, s.color.rgb, s.color2.w);
        }
        let a = t.a * s.color.a * clip_coverage(s.clip, p) * mask_coverage(s.mask, p);
        return vec4f(rgb * a, a);
    }
    if (s.kind == GLYPH) {
        cov = textureSampleLevel(glyphs, samp, in.t, 0.0).r;
        if (s.radius.y > 0.0) {
            let edge = s.radius.x;
            let amount = smoothstep(edge - s.radius.y, edge + s.radius.y, p.x);
            color = mix(s.color2, s.color, amount);
        }
    } else if (s.kind == SPRITE) {
        let t = textureSampleLevel(sprites, samp, in.t, 0.0);
        color = vec4f(t.rgb / max(t.a, 1e-4), t.a * s.color.a);
    } else if (s.kind == LINE) {
        let a = s.rect.xy;
        let ab = s.rect.zw - a;
        let h = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-5), 0.0, 1.0);
        let d = length(p - a - ab * h) - s.stroke;
        cov = edge_aa(d);
    } else if (s.kind == ARC) {
        // radius.x = start angle, radius.y = sweep, round caps
        let q = p - center;
        let rr = min(half.x, half.y) - s.stroke;
        var ang = atan2(q.y, q.x) - s.radius.x;
        ang = ang - floor(ang / 6.2831853) * 6.2831853;
        var d: f32;
        if (ang <= s.radius.y) {
            d = abs(length(q) - rr) - s.stroke;
        } else {
            let e0 = vec2f(cos(s.radius.x), sin(s.radius.x)) * rr;
            let e = s.radius.x + s.radius.y;
            let e1 = vec2f(cos(e), sin(e)) * rr;
            d = min(length(q - e0), length(q - e1)) - s.stroke;
        }
        cov = edge_aa(d);
        // The round cap before the start keeps the start color.
        var at = clamp(ang / max(s.radius.y, 1e-3), 0.0, 1.0);
        if (ang > s.radius.y && 6.2831853 - ang < ang - s.radius.y) {
            at = 0.0;
        }
        color = mix(s.color, s.color2, at);
    } else {
        let leans = s.kind == LEANING;
        let d = sd_squircle(p - center, half, select(s.radius, vec2f(0.0), leans), s.power).x;
        if (s.stroke > 0.0) {
            cov = edge_aa(abs(d + s.stroke * 0.5) - s.stroke * 0.5);
        } else if (s.soft > 0.0) {
            cov = 1.0 / (1.0 + exp(d / (s.soft * 0.42)));
        } else {
            cov = edge_aa(d);
        }
        if (s.kind == IMAGE || leans) {
            let texels = abs(s.uv.zw - s.uv.xy) * vec2f(textureDimensions(image));
            let ratio = texels / max(half * 2.0, vec2f(1.0));
            let lod = max(log2(max(max(ratio.x, ratio.y), 0.001)), 0.0);
            var t: vec4f;
            if (lod > 0.0) {
                // The mipmap closest in size is a blurred one. Four samples of a finer one, spread
                // over the pixel, keep more detail and flicker less while the image moves.
                let fine = max(lod - 1.25, 0.0);
                let q = (s.uv.zw - s.uv.xy) / max(half * 2.0, vec2f(1.0)) * 0.2 * min(lod, 1.0);
                let r = vec2f(q.x, -q.y);
                t = (textureSampleLevel(image, samp, in.t + q, fine) + textureSampleLevel(image, samp, in.t - q, fine)
                    + textureSampleLevel(image, samp, in.t + r, fine) + textureSampleLevel(image, samp, in.t - r, fine)) * 0.25;
            } else {
                t = textureSampleLevel(image, samp, in.t, 0.0);
            }
            color = vec4f(t.rgb * s.color.rgb, t.a * s.color.a);
            if (leans && s.color2.w > 0.0) {
                // A little brighter as a whole, and a soft light that wanders against the pointer.
                let lit = clamp(color.rgb * (1.0 + 0.05 * min(s.color2.w / 0.3, 1.0)), vec3f(0.0), vec3f(1.0));
                let spot = 1.0 - 0.5 * vec2f(s.color2.y, s.color2.x) / max(s.radius.x, 1e-3);
                let at = (p - s.rect.xy) / max(half * 2.0, vec2f(1.0));
                let far = length(max(abs(spot), abs(1.0 - spot)) * half * 2.0);
                let r = length((at - spot) * half * 2.0) / max(far, 1.0);
                let light = select(mix(0.1, 0.0, clamp((r - 0.4) / 0.2, 0.0, 1.0)),
                    select(mix(0.2, 0.1, (r - 0.2) / 0.2), mix(0.4, 0.2, r / 0.2), r < 0.2), r < 0.4);
                let soft = select(sqrt(lit), ((16.0 * lit - 12.0) * lit + 4.0) * lit, lit <= vec3f(0.25));
                color = vec4f(mix(lit, soft, light * s.color2.w), color.a);
            }
        } else {
            let t = clamp(dot((p - s.rect.xy) / max(half * 2.0, vec2f(1.0)), s.uv.xy), 0.0, 1.0);
            color = mix(s.color, s.color2, t);
        }
    }

    // Between the corners of a leaning one only its own place is known, and not that on the screen.
    let q = select(in.q, in.pos.xy, s.kind == LEANING);
    let a = color.a * cov * clip_coverage(s.clip, q) * mask_coverage(s.mask, q);
    return vec4f(color.rgb * a, a);
}
