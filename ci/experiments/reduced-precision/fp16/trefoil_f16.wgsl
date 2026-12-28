enable f16;
// Experiment only. Vertex stage, phase, history age, coordinates and derivatives
// are the unchanged f32 code; colour and glow in the fragment stage are f16.
struct Params {
    scene: vec4<f32>,       // phase, viewport width, height, zoom
    camera: vec4<f32>,      // yaw, pitch, follow mode, projection
    focus: vec4<f32>,       // centered target, open flag
    tint: vec4<f32>,        // RGB, garland flag
    right: vec4<f32>,       // chase right, elapsed seconds
    vertical: vec4<f32>, // chase vertical xyz; w point effect (0 comet, 1 Christmas Star, 2 ordinary Star)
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
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> curve: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> mini_blocks: array<i32>;
const HISTORY:f32=10080.0;

fn mod_positive(x:f32,y:f32)->f32{return x-floor(x/y)*y;}
const NEAR:f32=0.15;
const CLEAR_NEAR:f32=0.20;
const FADE_NEAR:f32=0.85;
fn history_span()->f32{return select(HISTORY,720.0,p.focus.w>1.5);}
fn step_size()->f32{return history_span()/p.eye.w;}
fn anchor_phase()->f32{return p.scene.x-p.forward.w;}
fn sample_value(index:i32)->vec4<f32>{
    let capacity=i32(p.eye.w)+1028;
    let raw=i32(p.head.w)+index;
    let slot=select(raw,raw-capacity,raw>=capacity);
    return curve[u32(select(slot,slot+capacity,slot<0))];
}
fn sample_at(index:i32)->vec3<f32>{return sample_value(index).xyz;}
fn unwrap_phase(stored:f32,expected:f32)->f32{return stored+round((expected-stored)/1440.0)*1440.0;}
fn direction(v:vec3<f32>)->vec3<f32>{
    if p.camera.z>1.5 {
        return vec3<f32>(dot(v,p.right.xyz),dot(v,p.vertical.xyz),dot(v,p.forward.xyz));
    }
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
    if p.camera.z>1.5{return direction(v-p.eye.xyz);}
    return direction(v-p.focus.xyz);
}
fn scale()->vec2<f32>{
    let span=min(p.scene.y,p.scene.z);
    return vec2<f32>(span/p.scene.y,span/p.scene.z)*p.scene.w/3.65;
}
fn pixel()->vec2<f32>{return vec2<f32>(2.0/p.scene.y,2.0/p.scene.z);}
// A single quad, optically sized in pixels rather than world units.
// Keep sparkle emissions independent from this stationary diffraction pattern.
const STAR_RADIUS:f32=88.0;
fn star_screen_scale()->f32{return clamp(min(p.scene.y,p.scene.z)/720.0,0.68,1.45);}
fn clip(v:vec3<f32>,offset:vec2<f32>)->vec4<f32>{
    if p.camera.z>1.5{
        return vec4<f32>(v.xy*scale()+offset*v.z,v.z-NEAR,v.z);
    }
    return vec4<f32>(v.xy*scale()+offset,clamp(0.5-v.z*0.06,0.001,0.999),1.0);
}
fn screen_delta(v:vec3<f32>,head:vec3<f32>)->vec2<f32>{
    if p.camera.z>1.5 {
        if v.z<CLEAR_NEAR || head.z<CLEAR_NEAR {return vec2<f32>(0.0);}
        return (v.xy/v.z-head.xy/head.z)*scale()/pixel();
    }
    return (v.xy-head.xy)*scale()/pixel();
}
struct VertexOut {
    @builtin(position) pos:vec4<f32>,
    @location(0) @interpolate(linear) uv:vec2<f32>,
    @location(1) freshness:f32,
    @location(2) depth:f32,
    @location(3) spot:f32,
    @location(4) @interpolate(flat) kind:u32,
    @location(5) @interpolate(linear) radius:f32,
    @location(6) camera_z:f32,
}
@vertex
fn vs(@builtin(vertex_index) i:u32)->VertexOut{
    return vertex(i);
}
@vertex
fn compact_vs(@builtin(vertex_index) i:u32)->VertexOut{
    // One alternate triangle-list pipeline, mode constant for the draw.
    // The ordinary direct path remains a separate unchanged entry.
    if p.geometry.y>0.5 {
        let slot=i/6u;
        let seg=mini_blocks[slot/32u]+i32(slot%32u);
        if seg<0 || seg>=i32(p.eye.w) {
            var out:VertexOut;
            out.pos=vec4<f32>(2.0,2.0,2.0,1.0);out.uv=vec2<f32>(0.0);out.freshness=-1.0;out.depth=0.0;out.spot=0.0;out.kind=0u;out.radius=0.0;out.camera_z=0.0;
            return out;
        }
        return vertex(u32(seg)*6u+i%6u);
    }
    // Same exact oriented triangle list and shared corner order.
    let corner=i%4u;
    let edge=select(corner,5u,corner==3u);
    return vertex((i/4u)*6u+edge);
}
fn vertex(i:u32)->VertexOut{
    let segments=u32(p.eye.w);
    let mesh=(segments+1u)*6u;
    let edge=i%6u;
    let endpoint=select(0.0,1.0,edge==1u||edge==2u||edge==4u);
    let side=select(-1.0,1.0,edge==2u||edge==4u||edge==5u);
    var out:VertexOut;
    if i>=3u*mesh{
        let uv=vec2<f32>(endpoint*2.0-1.0,side);
        let spark=(i-3u*mesh)/6u;
        // Ambient glints are a separate screen-space layer, never attached
        // to the curve or subjected to camera culling.
        if spark>=47u {
            let k=spark-47u;let star=p.ambient_field[k];
            out.pos=vec4<f32>(star.xy+uv*star.w*pixel(),0.5,1.0);
            if star.z<=0.0 {out.pos=vec4<f32>(2.0,2.0,2.0,1.0);}
            out.uv=uv;out.freshness=star.z;out.depth=f32(k%3u)/2.0;out.spot=0.0;out.kind=7u;out.radius=star.w;out.camera_z=1.0;return out;
        }
        let head=camera(p.head.xyz);
        if spark == 0u {
            let star=p.vertical.w>0.5;
            // Keep the seasonal diffraction pattern untouched. The ordinary
            // Star is an optical-size sparkler, close to the Comet's nucleus.
            let star_size=STAR_RADIUS*star_screen_scale()*select(1.0,0.42,p.vertical.w>1.5);
            out.pos=clip(head,uv*select(22.0*p.appearance.x,star_size,star)*pixel());
            out.uv=uv;out.freshness=0.0;out.depth=0.0;out.spot=0.0;out.kind=3u;out.radius=0.0;out.camera_z=head.z;
            return out;
        }
        if p.vertical.w>0.5 {
            let k=spark-1u;let parcel=p.star_positions[k];let birth=p.star_origins[k];
            let v=camera(parcel.xyz);let origin=camera(birth.xyz);
            let radial=screen_delta(v,origin);let translation=screen_delta(origin,head);
            let a=birth.w;let screen_scale=clamp(min(p.scene.y,p.scene.z)/720.0,0.65,1.4);
            // Radial motion retains its own world direction. Compress only
            // diffraction extent and birth-to-current approach so the visual
            // reads as a sparkler, not a directional comet wake.
            let compact_scale=select(1.0,0.65,p.vertical.w>1.5);
            let extent=max(0.1,(22.0+48.0*a)*screen_scale*compact_scale);
            let drift=radial*inverseSqrt(1.0+dot(radial,radial)/(extent*extent));
            let carry_extent=max(0.1,10.0*screen_scale*compact_scale);
            let carry=translation*inverseSqrt(1.0+dot(translation,translation)/(carry_extent*carry_extent));
            let axis=select(vec2<f32>(1.0,0.0),radial/max(length(radial),0.0001),length(radial)>0.0001);
            let normal=vec2<f32>(-axis.y,axis.x);
            let width=(1.6+1.65*sqrt(parcel.w))*screen_scale*select(1.0,0.84,p.vertical.w>1.5);
            let stretch=1.8+1.1*sqrt(parcel.w);
            out.pos=clip(head,(carry+drift+axis*uv.x*width*stretch+normal*uv.y*width)*pixel());
            if parcel.w<=0.0 || (p.camera.z>1.5 && (v.z<CLEAR_NEAR || origin.z<CLEAR_NEAR)){out.pos=vec4<f32>(2.0,2.0,2.0,1.0);}
            out.uv=uv;out.freshness=parcel.w*select(1.0,0.55,p.vertical.w>1.5);out.depth=a;out.spot=f32(k%3u)/2.0;out.kind=6u;out.radius=width;out.camera_z=v.z;return out;
        }
        if spark>16u {
            let k=spark-17u;
            let parcel=p.dust_positions[k];
            let emission=p.dust_vectors[k];
            let v=camera(parcel.xyz);
            let behind=p.camera.z>1.5 && v.z<CLEAR_NEAR;
            let age=parcel.w;
            let screen_scale=clamp(min(p.scene.y,p.scene.z)/720.0,0.6,1.4);
            // Keep the emitted 3-D wake and its curvature, but use a smooth
            // optical compression of projected distance to avoid losing the
            // dusty near-field at extreme magnification. This is not a
            // fixed-length straight tail or reorientation to today's tangent.
            let delta=screen_delta(v,head);
            let trail=p.geometry.w==8.0;
            let max_extent=mix(65.0,98.0,smoothstep(1.0,8.0,p.scene.w))*screen_scale*p.appearance.w*select(1.0,1.42,trail);
            let age_extent=max(0.1,max_extent*age*(1.35-0.35*age));
            let compact=delta*inverseSqrt(1.0+dot(delta,delta)/(age_extent*age_extent));
            let projected=screen_delta(camera(parcel.xyz+emission.xyz*0.05),v);
            let direction=select(vec2<f32>(1.0,0.0),projected/max(length(projected),0.0001),length(projected)>0.0001);
            let normal=vec2<f32>(-direction.y,direction.x);
            let nominal_width=mix(6.5,20.0,age)*screen_scale;
            let width=nominal_width*p.appearance.y*select(1.0,0.82,trail);
            let stretch=mix(1.0,1.8,smoothstep(0.0,4.0,length(projected)));
            let offset=direction*uv.x*width*stretch+normal*uv.y*width;
            // Each parcel stays broad and diffuse, and snowballing overlap
            // during a turn is bounded by the local density of old particles.
            let neighbor_k=select(k+1u,k-1u,k==29u);
            let neighbor=p.dust_positions[neighbor_k];
            let neighbor_v=camera(neighbor.xyz);
            let nd=screen_delta(neighbor_v,head);
            let neighbor_extent=max(0.1,max_extent*neighbor.w*(1.35-0.35*neighbor.w));
            let nc=nd*inverseSqrt(1.0+dot(nd,nd)/(neighbor_extent*neighbor_extent));
            let spacing=select(width*0.55,length(nc-compact),p.dust_vectors[neighbor_k].w>0.0);
            let density=clamp(spacing/(nominal_width*stretch*0.40),0.12,1.0);
            out.pos=clip(head,(compact+offset)*pixel());
            if emission.w<=0.0 || p.vertical.w>0.5 || behind {
                out.pos=vec4<f32>(2.0,2.0,2.0,1.0);
            }
            out.uv=uv;out.freshness=emission.w*density*p.appearance.z;out.depth=age;out.spot=0.0;out.kind=5u;out.radius=width;out.camera_z=v.z;
            return out;
        }
        let index=spark-1u;
        let particle=p.sparks[index];
        let age=p.spark_ages[index/4u][index%4u];
        let v=camera(particle.xyz); 
        let trail=p.geometry.w==8.0;
        let size=(1.8+2.3*sqrt(particle.w))*p.appearance.x*select(1.0,1.08,trail);
        if particle.w<=0.0 || p.vertical.w>0.5 || (p.camera.z>1.5 && v.z<CLEAR_NEAR) {
            out.pos=vec4<f32>(2.0,2.0,2.0,1.0);
        } else {
            let delta=screen_delta(v,head);
            let screen_scale=clamp(min(p.scene.y,p.scene.z)/720.0,0.6,1.4);
            let extent=max(0.1,mix(65.0,98.0,smoothstep(1.0,8.0,p.scene.w))*screen_scale*p.appearance.w*age*(1.4-0.30*age)*select(1.0,1.68,trail));
            let compact=delta*inverseSqrt(1.0+dot(delta,delta)/(extent*extent));
            out.pos=clip(head,(compact+uv*size)*pixel());
        }
        var spark_tint=0.0;
        if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
            // Recover each parcel's immutable emission energy from its light
            // and age after the smooth rise. Unlike a sliding array index,
            // this preserves hue when older particles leave the bounded list.
            let energy=particle.w/max(0.001,pow(1.0-age,1.4));
            spark_tint=smoothstep(0.56,1.0,energy);
        }
        out.uv=uv;out.freshness=particle.w*p.appearance.z;out.depth=v.z;out.spot=spark_tint;out.kind=4u;out.radius=0.0;out.camera_z=v.z;
        return out;
    }
    let kind=i/mesh;
    let seg=(i%mesh)/6u;
    let step=step_size();
    let anchor=anchor_phase();
    var q0=anchor-history_span()+f32(seg)*step;
    var q1=q0+step;
    let a_sample=sample_value(i32(seg));
    let b_sample=sample_value(i32(seg)+1);
    var a=a_sample.xyz;var b=b_sample.xyz;
    if p.geometry.x>0.5 {
        q0=unwrap_phase(a_sample.w,q0);q1=unwrap_phase(b_sample.w,q1);
    }
    // Exact tail and head cut only the first/last segment; all other
    // positions remain identical from frame to frame.
    if seg==0u {
        a=mix(a,b,clamp((p.scene.x-history_span()-q0)/max(q1-q0,0.000001),0.0,1.0));
        q0=p.scene.x-history_span();
    }
    if seg==segments {
        q0=anchor;q1=p.scene.x;b=p.head.xyz;
    }
    var va=camera(a);var vb=camera(b);
    var clipped=false;
    if p.camera.z>1.5 {
        // Clip the world-space line before any division or ribbon expansion.
        // A behind-eye point must not generate a huge projected tangent.
        if va.z<=CLEAR_NEAR && vb.z<=CLEAR_NEAR {
            out.pos=vec4<f32>(2.0,2.0,2.0,1.0);
            out.uv=vec2<f32>(0.0);out.freshness=-1.0;out.depth=0.0;out.spot=0.0;out.kind=kind;out.radius=0.0;out.camera_z=0.0;
            return out;
        }
        if va.z<CLEAR_NEAR {
            let t=clamp((CLEAR_NEAR-va.z)/(vb.z-va.z),0.0,1.0);
            a=mix(a,b,t);va=mix(va,vb,t);q0=mix(q0,q1,t);clipped=true;
        }
        if vb.z<CLEAR_NEAR {
            let t=clamp((CLEAR_NEAR-va.z)/(vb.z-va.z),0.0,1.0);
            b=mix(a,b,t);vb=mix(va,vb,t);q1=mix(q0,q1,t);clipped=true;
        }
    }
    let q=mix(q0,q1,endpoint);
    let point=mix(a,b,endpoint);
    let v=mix(va,vb,endpoint);
    let freshness=clamp(1.0-(p.scene.x-q)/history_span(),0.0,1.0);
    // Exact cache indices make adjacent endpoints share a deterministic
    // normal. A bounded bevel at a genuine projected reversal reduces the
    // ribbon footprint rather than flipping one adjacent triangle.
    let knots=i32(seg)+i32(endpoint);
    let before=camera(sample_at(knots-1));
    let after=camera(sample_at(knots+1));
    var chord=(vb-va).xy;
    if p.camera.z>1.5 {chord=vb.xy/vb.z-va.xy/va.z;}
    var t=chord;
    var bevel=1.0;
    let shared_endpoint=!(seg==0u && endpoint==0.0) && !(seg==segments && endpoint==1.0) && !clipped;
    if shared_endpoint && (p.camera.z<1.5 || (before.z>=CLEAR_NEAR && after.z>=CLEAR_NEAR)) {
        var incoming=v.xy-before.xy;
        var outgoing=after.xy-v.xy;
        if p.camera.z>1.5 {
            incoming=v.xy/v.z-before.xy/before.z;
            outgoing=after.xy/after.z-v.xy/v.z;
        }
        let il=length(incoming);
        let ol=length(outgoing);
        if il>0.000001 && ol>0.000001 {
            let a_dir=incoming/il;
            let b_dir=outgoing/ol;
            t=a_dir+b_dir;
            let alignment=clamp(dot(a_dir,b_dir),-1.0,1.0);
            bevel=max(0.14,sqrt((1.0+alignment)*0.5));
            if length(t)<0.00001 {t=a_dir;}
        } else if il>0.000001 {
            t=incoming;
        } else if ol>0.000001 {
            t=outgoing;
        }
    }
    let normal=vec2<f32>(-t.y,t.x)/max(length(t),0.00001);
    let f=pow(clamp(freshness,0.0,1.0),1.5);
    let width=max(12.0*f,1.2*f+2.4)*bevel;
    let radius=width;
    out.pos=clip(v,normal*side*width*pixel());
    // Existing ribbon uv.y is otherwise unused. A signed screen-normal
    // projection approximates a distant studio key reflected by the tube;
    // as the camera turns, the highlight follows the projected orientation.
    var reflected_key=0.0;
    if p.geometry.w==3.0 || p.geometry.w==4.0 {
        reflected_key=dot(normal,vec2<f32>(0.66,-0.75));
    }
    out.uv=vec2<f32>(side,reflected_key);out.freshness=freshness;
    out.depth=direction(point).z;out.spot=q;out.kind=kind;out.radius=radius;out.camera_z=v.z;
    return out;
}
fn lights(q:f32)->vec3<f16>{
    // Phase stays f32; only the resulting colour is f16.
    let u=mod_positive(q,1440.0);
    let along=select(mod_positive(u,720.0),min(u,1440.0-u),p.focus.w>0.5)/12.0;
    let i=mod_positive(floor(along),60.0);
    let d=f16(fract(along)-0.5);
    let hue=f16(fract(i*0.618+mod_positive(p.scene.x/36.0,20.0)/20.0));
    let k=vec3<f16>(hue*6.0h)+vec3<f16>(0.0h,4.0h,2.0h);
    let bulb=clamp(abs(k-floor(k/vec3<f16>(6.0h))*vec3<f16>(6.0h)-vec3<f16>(3.0h))-vec3<f16>(1.0h),vec3<f16>(0.0h),vec3<f16>(1.0h));
    let light=f16(0.6+0.4*sin(mod_positive(p.scene.x/36.0,20.0)*1.570796327+i*2.4));
    return mix(vec3<f16>(0.03h,0.42h,0.12h),bulb*light*2.4h,exp(-d*d*26.0h));
}
fn shade_neon_material(id:f32, outer:f16, middle:f16, core:f16, q:f32, value:f16)->vec3<f16>{
    if id<1.5 {
        let sheath=vec3<f16>(1.0h,0.045h,0.006h)*outer*5.2h;
        let discharge=vec3<f16>(1.0h,0.18h,0.028h)*middle*3.2h;
        let hot=vec3<f16>(1.0h,0.82h,0.54h)*core*2.15h;
        return (sheath+discharge+hot)*value;
    }
    let wave=f16(0.5+0.5*cos(q*0.05235988-p.right.w*0.65));
    let sheath=vec3<f16>(0.50h,0.025h,1.0h)*outer*(4.4h+1.6h*wave);
    let plasma=mix(vec3<f16>(0.6h,0.08h,1.0h),vec3<f16>(0.10h,0.55h,1.0h),wave)*middle*(2.3h+1.1h*wave);
    let filament=mix(vec3<f16>(0.79h,0.83h,1.0h),vec3<f16>(0.61h,1.0h,1.0h),wave)*core*1.95h;
    return (sheath+plasma+filament)*value;
}
fn shade_gold_material(v:VertexOut,distance:f16,footprint:f16,outer:f16,middle:f16,core:f16,value:f16)->vec3<f16>{
    let across=f16(v.uv.y);
    let alignment=abs(across);
    let transverse=clamp(distance/footprint,-1.0h,1.0h);
    let bevel=1.0h+0.17h*transverse*across;
    if p.geometry.w==3.0 {
        let broad=smoothstep(0.10h,0.88h,alignment);
        let body=mix(vec3<f16>(0.44h,0.205h,0.048h),vec3<f16>(0.99h,0.66h,0.28h),broad);
        let satin_reflection=vec3<f16>(1.0h,0.85h,0.58h)*(0.39h*broad*bevel);
        let bronze_halo=mix(vec3<f16>(0.36h,0.16h,0.032h),vec3<f16>(0.98h,0.56h,0.14h),broad);
        return value*(core*(body+satin_reflection)+(0.48h*outer+0.72h*middle)*bronze_halo);
    }
    let broad=smoothstep(0.12h,0.82h,alignment);
    let narrow=smoothstep(0.86h,0.993h,alignment);
    let body=mix(vec3<f16>(0.26h,0.105h,0.023h),vec3<f16>(0.66h,0.35h,0.080h),broad);
    let champagne=vec3<f16>(1.0h,0.96h,0.85h)*(1.72h*bevel);
    let polished=mix(body,champagne,narrow);
    let rim=mix(vec3<f16>(0.32h,0.12h,0.025h),vec3<f16>(0.82h,0.44h,0.11h),broad);
    return value*(core*polished+(0.27h*outer+0.54h*middle)*rim);
}
fn silver_lobe(distance:f16, center:f16, width:f16, aa:f16)->f16 {
    let variance=width*width+aa*aa;
    let d=distance-center;
    return exp(-d*d/variance*1.6h)*width*inverseSqrt(variance);
}
fn shade_silver_material(v:VertexOut, fade:f16, near_visibility:f16)->vec3<f16> {
    let chrome=p.geometry.w==6.0;
    let distance=f16(v.uv.x*v.radius);
    let cross=max(fade,0.00001h);
    let q=mod_positive(v.spot,1440.0);
    let along=select(mod_positive(q,720.0),min(q,1440.0-q),p.focus.w>0.5);
    let studio=f16(0.5+0.5*cos(along*0.026179939+v.depth*0.72));
    let key=select(smoothstep(0.07h,0.87h,studio),smoothstep(0.58h,0.91h,studio),chrome);
    let shift=f16(clamp(v.depth*0.14,-0.34,0.34));
    let aa=mix(0.90h,0.54h,fade);
    let body=silver_lobe(distance,0.0h,select(2.0h,1.9h,chrome)*cross,aa);
    let bright=silver_lobe(distance,(select(0.66h,0.95h,chrome)+shift)*cross,select(1.20h,0.48h,chrome)*cross,aa);
    let rim=silver_lobe(distance,(-1.05h+shift)*cross,select(0.65h,0.52h,chrome)*cross,aa);
    let dark=body*select(0.18h,0.13h,chrome);
    let reflected=bright*(select(0.38h,0.32h,chrome)+key*select(0.94h,1.65h,chrome));
    let edge=rim*(select(0.34h,0.68h,chrome)+key*select(0.18h,0.19h,chrome));
    let close=select(0.0h,f16(smoothstep(1.0,12.0,p.scene.w)),p.camera.z>0.5);
    let lift=1.0h+close*smoothstep(0.10h,0.65h,fade)*(1.0h-0.44h*key)*select(0.90h,1.28h,chrome);
    let gain=fade*near_visibility*f16(clamp(0.90+0.10*v.depth,0.65,1.05))*lift;
    let rgb=vec3<f16>(0.53h,0.59h,0.66h)*dark
        + vec3<f16>(0.96h,0.98h,1.0h)*reflected
        + vec3<f16>(0.70h,0.80h,0.91h)*edge;
    return rgb*gain;
}
// Only the two Stardust materials enter this optical profile. The same
// anti-aliased ribbon footprint transports a faint nebular filament or a
// sparse stream of drifting pearl highlights. Cell boundaries are smoothly
// extinguished and the 1440-phase wrap is periodic, including reverse curves.
fn shade_stardust_material(v:VertexOut, q_pixel:f32, fade:f32, value:f32,
                           distance:f32, outer:f32, middle:f32, core:f32)->vec3<f32>{
    let nebula=p.geometry.w<7.5;
    let phase=mod_positive(v.spot,1440.0);
    let u=phase*0.00436332313;
    let time=p.right.w*0.27;
    let cloud=0.5+0.5*sin(u*3.0+time*0.72+0.65*sin(u*7.0-time*0.31));
    let violet=vec3<f32>(0.53,0.40,0.95);
    let blue=vec3<f32>(0.23,0.57,1.0);
    let rose=vec3<f32>(1.0,0.54,0.77);
    let silver=vec3<f32>(0.85,0.87,1.0);
    let gold=vec3<f32>(1.0,0.72,0.43);
    let ink=mix(blue,mix(violet,rose,cloud*0.75),cloud);
    // Fine, gently jittered pearl cells per period; spot longitudinal and
    // transverse movement are independent. Screen derivative caps the
    // perceptual size; a compact support fades before each cell boundary.
    let period=select(3.0,2.5,nebula);
    let seeded=phase/period;
    let cell=floor(seeded);
    let seed=fract((cell+1.0)*0.61803398875);
    let seed2=fract((cell+13.0)*0.41421356237);
    let pulse=0.69+0.31*sin(time*1.9+seed*6.2831853+cell*0.63);
    let along=fract(seeded)-0.5-(seed-0.5)*0.47-0.085*sin(time+cell*1.7);
    let side=(seed2-0.5)*2.0;
    let drift=sin(time*1.37+cell*2.39);
    let center=(side*6.4+drift*1.7)*fade;
    let pxwidth=clamp(q_pixel/period*1.55,0.0005,0.24);
    let transverse=max(0.83,1.35*fade);
    let d=distance-center;
    let pearl=exp(-2.2*(along*along/(pxwidth*pxwidth)+d*d/(transverse*transverse)))
        *(1.0-smoothstep(0.33,0.50,abs(fract(seeded)-0.5)))
        *smoothstep(0.09,0.72,fade)*pulse
        *mix(0.38+0.62*smoothstep(0.35,0.72,seed),1.0,smoothstep(2.0,10.0,p.scene.w));
    let glint=mix(silver,mix(blue,gold,smoothstep(0.35,0.65,seed2)),0.72);
    if nebula {
        // A single asymmetric Gaussian wisp breathes along the line,
        // with no texture, extra geometry, particle allocation or pass.
        let warp=sin(u*5.0+time*0.61+cloud*1.4);
        let offset=distance-(5.7*warp*fade);
        let width=max(1.1,6.6*fade);
        // Taper inside the original visibility mask: a diffuse cloud
        // must never expose a hard ribbon edge at high magnification.
        let coverage=(1.0-smoothstep(0.54,0.96,abs(v.uv.x)))
            *smoothstep(0.002,0.016,(outer+middle+core)*value);
        let wisp=exp(-offset*offset/(width*width)*2.1)*coverage;
        let mist=ink*(outer*2.15+middle*0.69+wisp*0.43*fade*(0.24+cloud*0.76));
        let thread=mix(ink,silver,0.49)*core*(0.76+cloud*0.18);
        return (mist+thread+glint*pearl*1.52)*value;
    }
    let streak=mix(mix(blue,violet,cloud),silver,0.58)*(core*0.84+middle*0.41);
    let sparks=glint*pearl*(1.38+0.90*seed);
    return (streak+ink*outer*0.90+sparks)*value;
}
fn opaque(c:vec3<f16>)->vec4<f32>{return vec4<f32>(vec3<f32>(c),1.0);}
@fragment
fn fs(v:VertexOut)->@location(0) vec4<f32>{
    var stardust_footprint=0.0;
    if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
        stardust_footprint=fwidth(v.spot);
    }
    let tint_colour=vec3<f16>(p.tint.xyz);
    if v.kind==3u{
        let warm=vec3<f16>(1.0h,0.97h,0.90h);
        if p.vertical.w>0.5 {
            let px=vec2<f16>(v.uv*STAR_RADIUS);
            let r2=dot(px,px);
            let xy=abs(px);
            let diag=abs(vec2<f16>(px.x+px.y,px.x-px.y)*0.70710678h);
            let white=vec3<f16>(0.95h,0.98h,1.0h);
            let blue=mix(vec3<f16>(0.10h,0.30h,1.0h),tint_colour,0.14h);
            let inner_color=mix(vec3<f16>(0.45h,0.67h,1.0h),tint_colour,0.16h);
            let rays_scale=vec4<f16>(p.appearance);
            let outer=blue*(0.23h*exp(-r2/320.0h)+0.12h*exp(-r2/1280.0h)+0.035h*exp(-r2/3000.0h));
            let inner=inner_color*(0.60h*exp(-r2/77.0h)+0.36h*exp(-r2/215.0h));
            let core=white*(1.9h*exp(-r2/14.0h)+0.64h*exp(-r2/42.0h));
            let rayx=exp(-xy.x/(29.0h*rays_scale.x)-xy.y*xy.y/1.26h);
            let rayy=exp(-xy.y/(36.0h*rays_scale.y)-xy.x*xy.x/1.26h);
            let raysoft=exp(-xy.x/(26.0h*rays_scale.x)-xy.y*xy.y/5.6h)+exp(-xy.y/(32.0h*rays_scale.y)-xy.x*xy.x/5.6h);
            let raydiag=exp(-diag.x/(22.0h*rays_scale.z)-diag.y*diag.y/1.15h)+exp(-diag.y/(22.0h*rays_scale.w)-diag.x*diag.x/1.15h);
            let rays=white*(rayx*0.49h+rayy*0.56h+raydiag*0.26h)+inner_color*raysoft*0.14h;
            let edge=(1.0h-smoothstep(70.0h,88.0h,sqrt(r2)))*f16(p.geometry.z);
            return opaque((outer+inner+core+rays)*edge);
        }
        let px=vec2<f16>(v.uv*22.0);
        let r2=dot(px,px);
        let ink=mix(tint_colour,warm,0.18h);
        let halo=ink*(0.19h*exp(-r2/105.0h)+0.60h*exp(-r2/23.0h));
        let core=warm*1.35h*exp(-r2/8.2h);
        return opaque(halo+core);
    }
    if v.kind>=4u {
        let uv=vec2<f16>(v.uv);
        let d=dot(uv,uv);
        let freshness=f16(v.freshness);
        if v.kind==7u {
            let color=mix(vec3<f16>(0.66h,0.80h,1.0h),vec3<f16>(1.0h,0.87h,0.64h),f16(v.depth));
            return opaque(color*((0.18h*exp(-d*2.8h)+0.82h*exp(-d*7.0h))*freshness));
        }
        if v.kind==6u {
            let warm=mix(vec3<f16>(1.0h,0.90h,0.70h),vec3<f16>(0.70h,0.87h,1.0h),f16(v.spot)*0.65h);
            let ink=mix(tint_colour,warm,0.70h);
            return opaque(ink*((0.33h*exp(-d*2.8h)+1.08h*exp(-d*6.0h))*freshness));
        }
        let near_visibility=f16(select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),p.camera.z>1.5));
        if v.kind==5u{
            let young=1.0h-f16(v.depth);
            let ink=mix(tint_colour,vec3<f16>(1.0h,0.96h,0.88h),0.48h*young);
            let light=(0.32h*young*exp(-d*4.5h)+0.32h*exp(-d*2.0h))*freshness*near_visibility;
            if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
                let dust=mix(vec3<f16>(0.34h,0.46h,0.98h),vec3<f16>(0.98h,0.50h,0.72h),young);
                return opaque(dust*light*select(0.56h,0.87h,p.geometry.w<7.5));
            }
            return opaque(ink*light);
        }
        if p.vertical.w>0.5{discard;}
        let ink=mix(tint_colour,vec3<f16>(1.0h,0.96h,0.85h),0.46h);
        let glow=0.62h*exp(-d*5.2h)+0.15h*exp(-d*2.7h);
        let light=glow*freshness*near_visibility;
        if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
            let pearl=mix(vec3<f16>(0.68h,0.79h,1.0h),vec3<f16>(1.0h,0.74h,0.46h),f16(v.spot));
            if p.geometry.w==8.0 {
                return opaque(pearl*(glow*mix(freshness,sqrt(max(0.0h,freshness)),0.50h)*near_visibility)*1.10h);
            }
            return opaque(pearl*light*0.68h);
        }
        return opaque(ink*light);
    }
    let age=1.0-v.freshness;
    if age<0.0||age>=1.0{discard;}
    let fade=f16(pow(v.freshness,1.5));
    let near_light=f16(clamp(0.65+0.26*v.depth,0.14,1.1));
    let near_visibility=f16(select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),p.camera.z>1.5));
    if near_visibility<0.002h{discard;}
    if p.geometry.w==5.0 || p.geometry.w==6.0 {
        let material=shade_silver_material(v,fade,near_visibility);
        if material.z<0.002h {discard;}
        return opaque(material);
    }
    let newest_boost=select(0.32h,0.55h,p.vertical.w>0.5);
    // Both functions of history age need its f32 resolution before narrowing.
    let ripple=f16(cos(age*264.0));
    let newest=f16(exp(-age*420.0));
    let value=(fade*near_light*(1.15h+0.28h*ripple)+newest_boost*newest)*near_visibility;
    let distance=f16(v.uv.x*v.radius);
    let d2=distance*distance;
    let glow0=max(12.0h*fade,0.00001h);
    let mid0=max(7.0h*fade,0.00001h);
    let r=max(1.2h*fade,0.00001h);
    let glow_width=sqrt(glow0*glow0+1.44h);
    let mid_width=sqrt(mid0*mid0+1.44h);
    let aa=mix(1.2h,0.52h,smoothstep(0.35h,0.8h,fade));
    let footprint=sqrt(r*r+aa*aa);
    let outer=0.035h*exp(-d2/(glow_width*glow_width)*4.0h)*(glow0/glow_width);
    let middle=0.18h*exp(-d2/(mid_width*mid_width)*4.0h)*(mid0/mid_width);
    let core=1.15h*exp(-d2/(footprint*footprint)*2.7h)*(r/footprint);
    let strength=outer+middle+core;
    if strength*value<0.002h{discard;}
    if p.geometry.w>0.5 && p.geometry.w<2.5 {
        let edge=smoothstep(0.002h,0.012h,strength*value);
        return opaque(shade_neon_material(p.geometry.w,outer,middle,core,v.spot,value)*edge);
    }
    if p.geometry.w==3.0 || p.geometry.w==4.0 {
        return opaque(shade_gold_material(v,distance,footprint,outer,middle,core,value));
    }
    if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
        // Not converted: its phase cells and derivative need f32 throughout.
        let material=shade_stardust_material(v,stardust_footprint,f32(fade),f32(value),f32(distance),f32(outer),f32(middle),f32(core));
        if max(max(material.r,material.g),material.b)<0.002{discard;}
        return vec4<f32>(material,1.0);
    }
    let ink=select(tint_colour,lights(v.spot),p.tint.w>0.5);
    return opaque(ink*(strength*value));
}
