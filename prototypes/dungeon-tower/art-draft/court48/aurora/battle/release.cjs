// 发布清单（#642）：游戏构建（web/build.py、web/court.py）平时只读 web/。
//   node aurora/battle/release.cjs --write   把运行脚本从美术目录拷进 web/company48，重写清单
//   node aurora/battle/release.cjs           核对：拷贝和源一致、发布件和运行脚本和清单一致（自动检查跑这个）
// 只用 Node 自带模块，不用 npm ci，也不要母图。
const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto')
const tower=path.resolve(__dirname,'../../../..')   // prototypes/dungeon-tower
const court='art-draft/court48/'
const dest='web/company48/'
const MANIFEST=dest+'manifest.sha256'
// 游戏运行要的脚本和数据：美术目录里的源 → web/company48 下的同名文件
const RUNTIME=[
  'fitting/motion/standard.js','fitting/motion/skeleton.js','fitting/motion/rig.js',
  'aurora/battle/adapter.js','aurora/battle/portraits.js','aurora/battle/link.js',
  'aurora/battle/stage.js','aurora/battle/stage.css',
  'aurora/studio/assemble.cjs','aurora/company/dresser.js',
  'party/people.json','treasury/layout.json','treasury/talents.json',
].map(src=>({src:court+src,copy:dest+path.basename(src)}))
// 美术脚本发布、游戏直接读的图（publish.cjs、party/bake.cjs、party/court.cjs、treasury/bake.cjs、faces/selected.cjs 写的）
const ARTIFACTS=[
  dest+'catalog.json',dest+'bust-parts.png',dest+'library.json.gz',
  'web/party48.png','web/wardrobe48.png','web/faces48.png','web/treasury.png','web/hall.png','web/battle.png',
]
const TEXT=/\.(js|cjs|css|json)$/
// 文本按 LF 算，Windows 上签出成 CRLF 也一样
const read=file=>{
  const data=fs.readFileSync(path.join(tower,file))
  return TEXT.test(file)?Buffer.from(data.toString('utf8').replace(/\r\n/g,'\n')):data
}
const sha=file=>crypto.createHash('sha256').update(read(file)).digest('hex')
const files=()=>[...ARTIFACTS,...RUNTIME.map(r=>r.copy)].sort()

if(process.argv.includes('--write')){
  for(const {src,copy} of RUNTIME)fs.writeFileSync(path.join(tower,copy),read(src))
  fs.writeFileSync(path.join(tower,MANIFEST),files().map(f=>`${sha(f)}  ${f}\n`).join(''))
  console.log(`已拷 ${RUNTIME.length} 个运行文件，清单记了 ${files().length} 个文件：${MANIFEST}`)
  process.exit(0)
}

const problems=[]
const listed=new Map(fs.readFileSync(path.join(tower,MANIFEST),'utf8').trim().split('\n')
  .map(line=>line.match(/^([0-9a-f]{64})  (.+)$/)).map(m=>[m[2],m[1]]))
for(const f of files()){
  if(!fs.existsSync(path.join(tower,f))){problems.push(`缺 ${f}`);continue}
  if(!listed.has(f))problems.push(`清单里没有 ${f}`)
  else if(listed.get(f)!==sha(f))problems.push(`${f} 和清单不一致`)
}
for(const f of listed.keys())if(!files().includes(f))problems.push(`清单里多了 ${f}`)
for(const {src,copy} of RUNTIME)
  if(fs.existsSync(path.join(tower,copy))&&sha(src)!==sha(copy))problems.push(`${src} 改了还没发布到 ${copy}`)
if(problems.length){
  console.error('发布清单对不上：\n  '+problems.join('\n  '))
  console.error('有意改的：在 art-draft/court48 跑 npm run release（拷运行文件、重写清单）后一起提交。')
  process.exit(1)
}
console.log(`发布清单核对通过：${files().length} 个文件。`)
