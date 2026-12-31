import json,pathlib,re
P=pathlib.Path
HERE=P(__file__).resolve().parent
def read(name):return (HERE/name).read_text(encoding='utf8')
curves=[json.loads(p.read_text(encoding='utf8')) for p in sorted((HERE.parent/'collections').glob('*.json'),key=lambda p:(p.stem!='trefoil',p.name))]
donation=read('donation-url.txt').strip()
allowed=r'https://(?:paypal\.me/[A-Za-z0-9_-]+/?|www\.paypal\.com/(?:paypalme/[A-Za-z0-9_-]+/?|qrcodes/p2pqrc/[A-Za-z0-9]+|donate/?\?hosted_button_id=[A-Za-z0-9]+))'
if donation and not re.fullmatch(allowed,donation):raise ValueError('Donation must be an exact HTTPS PayPal.me, PayPal QR or hosted Donate link')
parts={'DONATION':json.dumps(donation),'LIBRARY':json.dumps(curves,ensure_ascii=False).replace('<',r'\u003c'),'PARSER':read('curves.js'),'EDITOR':read('editor.js'),'ENGINE':read('engine.js')}
# One pass over the template only: marker text inside an inserted part stays plain text.
html=re.sub(r'/\*('+'|'.join(parts)+r')\*/',lambda m:parts[m[1]],read('scene.html'))
(HERE/'preview.html').write_text(html,encoding='utf8')
