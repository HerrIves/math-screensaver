"""Build in a temporary copy with a non-UTF-8 default encoding and a hostile curve name."""
import json,os,shutil,subprocess,sys,tempfile
from pathlib import Path
root=Path(__file__).resolve().parent
name='/*EDITOR*/'
with tempfile.TemporaryDirectory() as tmp:
 copy=Path(tmp)
 for f in ['build.py','scene.html','curves.js','editor.js','engine.js']:shutil.copy(root/f,copy)
 shutil.copytree(root/'collections',copy/'collections')
 curve={'name':name,'x':'sin(t)','y':'cos(t)','z':'0','from':'0','to':'2*pi'}
 (copy/'collections'/'marker.json').write_text(json.dumps(curve),encoding='utf8')
 env={**os.environ,'PYTHONUTF8':'0','PYTHONCOERCECLOCALE':'0','LC_ALL':'C'}
 subprocess.run([sys.executable,'build.py'],cwd=copy,env=env,check=True)
 html=(copy/'preview.html').read_text(encoding='utf8')
 failures=[]
 for f in ['curves.js','editor.js','engine.js']:
  if html.count((root/f).read_text(encoding='utf8'))!=1:failures.append(f+' is not embedded exactly once and unchanged')
 if json.dumps(name) not in html:failures.append('curve name was replaced')
 script=copy/'page.js'
 script.write_text(html[html.index('<script>')+8:html.rindex('</script>')],encoding='utf8')
 if subprocess.run(['node','--check',str(script)],capture_output=True).returncode:failures.append('page script does not parse')
assert not failures,failures
print('PASS')
