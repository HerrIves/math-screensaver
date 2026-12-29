function expression(s,variable=true){
 if(typeof s!=='string'||s.length>120)throw Error('Use up to 120 characters.')
 const tokens=s.toLowerCase().replaceAll('π','pi').replaceAll('−','-').match(/\d+(?:\.\d+)?|[a-z]+|[^\s]/g)||[]
 let i=0
 function read(min=0){
  const k=tokens[i++]
  let f
  if(k==='t'&&variable)f=t=>t
  else if(k==='pi')f=()=>Math.PI
  else if(/^[0-9]/.test(k))f=()=>Number(k)
  else if(k==='-'){const a=read(3);f=t=>-a(t)}
  else if(k==='('||['sin','cos','abs','sqrt'].includes(k)){
   if(k!=='('&&tokens[i++]!=='(')throw Error('Expected (')
   const a=read()
   if(tokens[i++]!==')')throw Error('Expected )')
   f=k==='('?a:t=>Math[k](a(t))
  }else throw Error('Use t, pi, sin, cos, abs, sqrt and arithmetic.')
  while(i<tokens.length){
   const op=tokens[i],p=['+','-'].includes(op)?1:['*','/'].includes(op)?2:op==='^'?3:-1
   if(p<min)break
   i++
   const a=f,b=read(p+(p===3?0:1))
   f=t=>op==='+'?a(t)+b(t):op==='-'?a(t)-b(t):op==='*'?a(t)*b(t):op==='/'?a(t)/b(t):a(t)**b(t)
  }
  return f
 }
 const result=read()
 if(i!==tokens.length)throw Error('Check operators. Use * for multiplication.')
 return result
}
function compile(d){
 if(typeof d.name!=='string'||!d.name.trim()||d.name.length>42)throw Error('Enter a name (1–42 characters).')
 const a=expression(d.from,false)(),b=expression(d.to,false)()
 if(!(b>a&&a>=-10000&&b<=10000))throw Error('Check the parameter range.')
 const fn=[d.x,d.y,d.z].map(s=>expression(s))
 const pts=Array.from({length:721},(_,i)=>fn.map(f=>f(a+(b-a)*i/720)))
 const mid=[0,1,2].map(k=>{
  const v=pts.map(p=>p[k])
  if(!v.every(x=>Number.isFinite(x)&&Math.abs(x)<1e6))throw Error('Invalid value on this interval.')
  return (Math.min(...v)+Math.max(...v))/2
 })
 const size=Math.max(...pts.map(p=>Math.hypot(...p.map((v,k)=>v-mid[k]))))
 if(size<1e-8)throw Error('The curve must move.')
 return pts.map(p=>p.map((v,k)=>(v-mid[k])*2.86/size))
}
if(typeof module!=='undefined')module.exports=compile
