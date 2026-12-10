const TE=require(require('path').join(__dirname,'../web/engine.js'));
const DATA=JSON.parse(require('fs').readFileSync(require('path').join(__dirname,'../content/tower.json'),'utf8'));
function run(mode,mins,seed){
 const G=TE.createGame(DATA,null,{seed});const S=()=>G.state;let acts=0;const raids=[];const log=[];let castsMin=[];
 const dt=0.1;let lastCasts=0;
 for(let t=0;t<mins*60;t+=dt){
  const s=S();
  if(s.offer){ const wantNew=s.offer.kind==='trap'&&s.floors.some(f=>f.slots.includes(null))&&s.traps.every(c=>G.trapPlace(c.uid)); const i=wantNew? s.offer.picks.findIndex(p=>!p.ownedUid) : s.offer.picks.findIndex(p=>p.ownedUid); const r=G.pick(i>=0?i:0); if(!r.ok) G.pick(-1); acts++; }
  if(s.bossOffer){ G.pickBoss(s.bossOffer.bosses[0], s.bossOffer.terrains[0]); acts++; }
  if(mode==='active' && s.hand.length){
    for(let hi=0;hi<s.hand.length;hi++){ const c=G.findSpell(s.hand[hi]); const d=G.SPELLS[c.id]; if(d.cost>s.mana) continue;
      const econ = d.tag==='gold' || c.id==='echo';
      const free=s.floors.map((f,i)=>i).filter(i=>!s.floors[i].spell);
      if(!free.length) break;
      const fi = econ? free[0] : free[free.length-1];
      G.cast(hi,fi); acts++; break; }
  }
  if(Math.abs(t%1)<dt/2){
    // install stored traps
    for(const c of s.traps){ if(G.trapPlace(c.uid)) continue; const fi=s.floors.findIndex(f=>f.slots.includes(null)); if(fi<0)break; G.install(c.uid,fi); acts++; }
    // buy: slot if no empty slot and stored traps exist, else packs, terrain
    const opts=[];
    const fiSlot=s.floors.findIndex(f=>f.slots.length<G.slotCap());
    if(fiSlot>=0) opts.push([G.slotCost(),()=>G.buySlot(fiSlot)]);
    const pks=DATA.trap_packs.filter(p=>p.unlock_tier<=s.tier); const pk=pks[(s.trapPacks)%pks.length]; opts.push([G.trapPackCost()*(s.floors.some(f=>f.slots.includes(null))?0.7:1.2),()=>G.openPack('trap',pk.id)]);
    if(mode==='active') opts.push([G.spellPackCost()*1.6,()=>G.openPack('spell')]);
    for(let fi=0;fi<s.floors.length;fi++){ const c=G.terrainCost(fi); if(c!==null) opts.push([c*1.5,()=>G.upgradeTerrain(fi)]); const b=G.bossCost(fi); if(b!==null) opts.push([b*1.3,()=>G.upgradeBoss(fi)]); }
    for(const c of s.traps){ const pl=G.trapPlace(c.uid); if(!pl) continue; const tag=G.TRAPS[c.id].tag; const harmy=['blade','dark','fire'].includes(tag); const fromBottom=s.floors.length-1-pl.fi; opts.push([G.trapUpCost(c.uid)*(harmy?1+2*fromBottom:1),()=>G.upgradeTrap(c.uid)]); }
    const ll=G.lordCost.lure(); if(ll!==null) opts.push([ll,()=>G.buyLord('lure')]);
    opts.sort((a,b)=>a[0]-b[0]);
    if(opts.length && s.magic>=opts[0][0]) { opts[0][1](); acts++; }
    const la=G.lordCost.aura(); if(la!==null && s.magic>=la*3){G.buyLord('aura');}
    if(mode==='active'){ const lm=G.lordCost.mana(); if(lm!==null&&s.magic>=lm*3) G.buyLord('mana'); }
    if(!s.raid && !s.offer && !s.bossOffer && !s.done){ const e=G.estimateRaid(); const ok=mode==='active'? e.hand.stopped===e.hand.total : e.base.stopped===e.base.total; if(ok){G.startRaid();acts++;} }
  }
  const was=!!s.raid; G.step(dt); const s2=S();
  if(was && !s2.raid) raids.push(Math.round(t)+(s2.lastRaid?'L':'W')+s2.tier);
  if(Math.abs(t%60)<dt/2){ log.push(`${Math.round(t/60)}m t${s2.tier} fl${s2.floors.length} ${G.magicPerSec().toFixed(1)}/s traps${s2.traps.length} casts/min${s2.casts-lastCasts}`); lastCasts=s2.casts; }
 }
 const s=S(); log.push("END magic "+Math.round(s.magic)+" floors "+s.floors.map(f=>f.terrain+f.terrainLv+(f.boss?"+"+f.boss.id+f.boss.lv:"")+"["+f.slots.map(u=>u?G.findTrap(u).id+G.findTrap(u).lv:"_").join(",")+"]").join(" ")+" trapPacks "+s.trapPacks+" spellPacks "+s.spellPacks+" slotNext "+G.slotCost()+" packNext "+G.trapPackCost()+" est "+JSON.stringify(G.estimateRaid().base.members.map(m=>[m.h,m.hMax,m.f,m.fMax])));
 return {mode,acts,raids,log,mag:Math.round(S().totalMagic)};
}
const mins=+process.argv[2]||12;
for(const sd of [7,11,23])for(const m of ['active','idle']){const r=run(m,mins,sd);console.log(r.mode,'acts',r.acts,'total',r.mag,'raids',r.raids.join(' '));console.log(r.log.filter((_,i)=>i%2==1||i==r.log.length-1).join(' | '));}
if(process.argv[3]){const G=TE.createGame(DATA,null,{seed:7});}
