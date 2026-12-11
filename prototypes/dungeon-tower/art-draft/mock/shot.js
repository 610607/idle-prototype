const { chromium } = require('playwright');
(async()=>{const b=await chromium.launch({args:['--allow-file-access-from-files']});
const p=await b.newPage({viewport:{width:390,height:844},deviceScaleFactor:2});const errs=[];p.on('pageerror',e=>errs.push(e.message));p.on('console',m=>{if(m.type()=='error')errs.push(m.text())});
await p.goto('file://'+__dirname+'/mock.html');await p.waitForFunction(()=>document.title=="ok",null,{timeout:20000}).catch(e=>errs.push('timeout'));
await p.screenshot({path:__dirname+'/phone.png'});console.log(errs);await b.close();})();
