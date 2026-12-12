// 母图不进仓库（#635、#642）。要母图的 npm 脚本都经这里：
//   node masters.cjs <脚本名>   母图齐了就跑 `npm run <脚本名>:run`，不齐就跳过（退出码 0）。
//   node masters.cjs            只检查、还原母图。
// 母图缺了而环境变量 COURT48_MASTERS 指向 masters.tar（或它所在的目录），先还原再跑。
const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto')
const {spawnSync}=require('node:child_process')
const root=path.resolve(__dirname,'..')
const list=fs.readFileSync(path.join(__dirname,'masters.sha256'),'utf8').trim().split('\n')
  .map(line=>line.trim().match(/^([0-9a-f]{64})\s+\*?(.+)$/)).map(m=>({sha:m[1],file:m[2]}))
const missing=()=>list.filter(m=>!fs.existsSync(path.join(root,m.file)))
const hash=file=>crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex')

function restore(){
  const env=process.env.COURT48_MASTERS
  if(!env)return false
  const tar=fs.existsSync(env)&&fs.statSync(env).isDirectory()?path.join(env,'masters.tar'):env
  if(!fs.existsSync(tar)){console.error(`COURT48_MASTERS 指的地方没有 masters.tar：${tar}`);process.exit(1)}
  console.log(`从 ${tar} 还原母图`)
  const r=spawnSync('tar',['xf',tar,'-C',root],{stdio:'inherit'})
  if(r.status!==0){console.error('tar 解包失败');process.exit(1)}
  const bad=list.filter(m=>!fs.existsSync(path.join(root,m.file))||hash(path.join(root,m.file))!==m.sha)
  if(bad.length){console.error('还原后校验不对：\n  '+bad.map(m=>m.file).join('\n  '));process.exit(1)}
  return true
}

const script=process.argv[2]
const lack=missing()
if(lack.length&&!restore()){
  console.log(`没有母图（缺 ${lack.length}/${list.length} 张），跳过${script?` ${script}`:''}。`)
  console.log('要重建：把 COURT48_MASTERS 设成 masters.tar 所在目录（项目文件夹 incremental-lab/tower/court48-masters/）再跑。')
  process.exit(0)
}
if(!script){console.log(`母图齐了（${list.length} 张）。`);process.exit(0)}
const npm=process.env.npm_execpath
const r=npm?spawnSync(process.execPath,[npm,'run',script+':run'],{stdio:'inherit'})
  :spawnSync('npm',['run',script+':run'],{stdio:'inherit',shell:process.platform==='win32'})
process.exit(r.status??1)
