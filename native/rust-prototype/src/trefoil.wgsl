struct Params {
    scene: vec4<f32>,
    camera: vec4<f32>,
}
@group(0) @binding(0) var<uniform> p: Params;

const SEGMENTS: u32 = 1536u;
const TRAIL: f32 = 18.8495559215;
const MESH: u32 = SEGMENTS * 6u;

fn curve(t: f32, age: f32) -> vec3<f32> {
    let drift = age * 0.12;
    return vec3<f32>(sin(t) + 2.0*sin(2.0*t), cos(t)-2.0*cos(2.0*t), -sin(3.0*t))
        + vec3<f32>(sin(t*0.49), cos(t*0.49), sin(t*0.31))*drift;
}
fn rotate(v: vec3<f32>) -> vec3<f32> {
    let a = p.camera.x;
    let b = p.camera.y;
    let x = cos(a)*v.x + sin(a)*v.z;
    let z = -sin(a)*v.x + cos(a)*v.z;
    return vec3<f32>(x, cos(b)*v.y - sin(b)*z, sin(b)*v.y + cos(b)*z);
}
fn projected(v: vec3<f32>) -> vec2<f32> {
    let span = min(p.scene.y, p.scene.z);
    return v.xy * vec2<f32>(span / p.scene.y, span / p.scene.z) * p.camera.z / 3.65;
}
fn ndc_pixel() -> vec2<f32> { return vec2<f32>(2.0 / p.scene.y, 2.0 / p.scene.z); }

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) fade: f32,
    @location(2) @interpolate(flat) kind: u32,
}
@vertex
fn vs(@builtin(vertex_index) i: u32) -> VertexOut {
    var out: VertexOut;
    let phase = p.scene.x * 2.2;
    let head = curve(phase, 0.0);
    let focus = head * p.scene.w;
    let edge = i % 6u;
    let endpoint = select(0.0, 1.0, edge == 1u || edge == 2u || edge == 4u);
    let side = select(-1.0, 1.0, edge == 2u || edge == 4u || edge == 5u);
    if i >= 2u*MESH {
        let uv = vec2<f32>(endpoint*2.0-1.0, side);
        out.pos = vec4<f32>(projected(rotate(head-focus)) + uv*14.0*ndc_pixel(), 0.0, 1.0);
        out.uv = uv;
        out.fade = 1.0;
        out.kind = 2u;
        return out;
    }
    let kind = i / MESH;
    let seg = (i % MESH) / 6u;
    let age = 1.0 - (f32(seg) + endpoint) / f32(SEGMENTS);
    let t = phase - TRAIL*age;
    let v = rotate(curve(t, age) - focus);
    let tangent = rotate(curve(t+0.002, age) - curve(t-0.002, age)).xy;
    let normal = vec2<f32>(-tangent.y,tangent.x) / max(length(tangent),0.00001);
    let fade = pow(clamp(1.0-age,0.0,1.0),1.7);
    let width = select(4.8, 1.1, kind == 1u) * fade;
    out.pos = vec4<f32>(projected(v)+normal*side*width*ndc_pixel(), 0.0, 1.0);
    out.uv = vec2<f32>(side,0.0);
    out.fade = fade * clamp(0.72+0.20*v.z,0.25,1.0);
    out.kind = kind;
    return out;
}
@fragment
fn fs(vertex: VertexOut) -> @location(0) vec4<f32> {
    let gold = vec3<f32>(1.0,0.48,0.07);
    var strength: f32;
    if vertex.kind == 2u {
        let d = dot(vertex.uv,vertex.uv);
        strength = 0.5 * exp(-d*6.0)+1.2*exp(-d*70.0);
        return vec4<f32>(gold*strength+vec3<f32>(0.12)*exp(-d*110.0),1.0);
    }
    strength = exp(-vertex.uv.x*vertex.uv.x*3.0)*vertex.fade*select(0.045,0.55,vertex.kind == 1u);
    return vec4<f32>(gold*strength,1.0);
}
