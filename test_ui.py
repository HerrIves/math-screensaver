from playwright.sync_api import sync_playwright
from pathlib import Path
import os,tempfile
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.getenv('CHROME') or None,args=['--disable-accelerated-2d-canvas','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=b.new_page(viewport={'width':1440,'height':850})
 page.set_default_timeout(15000)
 errors=[]
 page.on('pageerror',lambda e:errors.append(str(e)))
 page.goto(Path('preview.html').resolve().as_uri()+'#collection')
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
 page.keyboard.press('f')
 assert page.get_attribute('#follow','aria-pressed')=='true'
 assert page.evaluate('follow===1 && zoom===maxZoom')
 assert page.eval_on_selector('main','e=>{let r=e.getBoundingClientRect();return r.x===0&&r.y===0&&r.width===innerWidth&&r.height===innerHeight}')
 page.keyboard.press('f')
 assert page.evaluate('follow===2 && active===iso && zoom===3 && chasePos(track(phase),chaseBasis())[2]>1')
 assert page.evaluate('center.getContext("webgl2").getError()===0')
 page.keyboard.press('f')
 assert page.evaluate('follow===0 && zoom===orbitZoom')
 assert page.evaluate('trailProfile(0)===0 && trailProfile(1)===1 && trailProfile(.5)<.5')
 page.keyboard.press('Escape')
 page.wait_for_selector('text=Restart')
 # The chosen curve survives a restart; an unusable stored value falls back to the first curve.
 url=Path('preview.html').resolve().as_uri()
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
 # Full-screen saver mode: the collection and its download link stay unreachable.
 start('#saver')
 page.click('article')
 page.evaluate("document.querySelector('article').dispatchEvent(new KeyboardEvent('keydown',{key:'Enter'}))")
 assert page.evaluate('panel.hidden'),'editor opened in saver mode'
 assert page.evaluate("document.querySelector('article').tabIndex")==-1
 page.keyboard.press('f')
 assert page.get_attribute('#follow','aria-pressed')=='true'
 start()
 page.click('article')
 assert not page.evaluate('panel.hidden'),'editor must open in the browser'
 assert not errors,errors
 print('PASS')
