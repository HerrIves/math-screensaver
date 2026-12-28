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
        if p.vertical.w>1.5 {
            // Actual emission-time world-space trail endpoints. Both points
            // keep their own trajectory during turns. Optical compression
            // bounds total screen footprint, without rotating to today's tangent.
            let k=spark-1u;let parcel=p.star_positions[k];let birth=p.star_origins[k];
            let v=camera(parcel.xyz);let tail_view=camera(birth.xyz);
            let flint=p.vertical.w>2.5;
            let tip=flint && birth.w>=2.0;
            let age=birth.w-select(0.0,2.0,tip);
            let screen_scale=clamp(min(p.scene.y,p.scene.z)/720.0,0.65,1.4);
            let extent=select(126.0,92.0,flint)*screen_scale;
            let tail_delta=screen_delta(tail_view,head);
            let tip_delta=screen_delta(v,head);
            let tail=tail_delta*inverseSqrt(1.0+dot(tail_delta,tail_delta)/(extent*extent));
            let tip_screen=tip_delta*inverseSqrt(1.0+dot(tip_delta,tip_delta)/(extent*extent));
            let projected=tip_screen-tail;
            let len=length(projected);
            let axis=select(vec2<f32>(1.0,0.0),projected/max(len,0.0001),len>0.0001);
            let normal=vec2<f32>(-axis.y,axis.x);
            let width=select(1.45,1.85,flint)*screen_scale;
            // Small cap extension makes the hot Flint endpoint round, not a
            // square. Its two segments form one short curved flight ribbon.
            let pad=select(0.7,2.0,tip)*screen_scale;
            let half_len=0.5*len+pad;
            let center=0.5*(tail+tip_screen);
            out.pos=clip(head,(center+axis*uv.x*half_len+normal*uv.y*width)*pixel());
            if parcel.w<=0.0 || (p.camera.z>1.5 && (v.z<CLEAR_NEAR || tail_view.z<CLEAR_NEAR)){out.pos=vec4<f32>(2.0,2.0,2.0,1.0);}
            out.uv=uv;out.freshness=parcel.w;out.depth=age;out.spot=width;out.kind=select(8u,select(9u,10u,tip),flint);out.radius=half_len;out.camera_z=v.z;return out;
        }
        if p.vertical.w>0.5 {
            let k=spark-1u;let parcel=p.star_positions[k];let birth=p.star_origins[k];
            let v=camera(parcel.xyz);let origin=camera(birth.xyz);
            let radial=screen_delta(v,origin);let translation=screen_delta(origin,head);
            let a=birth.w;let screen_scale=clamp(min(p.scene.y,p.scene.z)/720.0,0.65,1.4);
            // Radial motion retains its own world direction. Compress only
            // diffraction extent and birth-to-current approach so the visual
            // reads as a sparkler, not a directional comet wake.
            let compact_scale=select(1.0,0.88,p.vertical.w>1.5);
            let extent=max(0.1,(22.0+48.0*a)*screen_scale*compact_scale);
            let drift=radial*inverseSqrt(1.0+dot(radial,radial)/(extent*extent));
            let carry_extent=max(0.1,10.0*screen_scale*compact_scale);
            let carry=translation*inverseSqrt(1.0+dot(translation,translation)/(carry_extent*carry_extent));
            let axis=select(vec2<f32>(1.0,0.0),radial/max(length(radial),0.0001),length(radial)>0.0001);
            let normal=vec2<f32>(-axis.y,axis.x);
            let width=(1.6+1.65*sqrt(parcel.w))*screen_scale*select(1.0,0.52,p.vertical.w>1.5);
            let stretch=select(1.8+1.1*sqrt(parcel.w),4.7+3.0*sqrt(parcel.w),p.vertical.w>1.5);
            out.pos=clip(head,(carry+drift+axis*uv.x*width*stretch+normal*uv.y*width)*pixel());
            if parcel.w<=0.0 || (p.camera.z>1.5 && (v.z<CLEAR_NEAR || origin.z<CLEAR_NEAR)){out.pos=vec4<f32>(2.0,2.0,2.0,1.0);}
            out.uv=uv;out.freshness=parcel.w*select(1.0,0.95,p.vertical.w>1.5);out.depth=a;out.spot=f32(k%3u)/2.0;out.kind=6u;out.radius=width;out.camera_z=v.z;return out;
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
// Emissive cross sections reuse the same energy-preserving profiles. The
// tube reads as orange-red discharge around an overexposed warm core, and
// the arc has a cool filament with a broad violet sheath that flows slowly
// along the path. The historical visibility envelope is applied first.
fn shade_neon_material(id:f32, outer:f32, middle:f32, core:f32, q:f32, value:f32)->vec3<f32>{
    if id<1.5 {
        let sheath=vec3<f32>(1.0,0.045,0.006)*outer*5.2;
        let discharge=vec3<f32>(1.0,0.18,0.028)*middle*3.2;
        let hot=vec3<f32>(1.0,0.82,0.54)*core*2.15;
        return (sheath+discharge+hot)*value;
    }
    let wave=0.5+0.5*cos(q*0.05235988-p.right.w*0.65);
    let sheath=vec3<f32>(0.50,0.025,1.0)*outer*(4.4+1.6*wave);
    let plasma=mix(vec3<f32>(0.6,0.08,1.0),vec3<f32>(0.10,0.55,1.0),wave)*middle*(2.3+1.1*wave);
    let filament=mix(vec3<f32>(0.79,0.83,1.0),vec3<f32>(0.61,1.0,1.0),wave)*core*1.95;
    return (sheath+plasma+filament)*value;
}
// Optical conductor study, not a full PBR BRDF. Retain the existing
// energy-preserving ribbon footprint; broad satin and concentrated polished
// reflection lobes change intrinsic metal light, not geometry or texture.
fn shade_gold_material(v:VertexOut,distance:f32,footprint:f32,outer:f32,middle:f32,core:f32,value:f32)->vec3<f32>{
    let alignment=abs(v.uv.y);
    let transverse=clamp(distance/footprint,-1.0,1.0);
    // Smooth, bounded cross-section lighting rather than a new subpixel line.
    // Reversing the ribbon's normal and side together preserves this term.
    let bevel=1.0+0.17*transverse*v.uv.y;
    if p.geometry.w==3.0 {
        let broad=smoothstep(0.10,0.88,alignment);
        let body=mix(vec3<f32>(0.44,0.205,0.048),vec3<f32>(0.99,0.66,0.28),broad);
        let satin_reflection=vec3<f32>(1.0,0.85,0.58)*(0.39*broad*bevel);
        let bronze_halo=mix(vec3<f32>(0.36,0.16,0.032),vec3<f32>(0.98,0.56,0.14),broad);
        return value*(core*(body+satin_reflection)+(0.48*outer+0.72*middle)*bronze_halo);
    }
    let broad=smoothstep(0.12,0.82,alignment);
    let narrow=smoothstep(0.86,0.993,alignment);
    let body=mix(vec3<f32>(0.26,0.105,0.023),vec3<f32>(0.66,0.35,0.080),broad);
    // The tight polished lobe reflects a champagne-white key rather than
    // adding yet more amber over the warm body. The remainder stays bronze.
    let champagne=vec3<f32>(1.0,0.96,0.85)*(1.72*bevel);
    let polished=mix(body,champagne,narrow);
    let rim=mix(vec3<f32>(0.32,0.12,0.025),vec3<f32>(0.82,0.44,0.11),broad);
    return value*(core*polished+(0.27*outer+0.54*middle)*rim);
}
// Silver conductor study: analytic, view-relative studio reflections across
// the existing anti-aliased ribbon. No new geometry, textures, or draw pass.
// A Gaussian convolved with a pixel footprint preserves subpixel energy.
fn silver_lobe(distance:f32, center:f32, width:f32, aa:f32)->f32 {
    let variance=width*width+aa*aa;
    let d=distance-center;
    return exp(-d*d/variance*1.6)*width*inverseSqrt(variance);
}
fn shade_silver_material(v:VertexOut, fade:f32, near_visibility:f32)->vec3<f32> {
    // R44 CPU oldest-tail cull remains conservative: each lobe <= width/aa.
    // At freshness <= .07, fade <= .01853 and aa >= .893, all channels
    // <= 1.05 * 2.282 * fade^2 / aa < .00093, below the .002 cutoff.
    let chrome=p.geometry.w==6.0;
    let distance=v.uv.x*v.radius;
    let cross=max(fade,0.00001);
    // Phase is world anchored, including retraced open curves. Reflections
    // vary smoothly with the camera's view-relative depth, not elapsed time.
    let q=mod_positive(v.spot,1440.0);
    let along=select(mod_positive(q,720.0),min(q,1440.0-q),p.focus.w>0.5);
    let studio=0.5+0.5*cos(along*0.026179939+v.depth*0.72);
    let key=select(smoothstep(0.07,0.87,studio),smoothstep(0.58,0.91,studio),chrome);
    let shift=clamp(v.depth*0.14,-0.34,0.34);
    let aa=mix(0.90,0.54,fade);
    let body=silver_lobe(distance,0.0,select(2.0,1.9,chrome)*cross,aa);
    let bright=silver_lobe(distance,(select(0.66,0.95,chrome)+shift)*cross,select(1.20,0.48,chrome)*cross,aa);
    let rim=silver_lobe(distance,(-1.05+shift)*cross,select(0.65,0.52,chrome)*cross,aa);
    let dark=body*select(0.18,0.13,chrome);
    let reflected=bright*(select(0.38,0.32,chrome)+key*select(0.94,1.65,chrome));
    let edge=rim*(select(0.34,0.68,chrome)+key*select(0.18,0.19,chrome));
    // Tracking magnifies the gaps between strands but deliberately keeps
    // their pixel widths unchanged. Lift only recent metal reflection at
    // close zoom, especially in the dark reflector bands; the nucleus and
    // older cull envelope are unaffected (lift = 1 for fade <= .10).
    let close=select(0.0,smoothstep(1.0,12.0,p.scene.w),p.camera.z>0.5);
    let lift=1.0+close*smoothstep(0.10,0.65,fade)*(1.0-0.44*key)*select(0.90,1.28,chrome);
    let gain=fade*near_visibility*clamp(0.90+0.10*v.depth,0.65,1.05)*lift;
    // Achromatic white reflection with just a cold highlight and dark steel
    // edge, not a blue emissive palette. Chrome has the sharper dark intervals.
    let rgb=vec3<f32>(0.53,0.59,0.66)*dark
        + vec3<f32>(0.96,0.98,1.0)*reflected
        + vec3<f32>(0.70,0.80,0.91)*edge;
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
// Yellow Arrow: a continuous yellow railway line underneath linked cars.
// Cells move with the head, not with the camera or elapsed-clock blinking.
// The screen-space derivative washes distant windows into their mean;
// neither extra geometry nor any new particle allocation is needed.
fn shade_yellow_arrow(age:f32, aa:f32, outer:f32, middle:f32, core:f32, value:f32)->vec3<f32>{
    let distance_in_cars=age*120.0*p.scene.w;
    let cell=fract(distance_in_cars);
    let seam=abs(cell-0.5);
    let car=1.0-smoothstep(0.39-aa,0.46+aa,seam);
    let pane=abs(fract(cell*2.0)-0.5);
    let window=1.0-smoothstep(0.19-aa,0.30+aa,pane);
    let resolved=1.0-smoothstep(0.08,0.38,aa);
    let carriage=mix(0.80,car,resolved);
    let windows=mix(0.50,window*car,resolved);
    // Warm cabin windows give way to a dark amber, unbroken history.
    let train=1.0-smoothstep(4.0,18.0,distance_in_cars);
    let lamp=1.0-smoothstep(0.0,0.34,distance_in_cars);
    let rail=vec3<f32>(0.92,0.38,0.012)*(0.32*core+0.80*middle+1.10*outer);
    let enamel=vec3<f32>(1.0,0.84,0.015)*(core*carriage*0.65+middle*carriage*3.35);
    let cabin=vec3<f32>(1.0,0.99,0.73)*core*windows*1.75;
    let head=vec3<f32>(1.0,0.99,0.88)*(core*1.5+middle*0.85)*lamp;
    return (rail+(enamel+cabin)*train+head)*value;
}
// Elemental material studies. Wave phases are head-relative and bounded:
// slowly advected, no extra geometry/particles, no texture samples or passes.
// Distant small waves are attenuated by the screen-space derivative instead
// of turning into random strobing stripes. The old visibility mask stays.
fn element_wave(age:f32, aa:f32, time:f32, rate:f32)->f32{
    let phase=age*110.0*p.scene.w;
    let resolved=1.0-smoothstep(0.10,0.42,aa);
    return sin(phase*6.2831853-time*rate)*resolved;
}
fn shade_fire(id:f32, age:f32, aa:f32, fade:f32, distance:f32, outer:f32, middle:f32, core:f32, value:f32)->vec3<f32>{
    let wave=element_wave(age,aa,p.right.w,1.1);
    let warm=0.5+0.5*wave;
    if id==10.0 {
        // Ember: asymmetric soft flames move alongside a thin hot filament.
        // Shift the broad emissive tongue while keeping the core unchanged.
        let shift=wave*4.5*fade;
        let width=max(1.0,4.0*fade);
        let d=(distance-shift)/width;
        let tongue=exp(-d*d*2.0)*outer*(2.15+1.25*warm);
        let ash=vec3<f32>(0.62,0.018,0.008)*(outer*3.1+tongue);
        let flame=vec3<f32>(1.0,0.21,0.012)*(middle*(1.9+1.8*warm)+tongue*0.9);
        let glow=vec3<f32>(1.0,0.78,0.31)*core*(0.62+0.62*warm);
        return (ash+flame+glow)*value;
    }
    // Molten fire: continuous, hotter lava ribbon with crimson skin and
    // white-yellow channels where the molten body swells. No hard cuts.
    let width=max(0.95,2.1*fade);
    let d=(distance-wave*1.6*fade)/width;
    let molten=exp(-d*d*2.4)*middle;
    let crust=vec3<f32>(0.69,0.026,0.004)*(outer*4.8+middle*0.7);
    let liquid=vec3<f32>(1.0,0.27,0.015)*(middle*2.0+molten*(1.8+1.5*warm));
    let thread=vec3<f32>(1.0,0.94,0.62)*core*(0.95+0.28*warm);
    return (crust+liquid+thread)*value;
}
fn shade_water(id:f32, age:f32, aa:f32, fade:f32, distance:f32, outer:f32, middle:f32, core:f32, value:f32)->vec3<f32>{
    let wave=element_wave(age,aa,p.right.w,0.58);
    let glint=0.5+0.5*wave;
    let w=max(0.75,1.45*fade);
    if id==12.0 {
        // Caustic: refracted sun streaks braid through clear aquamarine;
        // the two light lobes wander with opposing transverse phases.
        let shift=(2.7+wave*1.4)*fade;
        let a=(distance-shift)/w;
        let b=(distance+shift)/w;
        let caustic=(exp(-a*a*1.8)+exp(-b*b*1.8))*middle;
        let glass=vec3<f32>(0.018,0.46,0.61)*(outer*3.2+middle*1.55);
        let reflection=vec3<f32>(0.65,1.0,0.96)*caustic*(2.6+0.8*glint);
        let thread=vec3<f32>(0.35,0.94,0.85)*core*0.55;
        return (glass+reflection+thread)*value;
    }
    // Current: deep indigo water with a generous cyan body, smooth
    // traveling foam at the edge, narrower bright turbulent center.
    let d=(distance-wave*3.8*fade)/max(1.2,2.9*fade);
    let swell=exp(-d*d*2.1)*middle;
    let depth=vec3<f32>(0.035,0.12,0.85)*(outer*4.0+middle*0.8);
    let stream=vec3<f32>(0.018,0.67,1.0)*(middle*2.9+swell*(1.4+0.7*glint));
    let foam=vec3<f32>(0.71,0.95,1.0)*core*(0.77+0.32*glint);
    return (depth+stream+foam)*value;
}
// Wind is visible through suspended fine material, not through an opaque
// tube. Both variants use only the existing antialiased ribbon and preserve
// its exact visibility mask and geometry. Resolve longitudinal detail only
// when the screen can sample it; distant lines keep continuous light.
fn shade_wind_material(v:VertexOut, age:f32, fade:f32, frequency:f32,
                       longitudinal_footprint:f32, value:f32, distance:f32,
                       outer:f32, middle:f32, core:f32)->vec3<f32>{
    let zephyr=p.geometry.w==14.0;
    let resolved=1.0-smoothstep(0.25,1.35,longitudinal_footprint);
    let time=p.right.w;
    let phase=age*frequency-time*select(2.2,1.3,zephyr);
    let flow=sin(phase)*resolved;
    let edge=(1.0-smoothstep(0.56,0.96,abs(v.uv.x)))
        *smoothstep(0.002,0.016,(outer+middle+core)*value);
    let fresh=smoothstep(0.12,0.58,fade);
    if zephyr {
        // Laminar, cool, nearly transparent air: twin wisps slide sideways
        // together as the continuous pale silver spine stays readable.
        let drift=1.5*flow*fade;
        let separation=(2.7+0.65*flow)*fade;
        let d=abs(abs(distance-drift)-separation);
        let filament=(1.0-smoothstep(0.28,1.55,d))*edge*fresh;
        let mist=vec3<f32>(0.24,0.62,0.53)*(outer*2.15+middle*0.52);
        let thread=vec3<f32>(0.79,1.0,0.91)*core*0.73;
        let wisps=vec3<f32>(0.51,0.93,0.79)*filament*(0.39+0.06*flow);
        return (mist+thread+wisps)*value;
    }
    // A dry gust moves a soft, wide dust ribbon and one finer ivory streak
    // at asymmetric offsets. Long pulses are never a hard striped pattern;
    // a low continuous amber thread is visible between moving gusts.
    let gust=0.56+0.44*flow;
    let skew=(1.3+2.5*flow)*fade;
    let broad=(1.0-smoothstep(0.45,3.8,abs(distance-skew)))*edge*fresh;
    let fine=(1.0-smoothstep(0.23,1.45,abs(distance+skew*0.65)))*edge*fresh;
    let sand=vec3<f32>(0.60,0.32,0.12)*(outer*1.6+middle*0.72);
    let thread=vec3<f32>(0.92,0.72,0.44)*core*0.68;
    let plume=vec3<f32>(0.87,0.65,0.38)*broad*(0.14+0.32*gust);
    let silk=vec3<f32>(1.0,0.91,0.71)*fine*(0.13+0.31*gust);
    return (sand+thread+plume+silk)*value;
}
@fragment
fn fs(v:VertexOut)->@location(0) vec4<f32>{
    // Derivative is evaluated in uniform material control flow, before
    // varying primitive-kind branches, and only for the new materials.
    var element_footprint=0.0;
    if p.geometry.w>=10.0 && p.geometry.w<=13.0 {
        element_footprint=clamp(fwidth(v.freshness)*110.0*p.scene.w,0.001,0.5);
    }
    var wind_footprint=0.0;
    var wind_frequency=0.0;
    if p.geometry.w>=14.0 && p.geometry.w<=15.0 {
        wind_frequency=24.0*max(1.0,p.scene.w);
        wind_footprint=fwidth(v.freshness)*wind_frequency;
    }
    var arrow_footprint=0.0;
    if p.geometry.w==9.0 {arrow_footprint=clamp(fwidth(v.freshness)*120.0*p.scene.w,0.001,0.5);}
    var stardust_footprint=0.0;
    if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
        stardust_footprint=fwidth(v.spot);
    }

    if v.kind==3u{
        let warm=vec3<f32>(1.0,0.97,0.90);
        let tint=mix(p.tint.xyz,warm,0.13);
        if p.vertical.w>1.5 {
            // Small irregular molten contact, not a star-shaped diffraction
            // icon or a broad spherical comet coma. Two joined asymmetric
            // hot lobes and restrained amber heat around them.
            let px=v.uv*33.0;
            let r2=dot(px,px);
            let flint=p.vertical.w>2.5;
            let amber=mix(vec3<f32>(1.0,0.38,0.075),p.tint.xyz,0.12);
            let q=(px-vec2<f32>(-1.0,0.35))*vec2<f32>(0.75,1.3);
            let k=(px-vec2<f32>(1.8,-0.5))*vec2<f32>(1.05,0.85);
            let halo=amber*(0.10*exp(-r2/105.0)+0.40*exp(-r2/29.0));
            let core=vec3<f32>(1.0,0.98,0.90)*(1.55*exp(-dot(q,q)/5.8)+select(0.28,0.82,flint)*exp(-dot(k,k)/3.7));
            return vec4<f32>(halo+core,1.0);
        }
        if p.vertical.w>0.5 {
            // White-hot photospheric core, deep blue graduated scattering
            // halo and four long delicate diffraction spikes. A weaker
            // diagonal pair adds depth without making a hard eight-point icon.
            let px=v.uv*STAR_RADIUS;
            let r2=dot(px,px);
            let xy=abs(px);
            let diag=abs(vec2<f32>(px.x+px.y,px.x-px.y)*0.70710678);
            let white=vec3<f32>(0.95,0.98,1.0);
            let blue=mix(vec3<f32>(0.10,0.30,1.0),p.tint.xyz,0.14);
            let inner_color=mix(vec3<f32>(0.45,0.67,1.0),p.tint.xyz,0.16);
            let outer=blue*(0.23*exp(-r2/320.0)+0.12*exp(-r2/1280.0)+0.035*exp(-r2/3000.0));
            let inner=inner_color*(0.60*exp(-r2/77.0)+0.36*exp(-r2/215.0));
            let core=white*(1.9*exp(-r2/14.0)+0.64*exp(-r2/42.0));
            let rayx=exp(-xy.x/(29.0*p.appearance.x)-xy.y*xy.y/1.26);
            let rayy=exp(-xy.y/(36.0*p.appearance.y)-xy.x*xy.x/1.26);
            let raysoft=exp(-xy.x/(26.0*p.appearance.x)-xy.y*xy.y/5.6)+exp(-xy.y/(32.0*p.appearance.y)-xy.x*xy.x/5.6);
            let raydiag=exp(-diag.x/(22.0*p.appearance.z)-diag.y*diag.y/1.15)+exp(-diag.y/(22.0*p.appearance.w)-diag.x*diag.x/1.15);
            let rays=white*(rayx*0.49+rayy*0.56+raydiag*0.26)+inner_color*raysoft*0.14;
            // The compact ordinary Star should read like the Comet's
            // luminous nucleus, not a second bright seasonal diffraction head.
            // Keep the entire Christmas Star optical profile exactly intact.
            let edge=(1.0-smoothstep(70.0,STAR_RADIUS,sqrt(r2)))*p.geometry.z;
            return vec4<f32>((outer+inner+core+rays)*edge,1.0);
        }
        // A compact hot nucleus and a soft spherical coma. The tail has its
        // own world-space parcels, not a head-aligned elongated rectangle.
        let px=v.uv*22.0;
        let r2=dot(px,px);
        let ink=mix(p.tint.xyz,warm,0.18);
        let halo=ink*(0.19*exp(-r2/105.0)+0.60*exp(-r2/23.0));
        let core=warm*1.35*exp(-r2/8.2);
        return vec4<f32>(halo+core,1.0);
    }
    if v.kind==7u {
        let d=dot(v.uv,v.uv);
        let color=mix(vec3<f32>(0.66,0.80,1.0),vec3<f32>(1.0,0.87,0.64),v.depth);
        let light=(0.18*exp(-d*2.8)+0.82*exp(-d*7.0))*v.freshness;
        return vec4<f32>(color*light,1.0);
    }
    if v.kind>=8u && v.kind<=10u {
        // Needle is a sharply tapered, hot-to-cold metallic streak. Flint
        // uses the same bounded line budget and a brighter individual tip.
        let t=clamp((v.uv.x+1.0)*0.5,0.0,1.0);
        let width=mix(0.22,0.72,sqrt(t));
        let y=abs(v.uv.y)/width;
        let edge=1.0-smoothstep(0.37,1.0,y);
        let flank=1.0-smoothstep(0.6,1.0,abs(v.uv.y));
        let longitudinal=smoothstep(0.0,0.14,t)*(1.0-smoothstep(0.80,1.0,t));
        let flint=v.kind!=8u;
        let hot=mix(vec3<f32>(1.0,0.25,0.018),vec3<f32>(1.0,0.91,0.57),t*(1.0-v.depth));
        let cooling=mix(vec3<f32>(0.26,0.035,0.003),hot,1.0-v.depth);
        var light=cooling*(edge+0.12*flank)*longitudinal*v.freshness*select(1.82,0.92,flint);
        if v.kind==10u {
            // Molten head at the forward end of the actual ballistic fragment.
            let cap_dist=(v.uv.x-0.8)*v.radius;
            let transverse=v.uv.y*v.spot;
            let cap=exp(-(cap_dist*cap_dist+transverse*transverse)/2.4);
            let bright=mix(vec3<f32>(0.92,0.22,0.015),vec3<f32>(1.0,0.94,0.61),1.0-v.depth);
            light+=bright*cap*v.freshness*2.15;
        }
        return vec4<f32>(light,1.0);
    }
    if v.kind==6u {
        if p.vertical.w>1.5 {
            // Thin streak fades from white-yellow to hot copper as it cools.
            let xy=v.uv*v.uv;
            let copper=mix(vec3<f32>(1.0,0.23,0.025),vec3<f32>(1.0,0.91,0.60),1.0-v.depth);
            let light=(0.20*exp(-xy.x*1.9-xy.y*3.3)+1.16*exp(-xy.x*3.1-xy.y*8.5))*v.freshness;
            return vec4<f32>(copper*light,1.0);
        }
        let d=dot(v.uv,v.uv);
        let warm=mix(vec3<f32>(1.0,0.90,0.70),vec3<f32>(0.70,0.87,1.0),v.spot*0.65);
        let ink=mix(p.tint.xyz,warm,0.70);
        let light=(0.33*exp(-d*2.8)+1.08*exp(-d*6.0))*v.freshness;
        return vec4<f32>(ink*light,1.0);
    }
    if v.kind==5u{
        let d=dot(v.uv,v.uv);
        let ink=mix(p.tint.xyz,vec3<f32>(1.0,0.96,0.88),0.48*(1.0-v.depth));
        let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),p.camera.z>1.5);
        // Overlapping low-energy Gaussian parcels form a widening smoke-like
        // wake. The brighter young part gives way to diffuse, cooler old dust.
        let light=(0.32*(1.0-v.depth)*exp(-d*4.5)+0.32*exp(-d*2.0))*v.freshness*near_visibility;
        if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
            let nebula=p.geometry.w<7.5;
            let dust=mix(vec3<f32>(0.34,0.46,0.98),vec3<f32>(0.98,0.50,0.72),1.0-v.depth);
            let gain=select(0.56,0.87,nebula);
            return vec4<f32>(dust*light*gain,1.0);
        }
        return vec4<f32>(ink*light,1.0);
    }
    if v.kind==4u{
        if p.vertical.w>0.5{discard;}
        let d=dot(v.uv,v.uv);
        let ink=mix(p.tint.xyz,vec3<f32>(1.0,0.96,0.85),0.46);
        let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),p.camera.z>1.5);
        let light=(0.62*exp(-d*5.2)+0.15*exp(-d*2.7))*v.freshness*near_visibility;
        if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
            let pearl=mix(vec3<f32>(0.68,0.79,1.0),vec3<f32>(1.0,0.74,0.46),v.spot);
            if p.geometry.w==8.0 {
                // The very same advected 3D parcel remains softly visible
                // for more of its existing lifetime. No extra spawn or
                // synthetic screen-space particle position is introduced.
                let linger=(0.62*exp(-d*5.2)+0.15*exp(-d*2.7))
                    *mix(v.freshness,sqrt(max(0.0,v.freshness)),0.50)*near_visibility;
                return vec4<f32>(pearl*linger*1.10,1.0);
            }
            return vec4<f32>(pearl*light*0.68,1.0);
        }
        return vec4<f32>(ink*light,1.0);
    }
    let age=1.0-v.freshness;
    if age<0.0||age>=1.0{discard;}
    let fade=pow(v.freshness,1.5);
    let near_light=clamp(0.65+0.26*v.depth,0.14,1.1);
    // Hide the cut behind a continuous attenuation band, not by deleting
    // an entire strand. The head at z=1.3 stays fully visible.
    let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),p.camera.z>1.5);
    if near_visibility<0.002{discard;}
    if p.geometry.w==5.0 || p.geometry.w==6.0 {
        let material=shade_silver_material(v,fade,near_visibility);
        if material.z<0.002 {discard;}
        return vec4<f32>(material,1.0);
    }
    let newest_boost=select(0.32,0.55,p.vertical.w>0.5);
    let value=(fade*near_light*(1.15+0.28*cos(age*264.0))+newest_boost*exp(-age*420.0))*near_visibility;
    let distance=v.uv.x*v.radius;
    let d2=distance*distance;
    // Convolve each Gaussian with a minimum pixel footprint; scale peak
    // inversely with increased width to preserve integrated stripe energy.
    // Avoid discontinuous per-layer cutoff at subpixel radii.
    let glow0=max(12.0*fade,0.00001);
    let mid0=max(7.0*fade,0.00001);
    let r=max(1.2*fade,0.00001);
    let glow_width=sqrt(glow0*glow0+1.44);
    let mid_width=sqrt(mid0*mid0+1.44);
    let aa=mix(1.2,0.52,smoothstep(0.35,0.8,fade));
    let footprint=sqrt(r*r+aa*aa);
    let outer=0.035*exp(-d2/(glow_width*glow_width)*4.0)*(glow0/glow_width);
    let middle=0.18*exp(-d2/(mid_width*mid_width)*4.0)*(mid0/mid_width);
    let core=1.15*exp(-d2/(footprint*footprint)*2.7)*(r/footprint);
    let strength=outer+middle+core;
    // Preserve the exact R44 visible-fragment mask and oldest-history cull
    // proof. New optical color can never revive a discarded fragment.
    if strength*value<0.002{discard;}
    if p.geometry.w>0.5 && p.geometry.w<2.5 {
        // Preserve the exact R44 discard mask; its conservative culling
        // proof depends on the original strength*value threshold. Smoothly
        // taper amplified colours at that boundary rather than exposing a cut.
        let edge=smoothstep(0.002,0.012,strength*value);
        return vec4<f32>(shade_neon_material(p.geometry.w,outer,middle,core,v.spot,value)*edge,1.0);
    }
    if p.geometry.w==3.0 || p.geometry.w==4.0 {
        return vec4<f32>(shade_gold_material(v,distance,footprint,outer,middle,core,value),1.0);
    }
    if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
        let material=shade_stardust_material(v,stardust_footprint,fade,value,distance,outer,middle,core);
        if max(max(material.r,material.g),material.b)<0.002{discard;}
        return vec4<f32>(material,1.0);
    }
    if p.geometry.w==9.0 {
        return vec4<f32>(shade_yellow_arrow(age,arrow_footprint,outer,middle,core,value),1.0);
    }
    if p.geometry.w>=10.0 && p.geometry.w<=13.0 {
        let edge=smoothstep(0.002,0.012,strength*value);
        if p.geometry.w<=11.0 {
            return vec4<f32>(shade_fire(p.geometry.w,age,element_footprint,fade,distance,outer,middle,core,value)*edge,1.0);
        }
        return vec4<f32>(shade_water(p.geometry.w,age,element_footprint,fade,distance,outer,middle,core,value)*edge,1.0);
    }
    if p.geometry.w>=14.0 && p.geometry.w<=15.0 {
        let material=shade_wind_material(v,age,fade,wind_frequency,wind_footprint,value,distance,outer,middle,core);
        if max(max(material.r,material.g),material.b)<0.002{discard;}
        return vec4<f32>(material,1.0);
    }
    let ink=select(p.tint.xyz,lights(v.spot),p.tint.w>0.5);
    return vec4<f32>(ink*strength*value,1.0);
}
