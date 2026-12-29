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
    let x=dot(v,p.right.xyz);let y=dot(v,p.vertical.xyz);let z=dot(v,p.forward.xyz);
    if in_transition(){return vec3<f32>(x,y,mix(z,-z,p.transition.y));}
    return vec3<f32>(x,y,z);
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
const BODY_HEAD_START:u32=263170u;
struct Out{
 @builtin(position) pos:vec4<f32>,
 @location(0) @interpolate(linear) uv:vec2<f32>,
 @location(1) @interpolate(flat) body:u32,
 @location(2) near:f32,
}
@vertex fn vs(@builtin(vertex_index) i:u32)->Out{
 let body=i/6u; let edge=i%6u;
 let corner=vec2<f32>(select(-1.0,1.0,edge==1u||edge==2u||edge==4u),select(-1.0,1.0,edge==2u||edge==4u||edge==5u));
 let v=camera(curve[BODY_HEAD_START+body].xyz); var out:Out;
 out.body=body;out.uv=corner;
 let w=clip(v,vec2<f32>(0.0)).w;
 if w<CLEAR_NEAR {out.pos=vec4<f32>(2.0,2.0,2.0,1.0);out.near=0.0;return out;}
 out.pos=clip(v,out.uv*6.8*pixel());out.near=smoothstep(CLEAR_NEAR,FADE_NEAR,w);return out;
}
@fragment fn fs(v:Out)->@location(0) vec4<f32>{
 let r=length(v.uv);let glow=(1.0-smoothstep(0.06,1.0,r))*0.48;let core=1.0-smoothstep(0.16,0.44,r);
 let hue=select(vec3<f32>(1.0,0.59,0.22),vec3<f32>(0.18,0.92,0.85),v.body==1u);
 let ink=mix(p.tint.xyz,hue,0.75);let color=ink*glow+mix(ink,vec3<f32>(1.0),0.65)*core;
 return vec4<f32>(color*v.near,1.0);
}
