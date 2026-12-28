import os,subprocess,time,pathlib,re,json,signal
root=pathlib.Path.cwd();evidence=root/'evidence'
evidence.mkdir(exist_ok=True)
def cmd(*args):return subprocess.check_output(args,text=True).strip()
def rows(log):
 if not log.exists():return []
 result=[]
 for l in log.read_text().splitlines():
  f=l.split()
  if len(f)==11 and f[0]=='PRESENT':
   result.append(dict(frames=int(f[1]),wall=float(f[2]),phase=f[3],yaw=f[4],pitch=f[5],zoom=f[6],mode=f[7],auto=f[8]=='true',paused=f[9]=='true',scene=f[10]))
 return result
def wait(log,pred,after=0,timeout=25):
 end=time.monotonic()+timeout
 while time.monotonic()<end:
  for row in rows(log):
   if row['frames']>after and pred(row):return row
  time.sleep(.05)
 raise AssertionError(('timeout',rows(log)[-4:]))
def cpu(pid):
 t=pathlib.Path(f'/proc/{pid}/stat').read_text().rsplit(')',1)[1].split()
 return (int(t[11])+int(t[12]))/os.sysconf('SC_CLK_TCK')
def run(name,diagnostic=False):
 label=name+('-diag' if diagnostic else '')
 log=evidence/f'{label}-trace.log';profile=root/f'{label}-profile';profile.mkdir(exist_ok=True);(profile/'tour-seen').touch()
 env=dict(os.environ,R106_TRACE=str(log));
 if diagnostic:env['R106_DIAGNOSTICS']='1'
 output=open(evidence/f'{label}-native.log','w')
 p=subprocess.Popen([str(root/f'{name}-bin'),'--window','--profile',str(profile),'--curve','Trefoil','--garland'],env=env,stdout=output,stderr=output)
 try:
  wait(log,lambda x:True,timeout=30)
  win=cmd('xdotool','search','--onlyvisible','--pid',str(p.pid)).splitlines()[-1]
  geo=dict(l.split('=',1) for l in cmd('xdotool','getwindowgeometry','--shell',win).splitlines() if '=' in l)
  w,h=int(geo['WIDTH']),int(geo['HEIGHT'])
  x=round(w*.04+27);lower=round(min(.95*h+13,h-15));track=round(max(15,min(.87*h+15,lower-60)))
  cmd('xdotool','windowfocus',win)
  def move(y):cmd('xdotool','mousemove','--window',win,str(x+4),str(y));time.sleep(.12);cmd('xdotool','mousemove','--window',win,str(x),str(y));time.sleep(.3)
  def click(y):move(y);cmd('xdotool','click','1')
  def capture(tag):subprocess.run(['import','-window',win,str(evidence/f'{label}-{tag}.png')],check=True)
  if diagnostic:
   fade=round((track+lower)/2);click(fade);time.sleep(.4);click(fade);time.sleep(.4)
   capture('diagnostics-always')
  time.sleep(4)
  before=rows(log)[-1];c0=cpu(p.pid);t0=time.monotonic();time.sleep(8);c1=cpu(p.pid);t1=time.monotonic();after=rows(log)[-1]
  result={'active_cpu_seconds':c1-c0,'active_wall_seconds':t1-t0,'active_frames':after['frames']-before['frames']}
  move(track);capture('active')
  if name=='base':return result
  n=rows(log)[-1]['frames'];cmd('xdotool','keydown','space')
  frozen=wait(log,lambda r:r['paused'],n);time.sleep(1.2);cmd('xdotool','keyup','space')
  assert all(r['paused'] for r in rows(log) if r['frames']>=frozen['frames']), 'held Space toggled more than once'
  capture('pause')
  time.sleep(4) # allow Auto Fade to complete before idle sample
  before=rows(log)[-1];c0=cpu(p.pid);t0=time.monotonic();time.sleep(8);c1=cpu(p.pid);t1=time.monotonic()
  after=rows(log)[-1]
  result.update(paused_cpu_seconds=c1-c0,paused_wall_seconds=t1-t0,paused_idle_frames=after['frames']-before['frames'])
  assert result['paused_idle_frames']<=(14 if diagnostic else 4),result
  assert result['paused_cpu_seconds']<result['active_cpu_seconds'],result
  move(track)
  awake=wait(log,lambda r:r['paused'],after['frames']);capture('pause-awake')
  for key in ['phase','yaw','pitch','zoom','mode','auto','scene']:
   assert frozen[key]==awake[key],(key,frozen,awake)
  cmd('xdotool','key','space');resumed=wait(log,lambda r:not r['paused'],awake['frames'])
  assert resumed['phase']==frozen['phase'],(resumed,frozen)
  assert resumed['scene']==frozen['scene'],(resumed,frozen)
  if diagnostic:
   result.update(frozen=frozen,awake=awake,resumed=resumed)
   return result
  for predicate in [lambda r:r['mode']=='Center' and not r['auto'],lambda r:r['mode']=='Chase' and not r['auto'],lambda r:r['auto']]:
   n=rows(log)[-1]['frames'];cmd('xdotool','key','g');wait(log,predicate,n)
  n=rows(log)[-1]['frames'];cmd('xdotool','key','space');auto_frozen=wait(log,lambda r:r['paused'] and r['auto'],n)
  time.sleep(7);move(track);auto_awake=wait(log,lambda r:r['paused'],auto_frozen['frames'])
  for key in ['phase','yaw','pitch','zoom','mode','auto','scene']:
   assert auto_frozen[key]==auto_awake[key],(key,auto_frozen,auto_awake)
  capture('paused-auto')
  cmd('xdotool','key','space');auto_resumed=wait(log,lambda r:r['auto'] and not r['paused'],auto_awake['frames'])
  assert auto_resumed['phase']==auto_frozen['phase'],(auto_frozen,auto_resumed)
  next_mode=wait(log,lambda r:r['auto'] and r['mode']!=auto_resumed['mode'],auto_resumed['frames'],timeout=20)
  result['auto_remaining_after_resume_s']=next_mode['wall']-auto_resumed['wall']
  capture('auto-resumed')
  result.update(frozen=frozen,awake=awake,resumed=resumed,auto_frozen=auto_frozen,auto_awake=auto_awake,auto_resumed=auto_resumed,next_mode=next_mode)
  return result
 finally:
  p.terminate()
  try:p.wait(timeout=5)
  except subprocess.TimeoutExpired:p.kill();p.wait()
  output.close()
results={n:run(n) for n in ('base','head')}
results.update({n+'-diag':run(n,True) for n in ('base','head')})
(evidence/'results.json').write_text(json.dumps(results,indent=2))
print(json.dumps(results,indent=2))
