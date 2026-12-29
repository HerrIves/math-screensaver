const panel=document.createElement('section')
panel.id='panel'
panel.hidden=true
panel.innerHTML=`<style>
article{cursor:pointer;white-space:pre-line;overflow-wrap:anywhere;max-width:18vw}
#panel{position:fixed;z-index:2;inset:3vh auto auto 2vw;width:clamp(280px,24vw,390px);max-width:94vw;background:linear-gradient(130deg,#171612,#090a0d 55%);border:1px solid #433c31;border-radius:16px;padding:18px;box-sizing:border-box;font:14px system-ui;color:#f7f1e7;max-height:94vh;overflow:auto;scrollbar-color:#77603e transparent;color-scheme:dark}
#panel header{font-size:23px;font-weight:500;display:flex;justify-content:space-between;margin-bottom:12px}
#panel input,#panel select,#panel button{box-sizing:border-box;min-width:0;border:1px solid #393835;border-radius:7px;background:#0d0e10;color:inherit;padding:8px 10px;width:100%;font:inherit}
#panel button:hover,#panel input:focus{border-color:#eabc68}
#panel #close{width:auto;padding:0 6px;border:0;background:none;color:#cabda8}
#cards{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px;height:clamp(102px,24vh,240px);overflow-y:scroll;scrollbar-width:thin;padding-right:6px;margin:10px 0}
#cards button{height:94px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:12px}
#cards canvas{height:55px;margin-bottom:4px}
#cards button.selected{border-color:#edb353;background:#1a160f}
#panel label{display:grid;grid-template-columns:52px 1fr;align-items:center;margin:5px 0;color:#d4cbbd}
#panel h3{margin:12px 0;font-weight:500;border-top:1px solid #383328;padding-top:12px}
#panel #save{background:linear-gradient(#ffda87,#dfa039);color:#251700;font-weight:600;margin:8px 0}
#panel #donate{color:#ebc27b;border-color:#866632;margin-bottom:8px}
#panel #donate:disabled{opacity:.55;cursor:not-allowed;border-color:#393835}
#panel #share{color:#ebc27b;border-color:#866632}
#panel output{display:block;color:#ffce85;font-size:12px;overflow-wrap:anywhere}
#panel pre{white-space:pre-wrap;overflow-wrap:anywhere}
body.edit main{left:max(30vw,315px);right:17%}
body.edit footer,body.edit #follow,body.edit #collection-toggle,body.edit article{display:none}
@media(max-height:760px){#panel{padding:10px}#panel input,#panel button{padding:5px 8px}#cards{height:103px}#panel h3{margin:5px 0;padding-top:6px}}
</style>
<header>Collection<button id="close" aria-label="Close">×</button></header>
<input type="search" id="search" placeholder="Search curves" aria-label="Search curves">
<div id="cards"></div><h3>My formula</h3><div id="fields"></div>
<output id="message"></output><button id="save">Save locally</button>
<button id="donate" type="button" disabled>Donate via PayPal</button><button id="share">Propose to collection</button><div id="export" hidden><pre></pre><a download="curve.json">Download JSON</a><p>Add the file under collections/ in a pull request. Nothing is sent automatically.</p></div>`
document.body.append(panel)
const fields=['name','x','y','z','from','to']
let local=[],selected=library[0],editing=-1
try{const data=JSON.parse(localStorage.getItem('curves')||'[]');if(Array.isArray(data))local=data.filter(d=>{try{compile(d);return true}catch{return false}})}catch{}
// Remember the chosen curve; use it at start only while it is still in the collection.
function remember(d){try{localStorage.setItem('selected',JSON.stringify(d))}catch{}}
try{const d=JSON.parse(localStorage.getItem('selected'));selected=[...library,...local].find(c=>fields.every(k=>c[k]===d[k]))||selected}catch{}
const inputs=fields.map((key,i)=>{
 const label=document.createElement('label')
 label.textContent=['Name','x(t)','y(t)','z(t)','From','To'][i]
 const input=document.createElement('input')
 input.maxLength=i?120:42;input.name=key;input.spellcheck=false
 label.append(input);$('#fields').append(label)
 input.oninput=()=>{try{apply(draft())}catch(e){$('#message').textContent=e.message}}
 return input
})
function draft(){return Object.fromEntries(fields.map((k,i)=>[k,inputs[i].value.trim()]))}
function apply(d){
 $('#export').hidden=true
 points=compile(d);samples.fill(null)
 $('article').textContent=['x','y','z'].map(k=>k+'(t) = '+d[k]).join('\n')+'\n'+d.from+' ≤ t ≤ '+d.to
 $('#message').textContent='';render()
}
function choose(d){
 selected=d;editing=local.indexOf(d)
 inputs.forEach((v,i)=>v.value=d[fields[i]])
 apply(d);cards()
}
function cards(){
 const area=$('#cards'),scroll=area.scrollTop
 area.replaceChildren()
 for(const d of [...library,...local]){
 if(!d.name.toLowerCase().includes($('#search').value.toLowerCase()))continue
 const b=document.createElement('button'),cv=document.createElement('canvas')
 b.append(cv,document.createTextNode(d.name));b.title=d.name
 if(selected===d)b.className='selected'
 b.onclick=()=>{choose(d);remember(d)}
 area.append(b)
 cv.width=240;cv.height=110
 const c=cv.getContext('2d')
 c.translate(120,55);c.scale(18,-18);c.strokeStyle=['#ffc66c','#57d8dd','#a78afb','#f08bad'][area.childElementCount%4===0?3:(area.childElementCount-1)%4]
 c.lineWidth=.09;c.shadowColor=c.strokeStyle;c.shadowBlur=5;c.beginPath()
 for(const [x,y,z] of compile(d))c.lineTo(x,-y+.13*z)
 c.stroke()
 }
 area.scrollTop=scroll
 if(!area.childElementCount)area.textContent='No matches'
}
$('#search').oninput=cards
$('#save').onclick=()=>{
 try{
 const d=draft();apply(d)
 const copy=local.slice();copy[editing<0?copy.length:editing]=d
 localStorage.setItem('curves',JSON.stringify(copy));local=copy;choose(d);remember(d)
 $('#message').textContent='Saved on this device.'
 }catch(e){$('#message').textContent=e.message}
}
$('#share').onclick=()=>{
 try{
 const d=draft();compile(d)
 const text=JSON.stringify(d,null,2)
 $('#export pre').textContent=text
 $('#export a').href='data:application/json;charset=utf-8,'+encodeURIComponent(text)
 $('#export').hidden=false;$('#export').scrollIntoView({block:'nearest'})
 }catch(e){$('#message').textContent=e.message}
}
const donate=$('#donate')
donate.disabled=!donationUrl
if(!donationUrl)donate.title='Donation link not configured'
else donate.onclick=()=>{
 if(window.chrome?.webview)window.chrome.webview.postMessage({action:'donate',url:donationUrl})
 else window.open(donationUrl,'_blank','noopener,noreferrer')
}
const title=$('article'),collectionToggle=$('#collection-toggle')
let collectionOpener=null
title.title='Open collection';title.tabIndex=0;title.role='button'
function openCollection(opener){
 collectionOpener=opener;panel.hidden=false;collectionToggle.setAttribute('aria-expanded','true')
 document.body.classList.add('edit');choose(selected);$('#close').focus()
}
title.onkeydown=e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();openCollection(title)}}
title.onclick=()=>openCollection(title)
collectionToggle.onclick=()=>openCollection(collectionToggle)
$('#close').onclick=()=>{
 panel.hidden=true;collectionToggle.setAttribute('aria-expanded','false')
 document.body.classList.remove('edit');apply(selected);collectionOpener?.focus()
}
choose(selected)
if(location.hash==='#collection')title.click()
