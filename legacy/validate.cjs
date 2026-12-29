const fs = require('node:fs')
const assert = require('node:assert/strict')
const compile = require('./curves.js')
const names = new Set()
const library = require('node:path').join(__dirname, '..', 'collections')
for (const file of fs.readdirSync(library).filter(s=>s.endsWith('.json'))) {
  const path = require('node:path').join(library, file)
  const info = fs.lstatSync(path)
  assert(info.isFile() && info.size <= 8192,path)
  const data = JSON.parse(fs.readFileSync(path,'utf8'))
  assert.deepEqual(Object.keys(data).sort(),['from','name','to','x','y','z'])
  const samples = compile(data)
  assert.equal(samples.length,721)
  const key=data.name.trim().toLowerCase()
  assert(!names.has(key),'Duplicate curve name: '+data.name)
  names.add(key)
}
assert(names.size)
const base=require('../collections/trefoil.json')
for (const x of ['','1/0','sqrt(-1)','window.location','t;hello','cos(','10^1000']) {
  assert.throws(()=>compile({...base,x}))
}
console.log(names.size,'curves validated')
