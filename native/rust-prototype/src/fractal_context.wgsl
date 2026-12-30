struct Params {
    scene: vec4<f32>,       // phase, viewport width, height, zoom
    camera: vec4<f32>,      // yaw, pitch, follow mode, projection
    focus: vec4<f32>,       // centered target, open flag
    tint: vec4<f32>,        // RGB, garland flag
    right: vec4<f32>,       // chase right, elapsed seconds
    vertical: vec4<f32>, // chase vertical xyz; w integer effect (0..3), +0.125 particle palette tint
    forward: vec4<f32>, // xyz chase forward, w phase remainder in grid cell
    eye: vec4<f32>, // xyz chase eye, w segment count
    head: vec4<f32>, // CPU path center, w offset into cached world samples
    sparks: array<vec4<f32>,16>, // independent world positions and remaining light
    dust_positions: array<vec4<f32>,30>, // advected xyz, normalized age
    dust_vectors: array<vec4<f32>,30>, // own emission direction, remaining light
    appearance: vec4<f32>, // comet appearance or four star diffraction lengths
    spark_ages: array<vec4<f32>,4>,
    geometry: vec4<f32>, // curve warp, packed path, point head light, material ID
    star_positions: array<vec4<f32>,32>,
    star_origins: array<vec4<f32>,32>,
    ambient_field: array<vec4<f32>,64>,
    transition: vec4<f32>,
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> curve: array<vec4<f32>>;
const NEAR:f32=0.15;
const CLEAR_NEAR:f32=0.20;
const FADE_NEAR:f32=0.85;
const CONTEXT_START:u32=230404u;
fn in_transition()->bool{return p.transition.x>0.5;}
fn direction(v:vec3<f32>)->vec3<f32>{
    if in_transition(){return vec3<f32>(dot(v,p.right.xyz),dot(v,p.vertical.xyz),mix(dot(v,p.forward.xyz),-dot(v,p.forward.xyz),p.transition.y));}
    if p.camera.z>1.5 {return vec3<f32>(dot(v,p.right.xyz),dot(v,p.vertical.xyz),dot(v,p.forward.xyz));}
    let view=u32(p.camera.w);
    var point=v;
    if view==0u || view==4u {point=vec3<f32>(v.x,-v.y,-v.z);}
    if view==2u {point=vec3<f32>(v.x,v.z,-v.y);}
    if view==3u {point=v.yzx;}
    let a=p.camera.x;let b=p.camera.y;
    let x=cos(a)*point.x+sin(a)*point.z;
    let z=-sin(a)*point.x+cos(a)*point.z;
    return vec3<f32>(x,cos(b)*point.y-sin(b)*z,sin(b)*point.y+cos(b)*z);
}
fn camera(v:vec3<f32>)->vec3<f32>{
    if in_transition(){let d=v-p.eye.xyz;return vec3<f32>(dot(d,p.right.xyz),dot(d,p.vertical.xyz),dot(d,p.forward.xyz));}
    if p.camera.z>1.5{return direction(v-p.eye.xyz);}
    return direction(v-p.focus.xyz);
}
fn scale()->vec2<f32>{let span=min(p.scene.y,p.scene.z);return vec2<f32>(span/p.scene.y,span/p.scene.z)*p.scene.w/3.65;}
fn pixel()->vec2<f32>{return vec2<f32>(2.0/p.scene.y,2.0/p.scene.z);}
fn clip(v:vec3<f32>,offset:vec2<f32>)->vec4<f32>{
    if in_transition(){
        let w=1.0+p.transition.y*(0.3-v.z);
        let depth=mix(clamp(0.5-v.z*0.06,0.001,0.999),1.3-v.z-NEAR,p.transition.y);
        return vec4<f32>(v.xy*scale()+offset*w,clamp(depth,0.0,max(w,0.0)),w);
    }
    if p.camera.z>1.5{return vec4<f32>(v.xy*scale()+offset*v.z,v.z-NEAR,v.z);}
    return vec4<f32>(v.xy*scale()+offset,clamp(0.5-v.z*0.06,0.001,0.999),1.0);
}
struct Out {
    @builtin(position) pos:vec4<f32>,
    @location(0) @interpolate(linear) side:f32,
    @location(1) light:f32,
}
@vertex
fn vs(@builtin(vertex_index) i:u32)->Out{
    let edge=i%6u; let seg=i/6u;
    let endpoint=select(0.0,1.0,edge==1u||edge==2u||edge==4u);
    let side=select(-1.0,1.0,edge==2u||edge==4u||edge==5u);
    let a=curve[CONTEXT_START+seg*2u];let b=curve[CONTEXT_START+seg*2u+1u];
    var va=camera(a.xyz);var vb=camera(b.xyz);
    var ca=clip(va,vec2<f32>(0.0));var cb=clip(vb,vec2<f32>(0.0));
    var out:Out;
    if ca.w<CLEAR_NEAR && cb.w<CLEAR_NEAR {out.pos=vec4<f32>(2.0,2.0,2.0,1.0);out.side=side;out.light=0.0;return out;}
    if ca.w<CLEAR_NEAR {let t=(CLEAR_NEAR-ca.w)/max(cb.w-ca.w,0.00001);va=mix(va,vb,t);ca=clip(va,vec2<f32>(0.0));}
    if cb.w<CLEAR_NEAR {let t=(CLEAR_NEAR-cb.w)/max(ca.w-cb.w,0.00001);vb=mix(vb,va,t);cb=clip(vb,vec2<f32>(0.0));}
    let delta=(cb.xy/cb.w-ca.xy/ca.w)/pixel();
    let tangent=delta/max(length(delta),0.00001);
    let normal=vec2<f32>(-tangent.y,tangent.x);
    let v=mix(va,vb,endpoint);
    out.pos=clip(v,(normal*side*1.35+tangent*(endpoint*2.0-1.0)*0.25)*pixel());
    out.side=side;
    let near=smoothstep(CLEAR_NEAR,FADE_NEAR,mix(ca.w,cb.w,endpoint));
    let depth=clamp(0.68+0.12*direction(mix(a.xyz,b.xyz,endpoint)).z,0.25,1.0);
    out.light=a.w*depth*near;
    return out;
}
@fragment
fn fs(v:Out)->@location(0) vec4<f32>{
    let coverage=1.0-smoothstep(0.25,1.0,abs(v.side));
    let ink=mix(p.tint.xyz,vec3<f32>(0.65,0.78,1.0),0.20);
    return vec4<f32>(ink*v.light*coverage,1.0);
}
