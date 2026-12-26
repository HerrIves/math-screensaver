struct Params {
    scene: vec4<f32>,       // phase, viewport width, height, zoom
    camera: vec4<f32>,      // yaw, pitch, follow mode, projection
    focus: vec4<f32>,       // centered target, open flag
    tint: vec4<f32>,        // RGB, garland flag
    right: vec4<f32>,       // chase right, elapsed seconds
    vertical: vec4<f32>, // chase vertical xyz; w point effect (0 comet, 1 star)
    forward: vec4<f32>,
    eye: vec4<f32>, // xyz chase eye, w segment count
    head: vec4<f32>, // CPU path center, w dense arc sample count
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> curve: array<vec4<f32>>;
const HISTORY:f32=10080.0;

fn mod_positive(x:f32,y:f32)->f32{return x-floor(x/y)*y;}
fn ease(x:f32)->f32{return x*x*(2.0-x/8.0)/8.0;}
fn arc_at(j:i32)->vec3<f32>{
    let n=i32(p.head.w);
    var k=clamp(j,0,n);
    if p.focus.w<0.5{k=((j%n)+n)%n;}
    return curve[u32(k)].xyz;
}
fn base_point(q:f32)->vec3<f32>{
    let u=mod_positive(q,1440.0);
    var m=mod_positive(u,720.0);
    if p.focus.w>0.5 {
        m=min(u,1440.0-u);
        if m<8.0{m=ease(m);}else if m>712.0{m=720.0-ease(720.0-m);}
    }
    let sample=m*p.head.w/720.0;
    let i=min(i32(p.head.w)-1,i32(floor(sample)));
    let t=sample-f32(i);
    let a=arc_at(i-1);let b=arc_at(i);let c=arc_at(i+1);let d=arc_at(i+2);
    let v=(c-a)*0.5;let w=(d-b)*0.5;
    return b+t*(v+t*(3.0*(c-b)-2.0*v-w+t*(2.0*(b-c)+v+w)));
}
fn track(q:f32)->vec3<f32>{
    let t=q*3.14159265359/360.0;
    let a=t*1.41421356237/5.0;
    let b=t*1.73205080757/7.0;
    let r=1.0+0.065*cos(a);
    let v=base_point(q);
    return vec3<f32>(r*v.x+0.105*sin(b),r*v.y+0.105*cos(b),v.z+0.21*sin(a));
}
fn direction(v:vec3<f32>)->vec3<f32>{
    if p.camera.z>1.5 {
        return vec3<f32>(dot(v,p.right.xyz),dot(v,p.vertical.xyz),dot(v,p.forward.xyz));
    }
    let view=u32(p.camera.w);
    var point=v;
    if view==0u {point=vec3<f32>(v.x,-v.y,-v.z);}
    if view==2u {point=vec3<f32>(v.x,v.z,-v.y);}
    if view==3u {point=v.yzx;}
    let a=p.camera.x;let b=p.camera.y;
    let x=cos(a)*point.x+sin(a)*point.z;
    let z=-sin(a)*point.x+cos(a)*point.z;
    return vec3<f32>(x,cos(b)*point.y-sin(b)*z,sin(b)*point.y+cos(b)*z);
}
fn camera(v:vec3<f32>)->vec3<f32>{
    if p.camera.z>1.5{return direction(v-p.eye.xyz);}
    return direction(v-p.focus.xyz);
}
fn scale()->vec2<f32>{
    let span=min(p.scene.y,p.scene.z);
    return vec2<f32>(span/p.scene.y,span/p.scene.z)*p.scene.w/3.65;
}
fn pixel()->vec2<f32>{return vec2<f32>(2.0/p.scene.y,2.0/p.scene.z);}
fn clip(v:vec3<f32>,offset:vec2<f32>)->vec4<f32>{
    if p.camera.z>1.5{
        return vec4<f32>(v.xy*scale()+offset*v.z,v.z-0.15,v.z);
    }
    return vec4<f32>(v.xy*scale()+offset,clamp(0.5-v.z*0.06,0.001,0.999),1.0);
}
struct VertexOut {
    @builtin(position) pos:vec4<f32>,
    @location(0) uv:vec2<f32>,
    @location(1) freshness:f32,
    @location(2) depth:f32,
    @location(3) spot:f32,
    @location(4) @interpolate(flat) kind:u32,
    @location(5) radius:f32,
}
@vertex
fn vs(@builtin(vertex_index) i:u32)->VertexOut{
    let segments=u32(p.eye.w);
    let mesh=segments*6u;
    let edge=i%6u;
    let endpoint=select(0.0,1.0,edge==1u||edge==2u||edge==4u);
    let side=select(-1.0,1.0,edge==2u||edge==4u||edge==5u);
    var out:VertexOut;
    if i>=3u*mesh{
        let uv=vec2<f32>(endpoint*2.0-1.0,side);
        let spark=(i-3u*mesh)/6u;
        let head=camera(p.head.xyz);
        if spark == 0u {
            out.pos=clip(head,uv*19.0*pixel());
            out.uv=uv;out.freshness=1.0;out.depth=head.z;out.spot=p.scene.x;out.kind=3u;out.radius=0.0;
            return out;
        }
        // Six lightweight sprites anchored to recent samples of the same path.
        // Tight follow views shorten their trail to retain a compact effect.
        let age=f32(spark)/6.0;
        let delay=f32(spark)*3.1/sqrt(max(1.0,p.scene.w));
        let q=p.scene.x-delay;
        let v=camera(track(q));
        let past=camera(track(q-0.125));
        let next=camera(track(q+0.125));
        var t=(next-past).xy;
        if p.camera.z>1.5{
            t=next.xy/max(0.15,next.z)-past.xy/max(0.15,past.z);
        }
        let n=vec2<f32>(-t.y,t.x)/max(length(t),0.00001);
        let sideway=select(-1.0,1.0,spark%2u==0u);
        let scatter=n*sideway*(2.0+4.0*age)*pixel();
        let size=3.0-1.6*age;
        out.pos=clip(v,scatter+uv*size*pixel());
        out.uv=uv;out.freshness=1.0-age*0.85;out.depth=v.z;out.spot=q;out.kind=4u;out.radius=0.0;
        return out;
    }
    let kind=i/mesh;
    let seg=(i%mesh)/6u;
    let freshness=(f32(seg)+endpoint)/f32(segments);
    let q=p.scene.x-HISTORY*(1.0-freshness);
    let point=select(track(q),p.head.xyz,freshness>=1.0);
    let v=camera(point);
    let before=camera(track(q-0.125));
    let after=camera(track(q+0.125));
    var tangent=(after-before).xy;
    if p.camera.z>1.5 {
        tangent=after.xy/max(0.15,after.z)-before.xy/max(0.15,before.z);
    }
    let normal=vec2<f32>(-tangent.y,tangent.x)/max(length(tangent),0.00001);
    var width=12.0;
    if kind==1u{width=7.0;}
    if kind==2u{width=1.2;}
    width*=pow(clamp(freshness,0.0,1.0),1.5);
    let radius=width;
    // Keep at least a one-pixel footprint for subpixel core ribbons;
    // fragment coverage scales their energy instead of leaving dotted holes.
    if kind==2u{width+=0.7;}
    out.pos=clip(v,normal*side*width*pixel());
    out.uv=vec2<f32>(side,0.0);out.freshness=freshness;
    out.depth=direction(point).z;out.spot=q;out.kind=kind;out.radius=radius;
    return out;
}
fn lights(q:f32)->vec3<f32>{
    let u=mod_positive(q,1440.0);
    let along=select(mod_positive(u,720.0),min(u,1440.0-u),p.focus.w>0.5)/12.0;
    let i=mod_positive(floor(along),60.0);
    let d=fract(along)-0.5;
    let hue=fract(i*0.618+mod_positive(p.scene.x/36.0,20.0)/20.0);
    let k=vec3<f32>(hue*6.0)+vec3<f32>(0.0,4.0,2.0);
    let bulb=clamp(abs(k-floor(k/vec3<f32>(6.0))*vec3<f32>(6.0)-vec3<f32>(3.0))-vec3<f32>(1.0),vec3<f32>(0.0),vec3<f32>(1.0));
    let light=0.6+0.4*sin(mod_positive(p.scene.x/36.0,20.0)*1.570796327+i*2.4);
    return mix(vec3<f32>(0.03,0.42,0.12),bulb*light*2.4,exp(-d*d*26.0));
}
@fragment
fn fs(v:VertexOut)->@location(0) vec4<f32>{
    if v.kind==3u{
        let d=dot(v.uv,v.uv);
        let light=0.19*exp(-6.0*d)+0.78*exp(-75.0*d);
        let glow=p.tint.xyz*light+vec3<f32>(0.62)*exp(-160.0*d);
        if p.vertical.w>0.5 {
            // Fixed screen-aligned fine rays, no time modulation or rotation.
            let xy=abs(v.uv);
            let rays=exp(-xy.x*8.0-xy.y*170.0)+exp(-xy.y*8.0-xy.x*170.0);
            return vec4<f32>(glow+p.tint.xyz*rays*0.64,1.0);
        }
        return vec4<f32>(glow,1.0);
    }
    if v.kind==4u{
        if p.vertical.w>0.5{discard;}
        let d=dot(v.uv,v.uv);
        let ink=mix(p.tint.xyz,vec3<f32>(1.0),0.20);
        let light=exp(-d*6.0)*v.freshness*0.65;
        return vec4<f32>(ink*light,1.0);
    }
    let age=1.0-v.freshness;
    if age<0.0||age>=1.0{discard;}
    let fade=pow(v.freshness,1.5);
    let near_light=clamp(0.65+0.26*v.depth,0.14,1.1);
    let value=fade*near_light*(1.15+0.28*cos(age*264.0))+0.55*exp(-age*420.0);
    var strength=0.035*exp(-v.uv.x*v.uv.x*4.0);
    if v.kind==1u{strength=0.25*exp(-v.uv.x*v.uv.x*4.0);}
    if v.kind==2u{
        let r=max(v.radius,0.00001);
        let distance=v.uv.x*(r+0.7);
        let footprint=r+0.28;
        strength=1.7*exp(-distance*distance/(footprint*footprint)*2.7)*(r/footprint);
        if strength*value<0.002{discard;}
    }
    let ink=select(p.tint.xyz,lights(v.spot),p.tint.w>0.5);
    return vec4<f32>(ink*strength*value,1.0);
}
