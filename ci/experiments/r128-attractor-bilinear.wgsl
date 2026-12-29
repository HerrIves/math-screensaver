struct Params {
    right:vec4<f32>,
    up:vec4<f32>,
    back:vec4<f32>,
    focus:vec4<f32>,
    viewport:vec4<f32>,
    tint:vec4<f32>,
    head:vec4<f32>,
}
@group(0) @binding(0) var<uniform> p:Params;
@group(0) @binding(1) var<storage, read> points:array<vec4<f32>>;
const COUNT:u32=48000u;
struct Out {
    @builtin(position) pos:vec4<f32>,
    @location(0) ink:vec3<f32>,
}
@vertex
fn vs(@builtin(vertex_index) i:u32)->Out {
    let marker=i>=COUNT*4u;
    var world:vec3<f32>;
    if marker {world=p.head.xyz;} else {world=points[i/4u].xyz;}
    let v=world-p.focus.xyz;
    let q=vec3<f32>(dot(v,p.right.xyz),dot(v,p.up.xyz),dot(v,p.back.xyz));
    let aspect=min(p.viewport.x,p.viewport.y)/p.viewport.xy;
    var xy=q.xy*aspect*p.viewport.z/3.3;
    let depth=clamp(dot(world,p.back.xyz)/7.6+0.5,0.0,1.0);
    // Per-sample emission, additive density from actual overlapping points.
    // The picture's warm rose/violet depth gradient remains, with palette tint.
    let low=vec3<f32>(0.38,0.19,0.72);
    let high=vec3<f32>(0.92,0.46,0.65);
    let warm=mix(mix(low,high,depth),vec3<f32>(1.0,0.89,0.53),0.12);
    var ink=mix(warm,p.tint.xyz,0.15)*0.48;
    if !marker {
        // Four energy-weighted pixel contributions are one true sample.
        // Bilinear subpixel coverage eliminates hard 1px jumps on rotation.
        let pixel=(xy*vec2<f32>(0.5,-0.5)+vec2<f32>(0.5))*p.viewport.xy-vec2<f32>(0.5);
        let f=fract(pixel);
        let corner=vec2<f32>(f32(i%2u),f32((i%4u)/2u));
        let weights=mix(vec2<f32>(1.0)-f,f,corner);
        let center=(floor(pixel)+corner+vec2<f32>(0.5))/p.viewport.xy;
        xy=(center-vec2<f32>(0.5))*vec2<f32>(2.0,-2.0);
        ink*=weights.x*weights.y;
    }
    if marker {
        let m=i-COUNT*4u;
        let off=vec2<f32>(f32(m%3u)-1.0,f32(m/3u)-1.0);
        xy+=off*2.0/p.viewport.xy;
        ink=vec3<f32>(1.0,0.91,0.67)*select(0.13,0.68,m==4u);
    }
    var out:Out;
    out.pos=vec4<f32>(xy,0.5,1.0);
    out.ink=ink;
    return out;
}
@fragment
fn fs(v:Out)->@location(0) vec4<f32> {return vec4<f32>(v.ink,1.0);}
