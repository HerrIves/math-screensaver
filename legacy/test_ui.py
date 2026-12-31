from playwright.sync_api import sync_playwright
from pathlib import Path
import os,tempfile,json
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.getenv('CHROME') or None,args=['--disable-accelerated-2d-canvas','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=b.new_page(viewport={'width':1440,'height':850})
 page.set_default_timeout(15000)
 errors=[]
 page.on('pageerror',lambda e:errors.append(str(e)))
 page.goto(Path(__file__).resolve().with_name('preview.html').as_uri()+'#collection')
 assert not errors,errors
 page.evaluate('cancelAnimationFrame(pending)')
 assert page.evaluate('!!paint3D && center.getContext("webgl2").getError()===0'), errors
 page.screenshot(path=str(Path(tempfile.gettempdir())/'editor.png'))
 assert page.eval_on_selector('#cards','e=>e.scrollHeight>e.clientHeight')
 page.fill('#search','liss')
 page.click('#cards button')
 page.fill('[name=name]','My curve')
 page.fill('[name=x]','oops()')
 assert page.inner_text('#message')
 page.fill('[name=x]','sin(4*t)')
 page.click('#save')
 page.reload()
 page.fill('#search','My curve')
 page.click('#cards button')
 assert page.input_value('[name=x]')=='sin(4*t)'
 page.click('#share')
 assert 'My curve' in page.inner_text('#export pre')
 page.click('#close')
 for i in [0,1,2,2]:page.locator('aside button').nth(i).click()
 page.keyboard.press('g')
 assert page.get_attribute('#follow','aria-pressed')=='true'
 assert page.evaluate('follow===1 && zoom===maxZoom')
 # Drive frame clock deterministically: follow must not rotate automatically, orbit must.
 page.evaluate('cancelAnimationFrame(pending);last=0;yaw=.35;pitch=.21;frame(100);cancelAnimationFrame(pending)')
 assert page.evaluate('yaw===.35 && pitch===.21 && phase>165')
 assert page.eval_on_selector('main','e=>{let r=e.getBoundingClientRect();return r.x===0&&r.y===0&&r.width===innerWidth&&r.height===innerHeight}')
 page.keyboard.press('g')
 assert page.evaluate('follow===2 && active===iso && zoom===3 && chasePos(track(phase),chaseBasis())[2]>1')
 assert page.evaluate('center.getContext("webgl2").getError()===0')
 page.keyboard.press('g')
 assert page.evaluate('follow===0 && zoom===orbitZoom')
 page.evaluate('active=iso;last=0;frame(100);cancelAnimationFrame(pending)')
 assert page.evaluate('yaw>.35 && pitch===.21')
 assert page.evaluate('trailProfile(0)===0 && trailProfile(1)===1 && trailProfile(.5)<.5')
 page.keyboard.press('Escape')
 page.wait_for_selector('text=Restart')
 # Test the pure camera across all built-in curves without the render loop.
 page.evaluate("""() => {
  const saved={points,phase,follow,chaseState};follow=2;
  for(const d of library){
   points=compile(d);chaseState=null;let prev=null;
   for(let q=695;q<=1470;q+=2){
    phase=q;const b=chaseBasis();
    if(![...b.right,...b.vertical,...b.forward,...b.eye].every(Number.isFinite))throw Error(d.name+' nonfinite');
    for(const v of [b.right,b.vertical,b.forward])if(Math.abs(Math.hypot(...v)-1)>1e-7)throw Error(d.name+' norm');
    if(Math.max(Math.abs(dot3(b.right,b.forward)),Math.abs(dot3(b.vertical,b.forward)),Math.abs(dot3(b.right,b.vertical)))>1e-7)throw Error(d.name+' axes');
    if(prev&&[b.right,b.vertical,b.forward].some((v,i)=>dot3(v,prev[i])<Math.cos(.071)))throw Error(d.name+' camera jump at '+q);
    if(Math.abs(chasePos(track(phase),b)[2]-1.3)>1e-7)throw Error(d.name+' lost point');
    prev=[b.right,b.vertical,b.forward];
   }
  }
  points=compile(library[0]);const steps=[];
  for(let q=0;q<720;q++){const a=basePoint(q),b=basePoint(q+1);steps.push(Math.hypot(...a.map((v,i)=>v-b[i])))}
  if(Math.min(...steps)<Math.max(...steps)*.98)throw Error('uneven arc-length sampling');
  ({points,phase,follow,chaseState}=saved);
 }""")
 # The chosen curve survives a restart; an unusable stored value falls back to the first curve.
 url=Path(__file__).resolve().with_name('preview.html').as_uri()
 def start(suffix=''):
  page.goto('about:blank');page.goto(url+suffix)
  return page.evaluate('selected.name')
 start('#collection')
 page.fill('#search','wave')
 page.click('#cards button')
 assert start()=='Wave','choice was not restored'
 for bad in ['{','null','42','{"name":"Gone","x":"t","y":"t","z":"t","from":"0","to":"1"}']:
  page.evaluate('v=>localStorage.setItem("selected",v)',bad)
  assert start()=='Trefoil',bad
 page.evaluate('localStorage.removeItem("selected")')
 assert start()=='Trefoil'
 # The native fullscreen and settings-preview entry point is the ordinary scene.
 # Garland: animated colors on the main view, remembered like the curve.
 # Main colour channel per bright pixel now and 5 s later: a fixed colour never switches channel.
 def lights():
  return page.evaluate('''()=>{
   const dominant=()=>{render();const g=center.getContext('webgl2'),w=center.width,h=center.height,a=new Uint8Array(w*h*4),r=[]
    g.readPixels(0,0,w,h,g.RGBA,g.UNSIGNED_BYTE,a)
    for(let i=0;i<a.length;i+=4){const p=[a[i],a[i+1],a[i+2]],m=Math.max(...p);r.push(m>90&&m-Math.min(...p)>50?p.indexOf(m):-1)}
    return r}
   const a=dominant();phase+=180;const b=dominant()
   return {channels:[0,1,2].map(k=>a.filter(v=>v===k).length),switched:a.filter((v,i)=>v>=0&&b[i]>=0&&v!==b[i]).length}}''')
 start('#saver')
 page.evaluate('cancelAnimationFrame(pending);pending=1')
 assert lights()['switched']==0
 for curve in ['christmas','trefoil']:
  start('#collection')
  page.fill('#search',curve);page.click('#cards button');page.click('#close')
  page.click('[aria-label=Palette]');page.click('[aria-label=Garland]')
  start('#saver')
  page.evaluate('cancelAnimationFrame(pending);pending=1')
  assert page.evaluate('color')=='garland','color was not restored'
  assert page.evaluate('''()=>{const g=center.getContext('webgl2'),p=g.getParameter(g.CURRENT_PROGRAM),t=Array.from(g.getUniform(p,g.getUniformLocation(p,'tint')));return t.every(Number.isFinite)&&t[1]>t[0]&&t[1]>t[2]}'''),'garland head must have finite green tint'
  seen=lights()
  assert min(seen['channels'])>50 and seen['switched']>200,seen
 page.evaluate('localStorage.setItem("color","red;")')
 start()
 assert page.evaluate('color')=='#ffb535'
 page.evaluate('localStorage.removeItem("selected")')
 # Also allow older #saver links: a hash must not restrict specified functionality.
 for suffix in ['', '#saver']:
  start(suffix)
  page.focus('#collection-toggle')
  page.keyboard.press('Enter')
  assert page.get_attribute('#collection-toggle','aria-expanded')=='true'
  assert not page.evaluate('panel.hidden'),'collection must open from fullscreen scene'
  assert page.is_visible('#donate')
  if not page.evaluate('donationUrl'):
   assert page.is_disabled('#donate')
  else:
   page.evaluate("window.open=(...args)=>{window.donationPopup=args}")
   page.click('#donate')
   assert page.evaluate('donationPopup[0]===donationUrl && donationPopup[1]==="_blank"')
   page.evaluate("window.chrome=window.chrome||{};window.chrome.webview={postMessage:message=>{window.donationMessage=message}}")
   page.click('#donate')
   assert page.evaluate('donationMessage.action==="donate" && donationMessage.url===donationUrl')
   page.evaluate("delete window.chrome.webview")
  page.fill('#search','wave')
  page.click('#cards button')
  page.fill('[name=name]','Fullscreen curve '+suffix)
  page.fill('[name=x]','sin(3*t)')
  page.click('#save')
  page.click('#share')
  assert 'Fullscreen curve' in page.inner_text('#export pre')
  with page.expect_download() as downloaded:
   page.click('#export a')
  download=downloaded.value
  assert download.suggested_filename=='curve.json'
  assert json.loads(Path(download.path()).read_text(encoding='utf8'))['x']=='sin(3*t)'
  page.click('#close')
  assert page.evaluate('panel.hidden')
  assert page.locator('#collection-toggle').evaluate('e=>e===document.activeElement')
  page.click('article')
  assert not page.evaluate('panel.hidden')
  page.click('#close')
  page.keyboard.press('g')
  assert page.get_attribute('#follow','aria-pressed')=='true'
  page.keyboard.press('Escape')
  page.wait_for_selector('text=Restart')
 assert not errors,errors
 # Independently force the Canvas 2D fallback without requiring a GPU.
 flat=b.new_page(viewport={'width':720,'height':450})
 flat_errors=[]
 flat.on('pageerror',lambda e:flat_errors.append(str(e)))
 flat.add_init_script("""const orig=HTMLCanvasElement.prototype.getContext;HTMLCanvasElement.prototype.getContext=function(type,...args){return type==='webgl2'?null:orig.call(this,type,...args)}""")
 flat.goto(url+'#collection')
 flat.fill('#search','christmas');flat.click('#cards button');flat.click('#close')
 flat.click('[aria-label=Palette]');flat.click('[aria-label=Garland]')
 flat.evaluate('cancelAnimationFrame(pending);pending=1')
 assert flat.evaluate('paint3D===null && color==="garland"')
 canvas_seen=flat.evaluate('''()=>{
  const bright=()=>{render();const a=center.getContext('2d').getImageData(0,0,center.width,center.height).data,r=[]
   for(let i=0;i<a.length;i+=4){const p=[a[i],a[i+1],a[i+2]],m=Math.max(...p);r.push(m>80&&m-Math.min(...p)>45?p.indexOf(m):-1)}
   return r}
  const a=bright();phase+=180;const c=bright()
  return {channels:[0,1,2].map(k=>a.filter(v=>v===k).length),switched:a.filter((v,i)=>v>=0&&c[i]>=0&&v!==c[i]).length}
 }''')
 assert min(canvas_seen['channels'])>10 and canvas_seen['switched']>10,canvas_seen
 assert not flat_errors,flat_errors
 flat.close()
 print('PASS')
