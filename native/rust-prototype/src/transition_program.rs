// Build only the optional transition variant from the integrated steady shader.
// The steady pipeline remains exactly the material/ambient implementation
// selected for this build. Anchors are checked so changes to the common code
// cannot silently produce a broken transition shader.
pub(super) fn source() -> String {
    source_from(include_str!("trefoil.wgsl"))
}

fn source_from(steady: &str) -> String {
    // Rust normalizes CRLF inside raw string anchors, but include_str! preserves
    // the checkout bytes. Canonicalize only the optional transition variant so
    // Windows and LF checkouts generate identical WGSL; the steady shader is unchanged.
    let mut shader = steady.replace("\r\n", "\n");
    replace(
        &mut shader,
        r#"    star_origins: array<vec4<f32>,32>,
    ambient_field: array<vec4<f32>,64>,
}
@group(0) @binding(0) var<uniform> p: Params;
"#,
        r#"    star_origins: array<vec4<f32>,32>,
    ambient_field: array<vec4<f32>,64>,
    transition: vec4<f32>, // active, orthographic-to-perspective mix, tracking mix, reserved
}
@group(0) @binding(0) var<uniform> p: Params;
"#,
    );
    replace(
        &mut shader,
        r#"fn sample_at(index:i32)->vec3<f32>{return sample_value(index).xyz;}
fn unwrap_phase(stored:f32,expected:f32)->f32{return stored+round((expected-stored)/1440.0)*1440.0;}
fn direction(v:vec3<f32>)->vec3<f32>{
    if p.camera.z>1.5 {
        return vec3<f32>(dot(v,p.right.xyz),dot(v,p.vertical.xyz),dot(v,p.forward.xyz));
"#,
        r#"fn sample_at(index:i32)->vec3<f32>{return sample_value(index).xyz;}
fn unwrap_phase(stored:f32,expected:f32)->f32{return stored+round((expected-stored)/1440.0)*1440.0;}
fn in_transition()->bool{return p.transition.x>0.5;}
fn perspective_projection()->bool{return in_transition() || p.camera.z>1.5;}
// The intermediate homogeneous w is affine in the world position, so
// clipping and the CPU frustum use the same common plane.
fn projection_w(v:vec3<f32>)->f32{
    if in_transition(){return 1.0+p.transition.y*(0.3-v.z);}
    return v.z;
}
fn direction(v:vec3<f32>)->vec3<f32>{
    if in_transition(){
        let z=dot(v,p.forward.xyz);
        return vec3<f32>(dot(v,p.right.xyz),dot(v,p.vertical.xyz),mix(z,-z,p.transition.y));
    }
    if p.camera.z>1.5 {
        return vec3<f32>(dot(v,p.right.xyz),dot(v,p.vertical.xyz),dot(v,p.forward.xyz));
"#,
    );
    replace(
        &mut shader,
        r#"}
fn camera(v:vec3<f32>)->vec3<f32>{
    if p.camera.z>1.5{return direction(v-p.eye.xyz);}
    return direction(v-p.focus.xyz);
"#,
        r#"}
fn camera(v:vec3<f32>)->vec3<f32>{
    if in_transition(){
        let d=v-p.eye.xyz;
        return vec3<f32>(dot(d,p.right.xyz),dot(d,p.vertical.xyz),dot(d,p.forward.xyz));
    }
    if p.camera.z>1.5{return direction(v-p.eye.xyz);}
    return direction(v-p.focus.xyz);
"#,
    );
    replace(
        &mut shader,
        r#"fn star_screen_scale()->f32{return clamp(min(p.scene.y,p.scene.z)/720.0,0.68,1.45);}
fn clip(v:vec3<f32>,offset:vec2<f32>)->vec4<f32>{
    if p.camera.z>1.5{
        return vec4<f32>(v.xy*scale()+offset*v.z,v.z-NEAR,v.z);
"#,
        r#"fn star_screen_scale()->f32{return clamp(min(p.scene.y,p.scene.z)/720.0,0.68,1.45);}
fn clip(v:vec3<f32>,offset:vec2<f32>)->vec4<f32>{
    if in_transition(){
        let w=projection_w(v);
        let depth=mix(clamp(0.5-v.z*0.06,0.001,0.999),1.3-v.z-NEAR,p.transition.y);
        return vec4<f32>(v.xy*scale()+offset*w,clamp(depth,0.0,max(w,0.0)),w);
    }
    if p.camera.z>1.5{
        return vec4<f32>(v.xy*scale()+offset*v.z,v.z-NEAR,v.z);
"#,
    );
    replace(
        &mut shader,
        r#"}
fn screen_delta(v:vec3<f32>,head:vec3<f32>)->vec2<f32>{
    if p.camera.z>1.5 {
        if v.z<CLEAR_NEAR || head.z<CLEAR_NEAR {return vec2<f32>(0.0);}
        return (v.xy/v.z-head.xy/head.z)*scale()/pixel();
    }
    return (v.xy-head.xy)*scale()/pixel();
"#,
        r#"}
fn screen_delta(v:vec3<f32>,head:vec3<f32>)->vec2<f32>{
    if perspective_projection() {
        let w=projection_w(v);let hw=projection_w(head);
        if w<CLEAR_NEAR || hw<CLEAR_NEAR {return vec2<f32>(0.0);}
        return (v.xy/w-head.xy/hw)*scale()/pixel();
    }
    return (v.xy-head.xy)*scale()/pixel();
"#,
    );
    replace(
        &mut shader,
        r#"            let star_size=STAR_RADIUS*star_screen_scale()*select(1.0,0.42,p.vertical.w>1.5);
            out.pos=clip(head,uv*select(22.0*p.appearance.x,star_size,star)*pixel());
            out.uv=uv;out.freshness=0.0;out.depth=0.0;out.spot=0.0;out.kind=3u;out.radius=0.0;out.camera_z=head.z;
            return out;
        }
"#,
        r#"            let star_size=STAR_RADIUS*star_screen_scale()*select(1.0,0.42,p.vertical.w>1.5);
            out.pos=clip(head,uv*select(22.0*p.appearance.x,star_size,star)*pixel());
            out.uv=uv;out.freshness=0.0;out.depth=0.0;out.spot=0.0;out.kind=3u;out.radius=0.0;out.camera_z=projection_w(head);
            return out;
        }
"#,
    );
    replace(
        &mut shader,
        r#"            let center=0.5*(tail+tip_screen);
            out.pos=clip(head,(center+axis*uv.x*half_len+normal*uv.y*width)*pixel());
            if parcel.w<=0.0 || (p.camera.z>1.5 && (v.z<CLEAR_NEAR || tail_view.z<CLEAR_NEAR)){out.pos=vec4<f32>(2.0,2.0,2.0,1.0);}
            out.uv=uv;out.freshness=parcel.w;out.depth=age;out.spot=width;out.kind=select(8u,select(9u,10u,tip),flint);out.radius=half_len;out.camera_z=v.z;return out;
        }
        if p.vertical.w>0.5 {
"#,
        r#"            let center=0.5*(tail+tip_screen);
            out.pos=clip(head,(center+axis*uv.x*half_len+normal*uv.y*width)*pixel());
            if parcel.w<=0.0 || (perspective_projection() && (projection_w(v)<CLEAR_NEAR || projection_w(tail_view)<CLEAR_NEAR)){out.pos=vec4<f32>(2.0,2.0,2.0,1.0);}
            out.uv=uv;out.freshness=parcel.w;out.depth=age;out.spot=width;out.kind=select(8u,select(9u,10u,tip),flint);out.radius=half_len;out.camera_z=projection_w(v);return out;
        }
        if p.vertical.w>0.5 {
"#,
    );
    replace(
        &mut shader,
        r#"            let stretch=select(1.8+1.1*sqrt(parcel.w),4.7+3.0*sqrt(parcel.w),p.vertical.w>1.5);
            out.pos=clip(head,(carry+drift+axis*uv.x*width*stretch+normal*uv.y*width)*pixel());
            if parcel.w<=0.0 || (p.camera.z>1.5 && (v.z<CLEAR_NEAR || origin.z<CLEAR_NEAR)){out.pos=vec4<f32>(2.0,2.0,2.0,1.0);}
            out.uv=uv;out.freshness=parcel.w*select(1.0,0.95,p.vertical.w>1.5);out.depth=a;out.spot=f32(k%3u)/2.0;out.kind=6u;out.radius=width;out.camera_z=v.z;return out;
        }
        if spark>16u {
"#,
        r#"            let stretch=select(1.8+1.1*sqrt(parcel.w),4.7+3.0*sqrt(parcel.w),p.vertical.w>1.5);
            out.pos=clip(head,(carry+drift+axis*uv.x*width*stretch+normal*uv.y*width)*pixel());
            if parcel.w<=0.0 || (perspective_projection() && (projection_w(v)<CLEAR_NEAR || projection_w(origin)<CLEAR_NEAR)){out.pos=vec4<f32>(2.0,2.0,2.0,1.0);}
            out.uv=uv;out.freshness=parcel.w*select(1.0,0.95,p.vertical.w>1.5);out.depth=a;out.spot=f32(k%3u)/2.0;out.kind=6u;out.radius=width;out.camera_z=projection_w(v);return out;
        }
        if spark>16u {
"#,
    );
    replace(
        &mut shader,
        r#"            let emission=p.dust_vectors[k];
            let v=camera(parcel.xyz);
            let behind=p.camera.z>1.5 && v.z<CLEAR_NEAR;
            let age=parcel.w;
            let screen_scale=clamp(min(p.scene.y,p.scene.z)/720.0,0.6,1.4);
"#,
        r#"            let emission=p.dust_vectors[k];
            let v=camera(parcel.xyz);
            let behind=perspective_projection() && projection_w(v)<CLEAR_NEAR;
            let age=parcel.w;
            let screen_scale=clamp(min(p.scene.y,p.scene.z)/720.0,0.6,1.4);
"#,
    );
    replace(
        &mut shader,
        r#"                out.pos=vec4<f32>(2.0,2.0,2.0,1.0);
            }
            out.uv=uv;out.freshness=emission.w*density*p.appearance.z;out.depth=age;out.spot=0.0;out.kind=5u;out.radius=width;out.camera_z=v.z;
            return out;
        }
"#,
        r#"                out.pos=vec4<f32>(2.0,2.0,2.0,1.0);
            }
            out.uv=uv;out.freshness=emission.w*density*p.appearance.z;out.depth=age;out.spot=0.0;out.kind=5u;out.radius=width;out.camera_z=projection_w(v);
            return out;
        }
"#,
    );
    replace(
        &mut shader,
        r#"        let trail=p.geometry.w==8.0;
        let size=(1.8+2.3*sqrt(particle.w))*p.appearance.x*select(1.0,1.08,trail);
        if particle.w<=0.0 || p.vertical.w>0.5 || (p.camera.z>1.5 && v.z<CLEAR_NEAR) {
            out.pos=vec4<f32>(2.0,2.0,2.0,1.0);
        } else {
"#,
        r#"        let trail=p.geometry.w==8.0;
        let size=(1.8+2.3*sqrt(particle.w))*p.appearance.x*select(1.0,1.08,trail);
        if particle.w<=0.0 || p.vertical.w>0.5 || (perspective_projection() && projection_w(v)<CLEAR_NEAR) {
            out.pos=vec4<f32>(2.0,2.0,2.0,1.0);
        } else {
"#,
    );
    replace(
        &mut shader,
        r#"            spark_tint=smoothstep(0.56,1.0,energy);
        }
        out.uv=uv;out.freshness=particle.w*p.appearance.z;out.depth=v.z;out.spot=spark_tint;out.kind=4u;out.radius=0.0;out.camera_z=v.z;
        return out;
    }
"#,
        r#"            spark_tint=smoothstep(0.56,1.0,energy);
        }
        out.uv=uv;out.freshness=particle.w*p.appearance.z;out.depth=v.z;out.spot=spark_tint;out.kind=4u;out.radius=0.0;out.camera_z=projection_w(v);
        return out;
    }
"#,
    );
    replace(
        &mut shader,
        r#"    var va=camera(a);var vb=camera(b);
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
"#,
        r#"    var va=camera(a);var vb=camera(b);
    var clipped=false;
    if perspective_projection() {
        // Clip the world-space line before any division or ribbon expansion.
        // A behind-eye point must not generate a huge projected tangent.
        if projection_w(va)<=CLEAR_NEAR && projection_w(vb)<=CLEAR_NEAR {
            out.pos=vec4<f32>(2.0,2.0,2.0,1.0);
            out.uv=vec2<f32>(0.0);out.freshness=-1.0;out.depth=0.0;out.spot=0.0;out.kind=kind;out.radius=0.0;out.camera_z=0.0;
            return out;
        }
        if projection_w(va)<CLEAR_NEAR {
            let t=clamp((CLEAR_NEAR-projection_w(va))/(projection_w(vb)-projection_w(va)),0.0,1.0);
            a=mix(a,b,t);va=mix(va,vb,t);q0=mix(q0,q1,t);clipped=true;
        }
        if projection_w(vb)<CLEAR_NEAR {
            let t=clamp((CLEAR_NEAR-projection_w(va))/(projection_w(vb)-projection_w(va)),0.0,1.0);
            b=mix(a,b,t);vb=mix(va,vb,t);q1=mix(q0,q1,t);clipped=true;
        }
"#,
    );
    replace(
        &mut shader,
        r#"    let after=camera(sample_at(knots+1));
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
"#,
        r#"    let after=camera(sample_at(knots+1));
    var chord=(vb-va).xy;
    if perspective_projection() {chord=vb.xy/projection_w(vb)-va.xy/projection_w(va);}
    var t=chord;
    var bevel=1.0;
    let shared_endpoint=!(seg==0u && endpoint==0.0) && !(seg==segments && endpoint==1.0) && !clipped;
    if shared_endpoint && (!perspective_projection() || (projection_w(before)>=CLEAR_NEAR && projection_w(after)>=CLEAR_NEAR)) {
        var incoming=v.xy-before.xy;
        var outgoing=after.xy-v.xy;
        if perspective_projection() {
            incoming=v.xy/projection_w(v)-before.xy/projection_w(before);
            outgoing=after.xy/projection_w(after)-v.xy/projection_w(v);
        }
        let il=length(incoming);
"#,
    );
    replace(
        &mut shader,
        r#"    }
    out.uv=vec2<f32>(side,reflected_key);out.freshness=freshness;
    out.depth=direction(point).z;out.spot=q;out.kind=kind;out.radius=radius;out.camera_z=v.z;
    return out;
}
"#,
        r#"    }
    out.uv=vec2<f32>(side,reflected_key);out.freshness=freshness;
    out.depth=direction(point).z;out.spot=q;out.kind=kind;out.radius=radius;out.camera_z=projection_w(v);
    return out;
}
"#,
    );
    replace(
        &mut shader,
        r#"    // close zoom, especially in the dark reflector bands; the nucleus and
    // older cull envelope are unaffected (lift = 1 for fade <= .10).
    let close=select(0.0,smoothstep(1.0,12.0,p.scene.w),p.camera.z>0.5);
    let lift=1.0+close*smoothstep(0.10,0.65,fade)*(1.0-0.44*key)*select(0.90,1.28,chrome);
    let gain=fade*near_visibility*clamp(0.90+0.10*v.depth,0.65,1.05)*lift;
"#,
        r#"    // close zoom, especially in the dark reflector bands; the nucleus and
    // older cull envelope are unaffected (lift = 1 for fade <= .10).
    let track=select(select(0.0,1.0,p.camera.z>0.5),p.transition.z,in_transition());
    let close=track*smoothstep(1.0,12.0,p.scene.w);
    let lift=1.0+close*smoothstep(0.10,0.65,fade)*(1.0-0.44*key)*select(0.90,1.28,chrome);
    let gain=fade*near_visibility*clamp(0.90+0.10*v.depth,0.65,1.05)*lift;
"#,
    );
    replace(
        &mut shader,
        r#"        let d=dot(v.uv,v.uv);
        let ink=mix(p.tint.xyz,vec3<f32>(1.0,0.96,0.88),0.48*(1.0-v.depth));
        let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),p.camera.z>1.5);
        // Overlapping low-energy Gaussian parcels form a widening smoke-like
        // wake. The brighter young part gives way to diffuse, cooler old dust.
"#,
        r#"        let d=dot(v.uv,v.uv);
        let ink=mix(p.tint.xyz,vec3<f32>(1.0,0.96,0.88),0.48*(1.0-v.depth));
        let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),perspective_projection());
        // Overlapping low-energy Gaussian parcels form a widening smoke-like
        // wake. The brighter young part gives way to diffuse, cooler old dust.
"#,
    );
    replace(
        &mut shader,
        r#"        let d=dot(v.uv,v.uv);
        let ink=mix(p.tint.xyz,vec3<f32>(1.0,0.96,0.85),0.46);
        let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),p.camera.z>1.5);
        let light=(0.62*exp(-d*5.2)+0.15*exp(-d*2.7))*v.freshness*near_visibility;
        if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
"#,
        r#"        let d=dot(v.uv,v.uv);
        let ink=mix(p.tint.xyz,vec3<f32>(1.0,0.96,0.85),0.46);
        let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),perspective_projection());
        let light=(0.62*exp(-d*5.2)+0.15*exp(-d*2.7))*v.freshness*near_visibility;
        if p.geometry.w>=7.0 && p.geometry.w<=8.0 {
"#,
    );
    replace(
        &mut shader,
        r#"    // Hide the cut behind a continuous attenuation band, not by deleting
    // an entire strand. The head at z=1.3 stays fully visible.
    let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),p.camera.z>1.5);
    if near_visibility<0.002{discard;}
    if p.geometry.w==10.0 || p.geometry.w==11.0 {
"#,
        r#"    // Hide the cut behind a continuous attenuation band, not by deleting
    // an entire strand. The head at z=1.3 stays fully visible.
    let near_visibility=select(1.0,smoothstep(CLEAR_NEAR,FADE_NEAR,v.camera_z),perspective_projection());
    if near_visibility<0.002{discard;}
    if p.geometry.w==10.0 || p.geometry.w==11.0 {
"#,
    );
    shader
}

fn replace(shader: &mut String, before: &str, after: &str) {
    let start = shader.find(before).expect("transition shader anchor");
    let end = start + before.len();
    assert!(
        !shader[end..].contains(before),
        "ambiguous transition shader anchor"
    );
    shader.replace_range(start..end, after);
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_transition_shader_is_identical_for_lf_and_crlf_checkouts() {
        let lf = include_str!("trefoil.wgsl").replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        let generated = source_from(&lf);
        assert!(
            generated.as_bytes() == source_from(&crlf).as_bytes(),
            "a Windows CRLF checkout must generate the exact same transition shader"
        );
        assert!(
            generated.as_bytes() == source().as_bytes(),
            "the native entry point must agree with either checkout"
        );
    }

    #[test]
    #[should_panic(expected = "transition shader anchor")]
    fn genuinely_missing_anchor_still_fails_strictly() {
        source_from("// structurally incompatible shader");
    }
}
