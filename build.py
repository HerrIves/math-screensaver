import json,pathlib,re
P=pathlib.Path
def read(name):return P(name).read_text(encoding='utf8')
curves=[json.loads(p.read_text(encoding='utf8')) for p in sorted(P('collections').glob('*.json'),key=lambda p:(p.stem!='trefoil',p.name))]
parts={'LIBRARY':json.dumps(curves,ensure_ascii=False).replace('<',r'\u003c'),'PARSER':read('curves.js'),'EDITOR':read('editor.js'),'ENGINE':read('engine.js')}
# One pass over the template only: marker text inside an inserted part stays plain text.
html=re.sub(r'/\*('+'|'.join(parts)+r')\*/',lambda m:parts[m[1]],read('scene.html'))
P('preview.html').write_text(html,encoding='utf8')
