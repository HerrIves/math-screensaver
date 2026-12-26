import json,pathlib
P=pathlib.Path
curves=[json.loads(p.read_text(encoding='utf8')) for p in sorted(P('collections').glob('*.json'),key=lambda p:(p.stem!='trefoil',p.name))]
html=P('scene.html').read_text(encoding='utf8')
html=html.replace('/*LIBRARY*/',json.dumps(curves,ensure_ascii=False).replace('<',r'\u003c')).replace('/*PARSER*/',P('curves.js').read_text()).replace('/*EDITOR*/',P('editor.js').read_text())
html=html.replace('/*ENGINE*/',P('engine.js').read_text())
P('preview.html').write_text(html,encoding='utf8')
