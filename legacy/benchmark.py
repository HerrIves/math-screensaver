from playwright.sync_api import sync_playwright
from pathlib import Path
import os,time,psutil,json
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.getenv('CHROME','/tmp/chromium'),args=['--disable-accelerated-2d-canvas','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=b.new_page(viewport={'width':1280,'height':720})
 page.goto(Path(__file__).resolve().with_name('preview.html').as_uri())
 page.wait_for_timeout(500)
 page.evaluate("window.framesDrawn=0;const paint=paint3D;paint3D=(...args)=>{paint(...args);framesDrawn++}")
 def stats():
  processes=[p for p in psutil.Process().children(recursive=True) if 'chromium' in p.name()]
  return sum(sum(p.cpu_times()[:2]) for p in processes),sum(p.memory_info().rss for p in processes)//1048576
 for mode in ['orbit','follow','paused']:
  if mode=='follow':page.keyboard.press('f')
  if mode=='paused':page.evaluate('cancelAnimationFrame(pending)');page.wait_for_timeout(2000)
  t=time.monotonic();cpu,_=stats();f=page.evaluate('framesDrawn')
  page.wait_for_timeout(3000)
  n=page.evaluate('framesDrawn')-f
  end,rss=stats();dt=time.monotonic()-t
  print(page.evaluate('frameInterval'),mode,round(n/dt,1),round((end-cpu)/dt*100),rss)
  if mode=='orbit':
   page.evaluate('cancelAnimationFrame(pending);phase=165;yaw=0;render()')
   page.screenshot(path='/tmp/scene.png')
   page.evaluate('pending=0;schedule()')
