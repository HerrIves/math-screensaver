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
    @builtin(position) pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec3<f32>,
}
@vertex
fn surface_vs(@location(0) position:vec3<f32>, @location(1) normal:vec3<f32>, @location(2) uv:vec3<f32>)->Out {
    var out: Out;
    out.pos=clip(camera(position),vec2<f32>(0.0));
    out.normal=normal;
    out.uv=uv;
    return out;
}
@fragment
fn surface_fs(v:Out)->@location(0) vec4<f32>{
    let t=v.uv.x;
    let u=v.uv.y;
    let gold=vec3<f32>(1.0,0.70,0.27);
    let rose=vec3<f32>(0.90,0.20,0.43);
    let purple=vec3<f32>(0.30,0.065,0.60);
    let teal=vec3<f32>(0.023,0.55,0.61);
    var ink=mix(gold,rose,clamp((u+1.0)*0.46+0.12*sin(t*0.8),0.0,1.0));
    ink=mix(ink,purple,clamp((u-0.20)*1.3,0.0,0.9));
    ink=mix(ink,teal,clamp((-u-0.40)*1.4,0.0,0.85));
    // Derivative-filtered filigree: maintain tiny rib detail when magnified
    // without undersampling distant stripes, texture uploads or ray marching.
    let ph=32.0*t+8.0*u+7.0*u*u;
    let attenuation=1.0-smoothstep(0.55,3.14159,fwidth(ph));
    let rib=0.5+0.5*cos(ph)*attenuation;
    let lip=smoothstep(0.78,0.98,u)*(0.4+0.6*rib);
    ink=mix(ink,gold,lip*0.62);
    let n=normalize(v.normal);
    let light=abs(dot(n,vec3<f32>(-0.42,-0.51,0.75)));
    let highlight=abs(dot(n,vec3<f32>(-0.18,-0.26,0.948)));
    let h2=highlight*highlight; let h4=h2*h2; let h8=h4*h4;
    let fineph=98.0*t+18.0*u+8.0*u*u+1.6*sin(8.0*t+3.0*u);
    let fineattenuation=1.0-smoothstep(0.45,3.14159,fwidth(fineph));
    let finewave=max(0.0,cos(fineph));
    let fine=finewave*finewave*finewave*fineattenuation;
    ink=mix(ink,gold,0.38*fine*(0.25+0.75*(1.0-abs(u))));
    let diffuse=(0.54+0.46*light)*(0.82+0.18*rib);
    let silk=mix(ink,p.tint.xyz,0.12)*diffuse+vec3<f32>(0.35,0.27,0.19)*h8*h8;
    let context=1.0-0.72*smoothstep(1.7,5.0,v.uv.z/max(p.transition.w,0.001));
    return vec4<f32>(silk*context,1.0);
}
