// The preview shows a single selected companion above the collection. Leave
// the empty slot alone if the player already filled it during the fight.
function crewControls() {
  const best = teamSel?.kind === "mob" && representative("mob",teamSel.id);
  let action = "";
  if (best && best.visitorId) {
    const place = G.placeOf("mob",best.uid), floor = S().floors[place?.fi ?? activeFi];
    const cost=G.mobSlotCost(floor);
    const expand=cost==null ? "" : `<button class="sm" data-buy="mob:${activeFi}" ${S().magic<cost?"disabled":""}>${t("slot_buy")} · ${nf(cost)}</button>`;
    action = place ? t("crew_active",{n:floor.depth}) : floor.mobs.includes(null)
      ? `<button class="sm gold" data-field="${best.uid}">${t("crew_join",{n:floor.depth})}</button>` :
      `<button class="sm gold" data-replace="${best.uid}">${t("crew_replace",{n:floor.depth})}</button>${expand}`;
    action = `<div class="crew-owner">${sprite(portraitOf("mob",best),48)}<b>${advName(best)}</b>${dressButton("mob",best)}${action}</div>`;
  }
  return `<div class="crew-tools"><button class="sm" data-showcase>${t("crew_title")}</button>${action}</div>`;
}
pages.team = () => {
  const body = pageTeam();
  return (companyPreview || G.captureOpen() ? crewControls() : "")+body;
};
$("page-body").addEventListener("click", e=>{
  const button = e.target.closest("button");
  if (!button) return;
  if (button.dataset.showcase != null && dolls.ready()) openShowcase();
  if (button.dataset.replace) {
    const uid=Number(button.dataset.replace);
    if (!G.findMob(uid) || G.placeOf("mob",uid)) return;
    // Use normal placement so the player chooses the outgoing unit.
    document.querySelector('[data-w="here"]').click();
    dkAuto=false;
    pick={kind:"mob",uid};
    dkKind="mob";
    slotSel=null;
    onlyBetter=false;
    dkDetail=false;
    dirty=true;
  }
  if (button.dataset.field) {
    const uid=Number(button.dataset.field), slot=S().floors[activeFi].mobs.indexOf(null);
    if (slot>=0 && G.findMob(uid) && !G.placeOf("mob",uid)) place("mob",uid,activeFi,slot);
  }
},true);

function openShowcase() {
  const panel = document.createElement("dialog");
  const clips = ["idle","walk","attack","hurt","down","cheer"];
  const kinds = ["novice","priest","hunter","mage","knight","bounty"];
  panel.id="crew-demo";
  panel.setAttribute("aria-label",t("crew_title"));
  panel.innerHTML=`<header><strong>${t("crew_title")}</strong><button class="sm" data-return>${t("crew_close")}</button></header>
    <div class="crew-poses">${clips.map(c=>`<button class="sm" data-pose="${c}">${t("crew_"+c)}</button>`).join("")}</div>
    <div class="crew-grid">${dolls.company.map(o=>`<div><canvas width="48" height="48"></canvas><b>${o.name}</b><small>${o.job}</small></div>`).join("")}</div>
    <small>${t("crew_note")}</small>`;
  const actors = Array.from(panel.querySelectorAll("canvas"),(canvas,i)=>({
    canvas, look:dolls.appearance({id:i+1,kind:kinds[i]},S().seed)
  }));
  let timer;
  function show(clip) {
    clearTimeout(timer);
    for (const b of panel.querySelectorAll("[data-pose]")) b.setAttribute("aria-pressed",b.dataset.pose===clip);
    const start=performance.now(), span={idle:1060,walk:690,attack:1050,hurt:980,down:1220,cheer:1060}[clip];
    const frame=()=>{
      const time=RM ? (clip==="attack"?350:240) : (performance.now()-start)%span;
      for (const {canvas,look} of actors) dolls.preview(canvas,look,clip,time);
      if(!RM) timer=setTimeout(frame,60);
    };
    frame();
  }
  panel.onkeydown = e=>e.stopPropagation();
  panel.onclick = e=>{
    if(e.target.dataset.pose) show(e.target.dataset.pose);
    if(e.target.hasAttribute("data-return")) panel.close();
  };
  panel.onclose=()=>{clearTimeout(timer);panel.remove()};
  document.body.append(panel);
  panel.showModal();
  show("idle");
}
