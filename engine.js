// Orthographic 3D ribbon renderer. Upload a short lookahead so orbit and
// tracking change only uniforms until the next block of path samples.
function makeEngine(canvas){
 const g=canvas.getContext('webgl2',{alpha:false,antialias:false,powerPreference:'low-power'})
 if(!g)return null
 const ext=g.getExtension('WEBGL_debug_renderer_info')
 const software=ext&&/swiftshader|llvmpipe|software/i.test(g.getParameter(ext.UNMASKED_RENDERER_WEBGL))
 const stride=software?3:1
 if(software)frameInterval=50
 const program=g.createProgram()
 function shader(type,source){
  const sh=g.createShader(type)
  g.shaderSource(sh,source);g.compileShader(sh)
  if(!g.getShaderParameter(sh,g.COMPILE_STATUS))throw Error(g.getShaderInfoLog(sh))
  g.attachShader(program,sh);g.deleteShader(sh)
 }
 shader(g.VERTEX_SHADER,`#version 300 es
 layout(location=0) in vec3 location3;
 layout(location=1) in vec3 tangent;
 layout(location=2) in float stamp;
 uniform vec3 target,head;
 uniform vec3 chaseRight,chaseUp,chaseForward,chaseEye;
 uniform bool chase;
 uniform vec2 angle,scale,pixel;
 uniform float time,span;
 uniform int mode,pass;
 out float side,age,depth,spot;
 vec3 camera(vec3 p){
  if(chase)return vec3(dot(p,chaseRight),dot(p,chaseUp),dot(p,chaseForward));
  if(mode==0)p=vec3(p.x,-p.y,-p.z);
  if(mode==2)p=vec3(p.x,p.z,-p.y);
  if(mode==3)p=p.yzx;
  vec2 a=cos(angle),b=sin(angle);
  p.xz=mat2(a.x,-b.x,b.x,a.x)*p.xz;
  p.yz=mat2(a.y,b.y,-b.y,a.y)*p.yz;
  return p;
 }
 void main(){
  age=(time-stamp)/span;
  spot=stamp;
  vec3 p=camera((pass==2?head:location3)-(chase?chaseEye:target));
  vec2 d=camera(tangent).xy;
  vec2 n=vec2(-d.y,d.x)/max(.000001,length(d));
  side=float(gl_VertexID%2)*2.-1.;
  depth=camera(location3).z;
  float width=(pass==0?1.2:(pass==1?7.:17.))*pow(clamp(1.-age,0.,1.),1.5);
  vec2 offset=pass==2?vec2(0.):n*side*pixel*width;
  if(chase){float z=p.z;gl_Position=vec4(p.xy*scale+offset*z,z-0.3,z);}
  else gl_Position=vec4(p.xy*scale+offset,-p.z*.12,1.);
  gl_PointSize=38.;
 }`)
 shader(g.FRAGMENT_SHADER,`#version 300 es
 precision highp float;
 precision highp int;
 uniform int pass,garland;
 uniform bool open;
 uniform float base,clock;
 uniform vec3 tint;
 in float side,age,depth,spot;
 out vec4 result;
 // Green wire with a bulb every 12 samples. Bulbs keep their place on the curve
 // while their hue drifts (20 s) and their light breathes (4 s).
 vec3 lights(){
  float u=mod(spot+base,1440.);
  float s=(open?min(u,1440.-u):mod(u,720.))/12.;
  float i=mod(floor(s),60.),d=fract(s)-.5;
  float hue=fract(i*.618+clock/20.);
  vec3 bulb=clamp(abs(mod(hue*6.+vec3(0.,4.,2.),6.)-3.)-1.,0.,1.);
  float light=.6+.4*sin(clock*1.5707963+i*2.4);
  return mix(vec3(.03,.42,.12),bulb*light*2.4,exp(-d*d*26.));
 }
 void main(){
  if(pass==2){
   float d=length(gl_PointCoord-.5)*2.;
   float light=.25*exp(-5.*d*d)+.72*exp(-64.*d*d);
   result=vec4(tint*light+vec3(.18)*exp(-160.*d*d),1.);
   return;
  }
  if(age<0.||age>=1.)discard;
  float fade=pow(1.-age,1.5);
  float nearLight=clamp(.65+.26*depth,.14,1.1);
  float v=fade*nearLight*(1.15+.28*cos(age*264.))+.55*exp(-age*420.);
  float strength=pass==0?1.7*exp(-side*side*2.7):(pass==1?.25:.065)*exp(-side*side*4.);
  result=vec4((garland==1?lights():tint)*strength*v,1.);
 }`)
 g.linkProgram(program)
 if(!g.getProgramParameter(program,g.LINK_STATUS))throw Error(g.getProgramInfoLog(program))
 g.useProgram(program)
 const u=Object.fromEntries(['target','head','chaseRight','chaseUp','chaseForward','chaseEye','chase','angle','scale','pixel','time','span','mode','pass','tint','garland','open','base','clock'].map(k=>[k,g.getUniformLocation(program,k)]))
 const buffer=g.createBuffer(),extra=360,data=new Float32Array(((historySize+extra)/stride+1)*14)
 g.bindBuffer(g.ARRAY_BUFFER,buffer)
 g.bufferData(g.ARRAY_BUFFER,data.byteLength,g.DYNAMIC_DRAW)
 for(const i of [0,1,2]){
  g.enableVertexAttribArray(i)
  g.vertexAttribPointer(i,i===2?1:3,g.FLOAT,false,28,i*12)
 }
 let origin=-Infinity,source=null
 function upload(){
  source=points;origin=Math.floor(phase)
  let j=0,prev=track(origin-historySize-1),p=track(origin-historySize)
  for(let t=-historySize;t<=extra;t+=stride){
   const next=track(origin+t+stride)
   for(let v=0;v<2;v++){
    for(let k=0;k<3;k++)data[j++]=p[k]
    for(let k=0;k<3;k++)data[j++]=next[k]-prev[k]
    data[j++]=t
   }
   prev=p;p=next
  }
  g.bufferSubData(g.ARRAY_BUFFER,0,data,0,j)
 }
 return function paint(w,h,ratio){
  if(g.isContextLost())return
  if(points!==source||phase-origin>=extra||phase<origin)upload()
  const t=phase-origin,head=track(phase),scale=zoom*Math.min(w,h)/3.65
  g.viewport(0,0,w,h);g.depthMask(true);g.clear(g.COLOR_BUFFER_BIT|g.DEPTH_BUFFER_BIT)
  g.uniform3fv(u.head,head);g.uniform3fv(u.target,follow===1?head:[0,0,0])
  g.uniform1i(u.chase,follow===2?1:0)
  if(follow===2){const b=chaseBasis();g.uniform3fv(u.chaseRight,b.right);g.uniform3fv(u.chaseUp,b.vertical);g.uniform3fv(u.chaseForward,b.forward);g.uniform3fv(u.chaseEye,b.eye)}
  g.uniform2f(u.angle,yaw,pitch);g.uniform2f(u.scale,scale/w,scale/h)
  g.uniform2f(u.pixel,2*ratio/w,2*ratio/h)
  g.uniform1f(u.time,t);g.uniform1f(u.span,historySize)
  g.uniform1i(u.mode,names.indexOf(active)+1)
  g.uniform3fv(u.tint,color.length===7?color.slice(1).match(/../g).map(s=>parseInt(s,16)/255):[1,.7,.2])
  g.uniform1i(u.garland,color==='garland'?1:0);g.uniform1i(u.open,pathOpen?1:0)
  g.uniform1f(u.base,((origin%1440)+1440)%1440);g.uniform1f(u.clock,phase/36%20)
  g.enable(g.DEPTH_TEST);g.depthFunc(g.LEQUAL);g.disable(g.BLEND)
  const start=Math.floor(t/stride)*2,count=(historySize/stride+2)*2
  g.uniform1i(u.pass,0);g.drawArrays(g.TRIANGLE_STRIP,start,count)
  g.enable(g.BLEND);g.blendFunc(g.ONE,g.ONE);g.depthMask(false)
  g.uniform1i(u.pass,1);g.drawArrays(g.TRIANGLE_STRIP,start,count)
  if(!software){g.uniform1i(u.pass,3);g.drawArrays(g.TRIANGLE_STRIP,start,count)}
  g.disable(g.DEPTH_TEST);g.uniform1i(u.pass,2);g.drawArrays(g.POINTS,0,1)
 }
}
let paint3D=makeEngine(center)
center.addEventListener('webglcontextlost',e=>e.preventDefault())
center.addEventListener('webglcontextrestored',()=>{paint3D=makeEngine(center);render()})
