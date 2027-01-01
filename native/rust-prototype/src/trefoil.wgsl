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
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> curve: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> mini_blocks: array<i32>;
const HISTORY:f32=10080.0;

fn mod_positive(x:f32,y:f32)->f32{return x-floor(x/y)*y;}
const NEAR:f32=0.15;
const CLEAR_NEAR:f32=0.20;
const FADE_NEAR:f32=0.85;
fn history_span()->f32{return select(select(HISTORY,720.0,p.focus.w>1.5),360.0,p.focus.w>2.5);}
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
fn vs(@builtin(vertex_index) i:u32,@builtin(instance_index) compact:u32)->VertexOut{
    // Instance 0 draws the plain triangle list, instance 1 the compact one.
    // One entry keeps one pipeline, so the fragment program compiles once.
    var corner=i;
    if compact!=0u {
        if p.geometry.y>0.5 {
            let slot=i/6u;
            let seg=mini_blocks[slot/32u]+i32(slot%32u);
            if seg<0 || seg>=i32(p.eye.w) {
                var out:VertexOut;
                out.pos=vec4<f32>(2.0,2.0,2.0,1.0);out.uv=vec2<f32>(0.0);out.freshness=-1.0;out.depth=0.0;out.spot=0.0;out.kind=0u;out.radius=0.0;out.camera_z=0.0;
                return out;
            }
            corner=u32(seg)*6u+i%6u;
        } else {
            // Same exact oriented triangle list and shared corner order.
            let edge=i%4u;
            corner=(i/4u)*6u+select(edge,5u,edge==3u);
        }
    }
    return vertex(corner);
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
            // Miniature bursts use at least 5.2 px; the explicit New Year
            // minute supplies a larger extent in the same ambient slot.
            // Ordinary stars keep their original size.
            let burst=star.z<0.0;
            let size=select(star.w,select(5.2,star.w,star.w>10.0),burst);
            out.pos=vec4<f32>(star.xy+uv*size*pixel(),0.5,1.0);
            if star.z==0.0 {out.pos=vec4<f32>(2.0,2.0,2.0,1.0);}
            out.uv=uv;out.freshness=abs(star.z);out.depth=f32(k%3u)/2.0;
            out.spot=f32(k%6u)+select(0.0,6.0,burst);out.kind=7u;out.radius=size;out.camera_z=1.0;return out;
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
            out.uv=uv;out.freshness=parcel.w;out.depth=age;out.spot=width;out.kind=select(8u,select(9u,10u,tip),flint);out.radius=half_len;out.camera_z=f32(k);return out;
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
    var width=max(12.0*f,1.2*f+2.4)*bevel;
    if p.geometry.w==10.0 || p.geometry.w==11.0 {
        // Fire plumes occupy at most 14px, inside the existing conservative 16px cull margin.
        width=max(14.0*f,4.2+2.3*f)*bevel;
    } else if p.geometry.w==16.0 || p.geometry.w==17.0 {
        // Electrical streamers stay within the same 16px conservative cull padding.
        width=max(14.0*f,3.8+1.6*f)*bevel;
    }
    let radius=width;
    out.pos=clip(v,normal*side*width*pixel());
    // Existing ribbon uv.y is otherwise unused. A signed screen-normal
    // projection approximates a distant studio key reflected by the tube;
    // as the camera turns, the highlight follows the projected orientation.
    var reflected_key=0.0;
    if p.geometry.w==3.0 || p.geometry.w==4.0 {
        reflected_key=dot(normal,vec2<f32>(0.66,-0.75));
    } else if p.geometry.w==10.0 || p.geometry.w==11.0 {
        reflected_key=normal.y;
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
// Compact fourth-power approximation to the pixel-filtered Gaussian.
// The support is finite and the peak bound width/aa is unchanged.
fn chrome_lobe(distance:f32,center:f32,width:f32,aa:f32)->f32 {
    let inv=inverseSqrt(width*width+aa*aa);
    let d=distance-center;
    let t=max(0.0,1.0-d*d*inv*inv*1.6*0.22);
    let t2=t*t;
    return t2*t2*width*inv;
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
    let close=select(0.0,smoothstep(1.0,12.0,p.scene.w),p.camera.z>0.5);
    let close_key=close*key*smoothstep(0.55,0.90,fade);
    let chrome_resolved=smoothstep(0.1,0.5,fade);
    let aa=select(mix(0.90,0.54,fade),mix(1.2,1.1,chrome_resolved)+0.15*close_key,chrome);
    let sep=select(1.0,1.0+0.78*chrome_resolved+0.2*close_key,chrome);
    var body=0.0;
    var bright=0.0;
    var rim=0.0;
    if chrome {
        body=chrome_lobe(distance,0.0,1.9*cross,aa);
        bright=chrome_lobe(distance,(0.95*sep+shift)*cross,0.48*cross,aa);
        rim=chrome_lobe(distance,(-1.05*sep+shift)*cross,0.52*cross,aa);
    } else {
        body=silver_lobe(distance,0.0,2.0*cross,aa);
        bright=silver_lobe(distance,(0.66+shift)*cross,1.20*cross,aa);
        rim=silver_lobe(distance,(-1.05+shift)*cross,0.65*cross,aa);
    }
    let dark=body*select(0.18,0.018,chrome);
    let reflected=bright*(select(0.38,0.26,chrome)+key*select(0.94,1.71,chrome));
    let edge=rim*(select(0.34,0.60,chrome)+key*select(0.18,0.27,chrome));
    // Tracking magnifies the gaps between strands but deliberately keeps
    // their pixel widths unchanged. Lift only recent metal reflection at
    // close zoom, especially in the dark reflector bands; the nucleus and
    // older cull envelope are unaffected (lift = 1 for fade <= .10).
    let lift=1.0+close*smoothstep(0.10,0.65,fade)*(1.0-0.44*key)*select(0.90,1.28,chrome);
    let gain=fade*near_visibility*clamp(0.90+0.10*v.depth,0.65,1.05)*lift;
    // Achromatic white reflection with just a cold highlight and dark steel
    // edge, not a blue emissive palette. Chrome has the sharper dark intervals.
    let rgb=vec3<f32>(0.53,0.59,0.66)*dark
        + vec3<f32>(0.96,0.98,1.0)*reflected
        + vec3<f32>(0.70,0.80,0.91)*edge;
    // Chrome alone: the extra compensation is unit below fade .10 and
    // reduced for close, already-bright reflectors. Preserve Mercury exactly.
    let chrome_gain=1.0+(0.78-0.54*close_key)*smoothstep(0.10,0.70,fade);
    let coverage=1.0-smoothstep(max(0.0,v.radius-0.85),v.radius,abs(distance));
    if !chrome {return rgb*gain;}
    return rgb*gain*chrome_gain*coverage;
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
// Physical fire approximation: a lean attached flame sheet, and dark
// irregular cooling carbon with tiny emissive pockets. Both retain the
// existing trajectory/mesh. Only selected fire material enters this path.
fn flame_shape(x:f32, center:f32, width:f32)->f32{
    return 1.0-smoothstep(0.1,1.0,abs(x-center)/max(0.07,width));
}
fn shade_physical_fire(v:VertexOut, age:f32, fade:f32, near_visibility:f32, fire_footprint:f32)->vec3<f32>{
    let x=v.uv.x;
    let d=x*v.radius;
    let phase=age*215.0*p.scene.w;
    let time=p.right.w;
    let resolved=1.0-smoothstep(0.14,0.48,fire_footprint);
    // Explicit taper above CPU oldest-tail cutoff (.065). No new
    // old-tail fragments can survive behind that conservative cull.
    let life=smoothstep(0.075,0.24,v.freshness)*sqrt(fade)*near_visibility;
    let edge=1.0-smoothstep(0.76,1.0,abs(x));
    if p.geometry.w==10.0 {
        // Flame is shaped by two slowly advected, skewed tongues. The
        // narrow core remains fixed; translucent folds curl outward only
        // where the contiguous plume rises. Screen-up bias is projected
        // onto the ribbon normal, avoiding a sign discontinuity at turns.
        let eddy=sin(phase*2.399963-time*0.72);
        let wave=sin(phase*6.2831853-time*1.35+eddy*0.92);
        let crest=(0.5+0.5*wave)*resolved+0.42*(1.0-resolved);
        let pulse=crest*crest*(0.68+0.32*(0.5+0.5*eddy));
        let lean=clamp(0.62*v.uv.y+0.55*eddy*resolved,-0.96,0.96);
        let rise=(0.19+0.64*pulse)*lean;
        let fold=flame_shape(x,rise,0.14+0.46*pulse)*pulse;
        let lick=flame_shape(x,rise*1.46,0.08+0.15*pulse)*(0.21+0.79*pulse);
        let mantle=flame_shape(x,rise*0.64,0.23+0.43*pulse);
        // Pixel-sized thermal filament through transparent orange vapour;
        // the flame contour, not only the central line, carries light.
        let core_width=max(0.75,1.05*fade);
        let spine=exp(-2.2*d*d/(core_width*core_width));
        let base=vec3<f32>(1.0,0.48,0.065)*spine*0.56;
        let orange=vec3<f32>(1.0,0.20,0.009)*(0.36*mantle+0.70*fold);
        let hot=vec3<f32>(1.0,0.65,0.13)*(0.35*fold+0.68*lick);
        return (base+(orange+hot)*edge)*life;
    }
    // Cooling cinders: interlocked compact grains with different size,
    // height and heat, a dark rough carbon skin and glowing red-orange
    // crevices. No new geometry or particle allocation. Grain envelopes
    // go to zero at their cell boundaries; distant subpixels blend to
    // an average instead of blinking when crossing the pixel grid.
    let grain_phase=phase*8.0+0.46*x;
    let cell=floor(grain_phase);
    let frac=fract(grain_phase);
    let seed=fract(cell*0.61803398875+0.37);
    let seed2=fract(cell*0.41421356237+0.13);
    let detail=1.0-smoothstep(0.22,1.35,fire_footprint*8.0);
    let along=1.0-smoothstep(0.19,0.5,abs(frac-0.5));
    let offset=(seed2-0.5)*0.46*detail;
    let width=(0.17+0.19*seed)*mix(1.0,along,detail);
    let grain=flame_shape(x,offset,width+0.06);
    let hot_cluster=0.5+0.5*sin(phase*0.94-time*0.44);
    let heat=mix(0.48,0.19+0.81*smoothstep(0.49,0.96,seed),detail)
        *(0.14+0.86*smoothstep(0.16,0.88,hot_cluster));
    let fissure=flame_shape(x,offset*0.72,0.055+0.075*heat);
    let carbon=vec3<f32>(0.22,0.17,0.16)*grain*(0.47+0.53*along);
    let red=vec3<f32>(1.0,0.085,0.005)*grain*heat*0.86;
    let orange=vec3<f32>(1.0,0.39,0.018)*fissure*heat*(1.15+0.55*along);
    let yellow=vec3<f32>(1.0,0.83,0.31)*fissure*heat*heat*0.65;
    let stray=flame_shape(x,offset*3.1,0.055)*along*heat*detail*smoothstep(0.82,0.99,seed);
    let coal=vec3<f32>(0.22,0.10,0.08)*exp(-1.6*d*d)*0.42;
    return (coal+carbon+red+orange+yellow+vec3<f32>(1.0,0.24,0.008)*stray*0.55)*edge*life;
}
// Reflection/refraction-like water in the existing antialiased ribbon.
// The dark body and signed displaced Fresnel-ish bands read as a material,
// rather than as an emissive tube. No actual background sampling or fluid
// simulation: a sparse advected cell provides isolated bead/foam silhouettes.
// Pixel-scale optical bands with a finite fourth-power kernel. The width
// and peak normalization use the old Gaussian convolution scale (A=.85);
// the polynomial is an approximation, not an exact integral-preserving Gaussian.
fn water_band_scaled(distance:f32,center:f32,scale:f32,amplitude:f32,limit:f32)->f32 {
    let inside=clamp(center,-limit,limit);
    let d=distance-inside;
    let moved=center-inside;
    let t=max(0.0,1.0-(d*d+0.65*moved*moved)*scale*0.22);
    let t2=t*t;
    return t2*t2*amplitude;
}
fn water_band(distance:f32,center:f32,s:f32,aa:f32,limit:f32)->f32 {
    let inv=inverseSqrt(s*s+aa*aa);
    return water_band_scaled(distance,center,inv*inv,s*inv,limit);
}
// One independently filtered ripple moves all nominal band centers.
// Do not warp the sample coordinate inside a band: that compressed/folded
// subpixel highlights. The left/right key is complementary to retain contrast.
fn water_ripple(phase:f32,center:f32,resolved:f32)->f32 {
    if resolved<=0.0 {return 0.0;}
    return sin(phase+center*0.68)*resolved;
}
fn water_glint(wave:f32,ripple:f32)->f32 {
    return smoothstep(-0.24,0.62,0.62*wave+0.38*ripple);
}
fn shade_water(id:f32, age:f32, aa:f32, fade:f32, distance:f32, outer:f32, middle:f32, core:f32, value:f32)->vec3<f32>{
    let clear=id==12.0;
    let fresh=smoothstep(0.08,0.40,fade);
    let light=value*(1.0+select(0.65,1.35,clear)*fresh*(1.0-0.5*smoothstep(0.60,1.0,fade)));
    if fresh<=0.0 {return select(vec3<f32>(0.09,0.23,0.35)*0.05,vec3<f32>(0.17,0.25,0.34)*0.08,clear)*core*value;}
    let resolved=1.0-smoothstep(0.10,0.42,aa);
    let phase=age*110.0*p.scene.w-p.right.w*0.105;
    let wave=sin(phase*6.2831853)*resolved;
    let ripple_resolved=1.0-smoothstep(0.25,0.90,aa*4.5);
    let ripple_phase=phase*28.274334;
    let base_shift=fade*1.55*wave;
    let warp=0.72*fade;
    let band_limit=fade*(4.4+2.8*smoothstep(0.45,1.0,fade));
    let width=max(0.75,select(6.6,4.0,clear)*fade*(0.87+0.22*wave));
    let ripple=water_ripple(ripple_phase,base_shift,ripple_resolved);
    let shift=base_shift+warp*ripple;
    // A very faint body uses the already computed soft middle profile.
    let body=middle*5.0*fresh;
    let nominal_l=base_shift-0.92*width;
    let nominal_r=base_shift+0.92*width;
    let rim_width=select(0.26,0.24,clear)*width;
    let rim_inv=inverseSqrt(rim_width*rim_width+0.85*0.85);
    let rim_scale=rim_inv*rim_inv;
    let rim_amplitude=rim_width*rim_inv*fresh;
    // The nearest rim is intentional: overlapping far tails washed out the
    // gap. The compact profile vanishes at its support; the original outer
    // visibility test and physical ribbon-edge taper still apply.
    let rim_right=distance>=shift;
    let rim=water_band_scaled(distance,select(nominal_l,nominal_r,rim_right)+warp*ripple,rim_scale,rim_amplitude,band_limit);
    let rim_l=select(rim,0.0,rim_right);
    let rim_r=select(0.0,rim,rim_right);
    let glint=water_glint(wave,ripple);
    // Cell-to-cell spacing, position and bead size vary without new vertices.
    let cell=phase*0.65;
    let seed=fract(floor(cell)*0.61803398875);
    var bead=0.0;
    var bead_light=0.0;
    if fresh>0.0 && resolved>0.0 && seed>=0.28 {
        let along=(fract(cell)-0.50)/max(0.009,aa*0.65);
        let side=select(-1.0,1.0,seed>0.5);
        let radius=max(0.7,select(1.35,1.65,clear)*fade);
        let bead_center=side*(width+2.7*fade);
        let local=vec2<f32>(along,distance-bead_center);
        let bead_variance=0.48*0.48+0.85*0.85;
        let extent=radius+sqrt(bead_variance/0.22);
        if abs(local.x)<extent && abs(local.y)<extent {
            let bead_delta=length(local)-radius;
            let t=max(0.0,1.0-bead_delta*bead_delta/bead_variance*0.22);
            let t2=t*t;
            bead=t2*t2*0.48*inverseSqrt(bead_variance)*fresh*resolved;
            bead_light=0.25+0.75*smoothstep(-0.5,0.7,-local.y/max(radius,0.65));
        }
    }
    if clear {
        let key_r=smoothstep(-0.15,0.15,0.92*wave+0.8*ripple);
        let key_l=1.0-key_r;
        var streak=0.0;
        if wave>0.18 && fresh>0.0 {
            streak=water_band(distance,base_shift+(warp+0.34*width)*ripple,0.14*width,0.85,band_limit)*smoothstep(0.18,0.78,wave)*fresh;
        }
        let glass=vec3<f32>(0.025,0.056,0.087)*body*0.05;
        let rim_total=rim_l+rim_r;
        let lit_rim=rim_l*key_l+rim_r*key_r;
        let blue_rim=vec3<f32>(0.19,0.31,0.48)*(0.31*rim_total-0.18*lit_rim);
        let silver=vec3<f32>(0.96,0.98,1.0)*(0.05*rim_total+0.95*lit_rim)*(0.46+1.62*glint);
        let facet=vec3<f32>(1.0,0.91,0.77)*streak*0.78;
        let droplets=vec3<f32>(0.85,0.93,1.0)*bead*bead_light*1.35;
        return (glass+blue_rim+silver+facet+droplets+vec3<f32>(0.17,0.25,0.34)*core*0.08)*light;
    }
    let nominal_crest=base_shift+(0.61+0.19*wave)*width;
    let crest_band=water_band_scaled(distance,nominal_crest+(warp+0.22*width)*ripple,rim_scale,rim_amplitude,band_limit);
    let foam=smoothstep(-0.34,0.42,0.54*wave+0.46*ripple);
    let nominal_stream=base_shift-0.28*width;
    let stream=water_band(distance,nominal_stream+(warp-0.24*width)*ripple,0.17*width,0.85,band_limit)*fresh;
    let deep_blue=(vec3<f32>(0.018,0.075,0.14)*0.12+vec3<f32>(0.009,0.075,0.16)*(0.11+0.18*glint))*body;
    let edge=vec3<f32>(0.13,0.29,0.42)*(rim_l+rim_r)*(0.11+0.32*glint);
    let surface=vec3<f32>(0.98,0.99,1.0)*crest_band*(0.05+1.85*foam);
    let current=vec3<f32>(0.11,0.27,0.42)*stream*(0.15+0.8*glint);
    let spray=vec3<f32>(0.92,0.97,1.0)*bead*bead_light*foam*1.15;
    return (deep_blue+edge+surface+current+spray+vec3<f32>(0.09,0.23,0.35)*core*0.05)*light;
}
// Air is transparent: only fine suspended strands or airborne dust scatter
// light. No emissive core or luminous tube. Reuse the original ribbon's
// fixed geometry and conservative dense-view/oldest-history cull bounds;
// feather subpixel strands.
fn wind_strand(x:f32, center:f32, width:f32, aa:f32)->f32{
    let inv=1.0/max(width,aa);
    let t=max(0.0,1.0-abs(x-center)*inv*0.625);
    return t*t*width*inv;
}
fn shade_wind_material(v:VertexOut, age:f32, fade:f32, frequency:f32,
                       longitudinal_footprint:f32, value:f32)->vec3<f32>{
    let x=v.uv.x;
    let aa=0.55/max(v.radius,1.0);
    let time=p.right.w;
    let along=age*frequency;
    let resolved=1.0-smoothstep(0.18,1.10,longitudinal_footprint);
    let envelope=(1.0-smoothstep(0.66,1.0,abs(x)))*fade*smoothstep(0.07,0.22,v.freshness);
    if p.geometry.w==14.0 {
        // Three independent translucent ribbons can overlap, separate
        // and curl with cross-flow. Their white scatter is deliberately
        // desaturated; the broad veil is never a solid body.
        let a=sin(along-time*0.42);
        let b=sin(along*1.62+time*0.25+1.1);
        let c=a*b;
        let fold=0.55+0.45*b;
        let s0=wind_strand(x,-0.44+0.30*a,0.13+0.045*fold,aa);
        let s1=wind_strand(x,0.42+0.34*b,0.105+0.05*(1.0-fold),aa);
        let s2=wind_strand(x,0.05+0.49*c,0.065,aa);
        let veil=0.105*(1.0-x*x)*(0.65+0.35*a);
        let scatter=(0.45*s0+0.36*s1+0.27*s2)*resolved+veil;
        let unresolved=0.16*wind_strand(x,0.0,0.25,aa)*(1.0-resolved);
        return vec3<f32>(0.82,0.88,0.96)*(scatter+unresolved)*value*envelope;
    }
    // Dry wind: pale fine sandy fibers and irregular, well-separated
    // advecting elongated flecks, without new particles or a Gold core.
    let gust=sin(along*0.69-time*0.85);
    let drift=2.0*gust*gust-1.0;
    let dust_phase=along*2.7+time*1.35;
    let cell=floor(dust_phase);
    let h=fract(cell*0.61803399+0.381966);
    let grain_x=(h-0.5)*1.48+0.08*gust;
    let grain_u=fract(dust_phase);
    let grain_len=0.14+0.16*h;
    let grain_window=max(0.0,1.0-abs(grain_u-0.5)/grain_len);
    let grain_gate=grain_window*grain_window*clamp((h-0.28)*2.94,0.0,1.0)
        *clamp(1.0-longitudinal_footprint*4.0,0.0,1.0);
    let fleck=wind_strand(x,grain_x,0.035+0.025*h,aa)*grain_gate;
    let fiber=wind_strand(x,-0.16+0.37*gust,0.050,aa);
    let fiber2=wind_strand(x,0.24+0.25*drift,0.036,aa);
    let grain=resolved*(1.25*fleck+0.30*fiber+0.21*fiber2);
    let haze=0.080*(1.0-x*x)*(0.60+0.40*gust);
    let unresolved=0.115*(1.0-resolved)*wind_strand(x,0.0,0.22,aa);
    return (vec3<f32>(0.64,0.49,0.36)*(haze+unresolved)
          +vec3<f32>(0.94,0.84,0.69)*grain)*value*envelope;
}
// Pastel bulbs are stable per distant anchor; no hue cycling or strobing.
fn festive_glint_color(k:u32)->vec3<f32>{
    switch k%6u {
        case 0u: {return vec3<f32>(1.0,0.42,0.34);}
        case 1u: {return vec3<f32>(1.0,0.87,0.43);}
        case 2u: {return vec3<f32>(0.49,1.0,0.64);}
        case 3u: {return vec3<f32>(0.42,0.81,1.0);}
        case 4u: {return vec3<f32>(0.70,0.54,1.0);}
        default: {return vec3<f32>(1.0,0.48,0.77);}
    }
}
// Soft expanding miniature fireworks, evaluated only in the same rare
// signed ambient quad. Fold eight rays into two coordinate pairs. Compact
// quadratic kernels replace three exponentials without extra geometry,
// anchors, textures, draw passes or uniform data.
// Only the explicitly timed annual burst has a large quad. Each pixel
// addresses its nearest one of sixteen radial molten particles. The
// rotation, velocity and trail length vary per particle; gravity bends
// the burst down as the hot tips dim into warm trails. No extra vertices.
fn new_year_spark_burst(v:VertexOut)->vec3<f32>{
    let age=v.freshness;
    let rise=smoothstep(0.0,0.10,age);
    let fade=1.0-smoothstep(0.49,1.0,age);
    let q=v.uv+vec2<f32>(0.0,0.18*age*age);
    let rotation=v.spot*0.43;
    let at_center=dot(q,q)<0.000000000001;
    let angle=atan2(select(q.y,0.0,at_center),select(q.x,1.0,at_center));
    let raw_slot=round((angle+rotation)*2.54647908947);
    let slot=mod_positive(raw_slot,16.0);
    let phi=slot*0.39269908170-rotation;
    let ray=vec2<f32>(cos(phi),sin(phi));
    let seed=fract((slot+40.0)*0.61803398875+v.spot*0.3721);
    let seed2=fract((slot+40.0)*0.41421356237+v.spot*0.237);
    let speed=0.48+0.38*seed;
    let radius=0.035+speed*age*(2.0-age);
    let life=1.0-smoothstep(0.58+0.16*seed2,1.0,age);
    let center=ray*radius;
    let head=q-center;
    let preceding=max(0.0,age-(0.09+0.12*seed2));
    let tail=ray*(0.035+speed*preceding*(2.0-preceding))
        +vec2<f32>(0.0,0.18*(age*age-preceding*preceding));
    let delta=center-tail;
    let t=clamp(dot(q-tail,delta)/max(dot(delta,delta),0.00001),0.0,1.0);
    let d=q-mix(tail,center,t);
    let px=1.0/max(v.radius,1.0);
    let width=max(1.05*px,0.021)*(0.65+0.35*t);
    let trail=max(0.0,1.0-dot(d,d)/(width*width));
    let tip=max(0.0,1.0-dot(head,head)/(3.2*px*px));
    let warm=vec3<f32>(1.0,0.72,0.30);
    let color=select(p.tint.xyz,festive_glint_color(u32(v.spot+slot+56.0)),p.tint.w>0.5);
    let tint=mix(color,warm,select(0.08,0.34,p.tint.w>0.5));
    let core_color=mix(tint,vec3<f32>(1.0,0.96,0.82),0.52);
    let nucleus_radius=max(2.2*px,0.025);
    let nucleus=max(0.0,1.0-dot(q,q)/(nucleus_radius*nucleus_radius));
    let nucleus_fade=1.0-smoothstep(0.11,0.28,age);
    let sparks=trail*trail*(0.30+0.62*t)*tint+tip*tip*core_color*0.94;
    let launch=nucleus*nucleus*nucleus_fade*core_color*0.55;
    return (sparks*life+launch)*rise*fade*(1.0-smoothstep(0.85,1.0,length(v.uv)));
}
fn festive_glint_burst(v:VertexOut)->vec3<f32>{
    let age=v.freshness;
    let rise=smoothstep(0.0,0.32,age);
    let fade=1.0-smoothstep(0.48,1.0,age);
    let radius=0.14+0.70*age;
    let inner=max(0.0,radius-(0.22+0.24*(1.0-age)));
    let xy=abs(v.uv);
    let axial=max(xy.x,xy.y);
    let diagonal=(xy.x+xy.y)*0.70710678;
    let axial_end=max(max(inner-axial,axial-radius),0.0);
    let diagonal_end=max(max(inner-diagonal,diagonal-radius),0.0);
    let cross_axis=min(xy.x,xy.y);
    let cross_diag=abs(xy.x-xy.y)*0.70710678;
    let aa=max(0.17,1.30/max(v.radius,1.0));
    let inv=1.0/(aa*aa);
    let a=clamp(1.0-(axial_end*axial_end+cross_axis*cross_axis)*inv,0.0,1.0);
    let b=clamp(1.0-(diagonal_end*diagonal_end+cross_diag*cross_diag)*inv,0.0,1.0);
    let center=clamp(1.0-dot(v.uv,v.uv)*7.0,0.0,1.0);
    let core=center*center*(1.0-smoothstep(0.1,0.48,age));
    let color=festive_glint_color(u32(v.spot)-6u);
    let alternate=festive_glint_color(u32(v.spot)-4u);
    let edge=1.0-smoothstep(0.74,0.98,length(v.uv));
    // Per-channel maximum prevents overlapping bright rays from blooming
    // into a saturated white dot. The smooth compact profile maintains
    // subpixel continuity as sparks travel outward.
    let light=max(color*a*a*(3.0-2.0*a)*0.99,alternate*b*b*(3.0-2.0*b)*0.88);
    let nucleus=vec3<f32>(1.0,0.96,0.83)*core*0.40;
    return max(light,nucleus)*rise*fade*edge;
}
// The option changes hue only: hold the strongest original channel constant.
// Off is the exact original RGB; no particle or ribbon work is added.
fn particle_color(rgb:vec3<f32>)->vec3<f32>{
    if fract(p.vertical.w)<0.0625 {return rgb;}
    var theme=p.tint.xyz;
    if p.tint.w>0.5 {theme=lights(p.scene.x);}
    let peak=max(max(rgb.r,rgb.g),rgb.b);
    return theme*(peak/max(max(max(theme.r,theme.g),theme.b),0.001));
}
// Electric field studies: sharp forked leaders and soft ionized corona
// brushes. The visible branch network is analytical inside the existing
// padded ribbon, not extra vertices or a stochastic particle simulator.
// Screen-footprint filtering washes tiny branch detail into a glow rather
// than flickering at unresolved distances. Local breathing is slow.
fn electric_filament(distance:f32, center:f32, width:f32)->f32{
    let falloff=clamp(1.0-abs(distance-center)/max(0.75,width),0.0,1.0);
    return falloff*falloff;
}
fn electric_triangle(x:f32)->f32{
    return 1.0-abs(fract(x)*2.0-1.0);
}
fn shade_electric(v:VertexOut, age:f32, fade:f32, near_visibility:f32, electric_footprint:f32)->vec3<f32>{
    let d=v.uv.x*v.radius;
    let x=v.uv.x;
    let phase=age*145.0*p.scene.w;
    let cell=floor(phase);
    let u=fract(phase);
    let seed=fract(cell*0.61803398875+0.37);
    let seed2=fract(cell*0.41421356237+0.71);
    let detail=1.0-clamp((electric_footprint-0.18)*1.6,0.0,1.0);
    let side=select(-1.0,1.0,seed2>0.5);
    let time=p.right.w;
    let life=smoothstep(0.075,0.21,v.freshness)*(0.4+0.60*fade)*near_visibility;
    let edge=1.0-smoothstep(0.78,1.0,abs(x));
    if p.geometry.w==16.0 {
        // Angular displaced leader, side channel and tapered fork.
        // Cell endpoints fade to zero; slow changes never flash the line off.
        let jitter=(electric_triangle(phase*3.0)-0.5)*min(5.5,v.radius*0.88)*detail;
        let spine=electric_filament(d,jitter,1.45+fade);
        let rise=clamp(u*10.0,0.0,1.0);
        let end=0.56+0.40*seed;
        let climb=clamp(u/end,0.0,1.0);
        let zig=(electric_triangle(u*3.0+seed2)-0.5)*climb*0.48;
        let reach=side*v.radius*(climb*(0.62+0.21*seed)+zig);
        let on=rise*clamp((end-u)*6.0,0.0,1.0);
        let limb=electric_filament(d,reach+jitter,mix(2.4,1.1,climb))*on;
        let split=clamp((u-0.30)*3.0,0.0,1.0);
        let fork_center=reach-side*v.radius*split*0.58;
        let fork=electric_filament(d,fork_center+jitter,mix(1.8,1.1,split))*on*split;
        let pulse=0.82+0.18*electric_triangle(time*0.17+seed);
        let blue=vec3<f32>(0.12,0.36,1.0);
        let ice=vec3<f32>(0.77,0.92,1.0);
        let glow=blue*electric_filament(d,jitter,3.8)*0.45;
        let leaders=(ice*limb*1.10+blue*fork*1.10)*detail;
        return (ice*spine*1.12+(leaders+glow)*edge)*life*pulse;
    }
    // Corona has a diffuse ionized plasma plume, not a sharp emissive
    // centerline. Curving sheetlets flare asymmetrically and overlap,
    // with sparse diffuse brush tips and quiet local breathing.
    let breath=electric_triangle(time*0.12+seed2);
    let drift=(0.16*(breath-0.5)+0.20*(seed-0.5))*detail;
    let q=u*u;
    let root=clamp(u*10.0,0.0,1.0)*clamp((1.0-u)*4.0,0.0,1.0);
    let c1=v.radius*side*(q*(0.62+0.26*seed)+drift*u);
    let c2=-v.radius*side*(0.73*q-0.08*u+drift*u);
    let flare=0.35+0.65*root;
    let plume1=electric_filament(d,c1,2.1+3.1*flare)*root;
    let plume2=electric_filament(d,c2,1.8+2.6*flare)*root;
    let center=electric_filament(d,0.0,2.8);
    let sheath=electric_filament(d,0.0,v.radius)*0.58;
    let indigo=vec3<f32>(0.20,0.07,0.70);
    let lavender=vec3<f32>(0.48,0.24,1.0);
    let pale=vec3<f32>(0.82,0.70,1.0);
    let streamer=lavender*(plume1*1.3+plume2*0.87)*detail*(0.77+0.23*breath);
    let glint=pale*center*(0.22+root*0.28);
    return (glint+(indigo*sheath+streamer)*edge)*life;
}
@fragment
fn fs(v:VertexOut)->@location(0) vec4<f32>{
    // Derivative is evaluated in uniform material control flow, before
    // varying primitive-kind branches, and only for the new materials.
    var electric_footprint=0.0;
    if p.geometry.w==16.0 || p.geometry.w==17.0 {
        electric_footprint=fwidth(v.freshness)*145.0*p.scene.w;
    }
    var fire_footprint=0.0;
    if p.geometry.w==10.0 || p.geometry.w==11.0 {
        fire_footprint=clamp(fwidth(v.freshness)*215.0*p.scene.w,0.001,0.5);
    }
    var element_footprint=0.0;
    if p.geometry.w>=12.0 && p.geometry.w<=13.0 {
        element_footprint=clamp(fwidth(v.freshness)*110.0*p.scene.w,0.001,0.5);
    }
    var wind_footprint=0.0;
    var wind_frequency=0.0;
    if p.geometry.w>=14.0 && p.geometry.w<=15.0 {
        wind_frequency=190.0;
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
        if v.spot>=6.0 && v.radius>10.0 {return vec4<f32>(new_year_spark_burst(v),1.0);}
        if p.tint.w>0.5 && v.spot>=6.0 {
            return vec4<f32>(festive_glint_burst(v),1.0);
        }
        let d=dot(v.uv,v.uv);
        let natural=mix(vec3<f32>(0.66,0.80,1.0),vec3<f32>(1.0,0.87,0.64),v.depth);
        // Keep stars partly white/natural (especially the silver materials)
        // while allowing the entire palette family to be recognizable.
        var color=mix(natural,p.tint.xyz,0.72);
        if p.tint.w>0.5 {color=mix(natural,festive_glint_color(u32(v.spot)),0.80);}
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
        if fract(p.vertical.w)<0.0625 {return vec4<f32>(light,1.0);}
        var ink=p.tint.xyz;
        if p.geometry.w>0.5 || p.tint.w>0.5 {
            // Each molten primitive carries its stable integer slot. Its two
            // exact host-computed endpoints occupy unused Comet uniforms.
            let k=min(31u,u32(round(v.camera_z)));
            let idx=min(k,29u);
            let extra=8u+2u*(max(k,30u)-30u);
            let cool=select(p.dust_positions[idx].xyz,p.sparks[extra].xyz,k>=30u);
            let hot=select(p.dust_vectors[idx].xyz,p.sparks[extra+1u].xyz,k>=30u);
            let progress=select(t,0.5*t+select(0.0,0.5,v.kind==10u),flint);
            let heat=(0.20+0.80*progress)*(1.0-v.depth);
            ink=mix(cool,hot,clamp(heat,0.0,1.0));
        }
        let peak=max(max(light.r,light.g),light.b);
        return vec4<f32>(ink*(peak/max(max(max(ink.r,ink.g),ink.b),0.001)),1.0);
    }
    if v.kind==6u {
        if p.vertical.w>1.5 {
            // Thin streak fades from white-yellow to hot copper as it cools.
            let xy=v.uv*v.uv;
            let copper=mix(vec3<f32>(1.0,0.23,0.025),vec3<f32>(1.0,0.91,0.60),1.0-v.depth);
            let light=(0.20*exp(-xy.x*1.9-xy.y*3.3)+1.16*exp(-xy.x*3.1-xy.y*8.5))*v.freshness;
            return vec4<f32>(particle_color(copper*light),1.0);
        }
        let d=dot(v.uv,v.uv);
        let warm=mix(vec3<f32>(1.0,0.90,0.70),vec3<f32>(0.70,0.87,1.0),v.spot*0.65);
        let ink=mix(p.tint.xyz,warm,0.70);
        let light=(0.33*exp(-d*2.8)+1.08*exp(-d*6.0))*v.freshness;
        return vec4<f32>(particle_color(ink*light),1.0);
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
            return vec4<f32>(particle_color(dust*light*gain),1.0);
        }
        return vec4<f32>(particle_color(ink*light),1.0);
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
                return vec4<f32>(particle_color(pearl*linger*1.10),1.0);
            }
            return vec4<f32>(particle_color(pearl*light*0.68),1.0);
        }
        return vec4<f32>(particle_color(ink*light),1.0);
    }
    let age=1.0-v.freshness;
    if age<0.0||age>=1.0{discard;}
    let fade=pow(v.freshness,1.5);
    let near_light=clamp(0.65+0.26*v.depth,0.14,1.1);
    // Hide the cut behind a continuous attenuation band, not by deleting
    // an entire strand. The head at z=1.3 stays fully visible.
    let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),p.camera.z>1.5);
    if near_visibility<0.002{discard;}
    if p.geometry.w==16.0 || p.geometry.w==17.0 {
        let material=shade_electric(v,age,fade,near_visibility,electric_footprint);
        if max(max(material.r,material.g),material.b)<0.002{discard;}
        return vec4<f32>(material,1.0);
    }
    if p.geometry.w==10.0 || p.geometry.w==11.0 {
        let material=shade_physical_fire(v,age,fade,near_visibility,fire_footprint);
        if max(max(material.r,material.g),material.b)<0.002{discard;}
        return vec4<f32>(material,1.0);
    }
    if p.geometry.w==5.0 || p.geometry.w==6.0 {
        let material=shade_silver_material(v,fade,near_visibility);
        if material.z<0.002 {discard;}
        return vec4<f32>(material,1.0);
    }
    if p.geometry.w>=14.0 && p.geometry.w<=15.0 {
        let material=shade_wind_material(v,age,fade,wind_frequency,wind_footprint,near_light*near_visibility);
        if max(max(material.r,material.g),material.b)<0.002{discard;}
        return vec4<f32>(material,1.0);
    }
    let newest_boost=select(0.32,0.55,p.vertical.w>0.5);
    let base_value=(fade*near_light*(1.15+0.28*cos(age*264.0))+newest_boost*exp(-age*420.0))*near_visibility;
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
    let aa=1.4;
    let footprint=sqrt(r*r+aa*aa);
    let outer=0.035*exp(-d2/(glow_width*glow_width)*4.0)*(glow0/glow_width);
    let middle=0.18*exp(-d2/(mid_width*mid_width)*4.0)*(mid0/mid_width);
    let core=1.15*exp(-d2/(footprint*footprint)*2.7)*(r/footprint);
    let strength=outer+middle+core;
    // The widened core has a lower peak at the oldest-history cutoff.
    // Keep the 0.002 cutoff before brightness compensation.
    let visibility=strength*base_value;
    if visibility<0.002{discard;}
    let offset=fade-0.75;
    let gain=1.0+max(0.0,0.075-0.72*offset*offset);
    let value=base_value*gain;
    if p.geometry.w>0.5 && p.geometry.w<2.5 {
        // Taper amplified colours at the unamplified visibility boundary.
        let edge=smoothstep(0.002,0.012,visibility);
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
    if p.geometry.w>=12.0 && p.geometry.w<=13.0 {
        let edge=smoothstep(0.002,0.012,visibility)
            *(1.0-smoothstep(max(0.0,v.radius-0.85),v.radius,abs(distance)));
        return vec4<f32>(shade_water(p.geometry.w,age,element_footprint,fade,distance,outer,middle,core,value)*edge,1.0);
    }
    let ink=select(p.tint.xyz,lights(v.spot),p.tint.w>0.5);
    return vec4<f32>(ink*strength*value,1.0);
}
