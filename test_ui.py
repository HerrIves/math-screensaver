from playwright.sync_api import sync_playwright
from pathlib import Path
import os
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.getenv('CHROME','/tmp/chromium'),args=['--disable-accelerated-2d-canvas','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=b.new_page(viewport={'width':1440,'height':850})
 page.set_default_timeout(15000)
 errors=[]
 page.on('pageerror',lambda e:errors.append(str(e)))
 page.goto(Path('preview.html').resolve().as_uri()+'#collection')
 assert not errors,errors
 page.evaluate('cancelAnimationFrame(pending)')
 assert page.evaluate('!!paint3D && center.getContext("webgl2").getError()===0'), errors
 page.screenshot(path='/tmp/editor.png')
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
 page.keyboard.press('Escape')
 page.wait_for_selector('text=Restart')
 assert not errors,errors
 print('PASS')
