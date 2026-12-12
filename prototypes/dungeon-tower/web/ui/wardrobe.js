  // Costumes belong to a single roster entry. The engine serializes the entry
  // with the save but never consults its appearance for stats or combat.
  const courtLayout = __LAYOUT__;
  const wardrobe = $("wardrobe");
  const capeIds = ["none", "court", "moon", "sun", "dusk", "pine"];
  const outfits = dolls.roster.map(([id]) => id);
  const dressed = new WeakMap();
  const formKey = (kind, o) => kind === "mob" && G.formIdOf(o) || "base";
  function defaultLook(kind, o) {
    if (!dolls.ready() || !o) return null;
    const boss = kind === "boss", def = boss ? G.BOSSES[o.id] : G.MOBS[o.id];
    const role = boss ? "lord" : "guard";
    if (def?.from) return dolls.member(o, def.from, role, S().seed);
    const final = !boss && G.formOf(o)?.human;
    const slot = (boss ? courtLayout.bosses : courtLayout.mobs).indexOf(o.id);
    if (slot < 0 || (!boss && !final && o.id !== "skeleton")) return null;
    const court = boss ? 1 + courtLayout.mobs.length + slot : final ? 1 + slot : 0;
    return { court, role, variant:0, gear:"own", cape:"none", outfit:"own", elite:false, captain:false };
  }
  function costumeLook(kind, o) {
    if (!o || !dolls.ready()) return null;
    const key = formKey(kind, o), saved = o.costumes?.[key];
    const last = dressed.get(o);
    if (last && last.key === key && last.saved === saved && last.aw === o.aw) return last.look;
    const base = defaultLook(kind, o);
    let look = base?.court == null ? base : null;
    const member = base?.company != null;
    const valid = value => dolls.company?.some(row=>row.id===value);
    if (saved && base && (saved.outfit === "own" || (member ? valid(saved.outfit) : outfits.includes(saved.outfit))) &&
        (!member || valid(saved.hair) && ["none","pin","cap"].includes(saved.hat)) &&
        (saved.gear === "none" || outfits.includes(saved.gear) || base.court != null && saved.gear === "own") &&
        capeIds.includes(saved.cape)) {
      look = { ...base, outfit:saved.outfit, cape:saved.cape, gear:saved.gear };
      if (member) Object.assign(look,{hair:saved.hair,hat:saved.hat});
    }
    dressed.set(o, {key, saved, aw:o.aw, look});
    return look;
  }
  function dressButton(kind, o) {
    return defaultLook(kind, o) ? `<button class="dress-open" data-dress="${kind}:${o.uid}">${t("dress_open")}</button>` : "";
  }

  function openWardrobe(kind, uid) {
    const o = findAny(kind, uid), base = defaultLook(kind, o);
    if (!base || wardrobe.open) return;
    const key = formKey(kind, o), title = advName(o) || nameOf(kind, o);
    const draft = { ...(costumeLook(kind, o) || base) };
    const member = base.company != null;
    const categories = member ? ["outfit","hair","hat","cape","gear"] : ["outfit", "cape", "gear"];
    const looks = {
      outfit:["own", ...outfits], cape:capeIds,
      gear:[...(base.court == null ? ["none"] : dolls.hasGear(base.court) ? ["own","none"] : ["own"]), ...outfits]
    };
    if (member) {
      looks.outfit = dolls.company.map((entry,i)=>i===base.company ? "own" : entry.id);
      looks.hair = dolls.company.map(entry=>entry.id);
      looks.hat = ["none","pin","cap"];
    }
    const label = (cat, value) => {
      if (cat === "hat") return t("hat_"+value);
      if (member && (cat === "hair" || cat === "outfit")) {
        const entry = value === "own" ? dolls.company[base.company] : dolls.company.find(row=>row.id===value);
        return cat === "hair" ? entry.hair : entry.dress;
      }
      if (cat === "cape") return t("cape_" + value);
      if (value === "own") return t("dress_own");
      if (value === "none") return t("dress_none");
      return dolls.roster[outfits.indexOf(value)][cat === "gear" ? 2 : 1];
    };
    wardrobe.innerHTML = `<header><div><small>${t("dress_title")}</small><h2 id="ward-title"></h2></div>
      <button data-dismiss aria-label="${t("dress_cancel")}">×</button></header>
      <div class="fitting">
        <div class="runway">
          <canvas class="head-preview" width="48" height="48"></canvas>
          <canvas class="body-preview" width="48" height="48"></canvas>
          <small class="cosmetic">${t("dress_look")}</small><button data-motion>${t("dress_motion")}</button>
        </div>
        <div class="ward-options">
          <div class="ward-tabs">${categories.map(cat=>`<button data-cat="${cat}">${t("dress_"+cat)}</button>`).join("")}</div>
          <div class="ward-grid"></div>
        </div>
      </div>
      <div class="wearing" aria-live="polite"></div>
      <footer><button data-restore>${t("dress_reset")}</button><button data-dismiss>${t("dress_cancel")}</button>
        <button class="gold" data-wear>${t("dress_apply")}</button></footer>`;
    const get = q => wardrobe.querySelector(q);
    get("h2").textContent = title;
    const body = get(".body-preview"), head = get(".head-preview");
    let category = "outfit", animation;
    body.width = body.height = matchMedia("(max-height:700px)").matches ? 96 : 144;
    get("[data-motion]").hidden = RM;
    function pose(clip) {
      cancelAnimationFrame(animation);
      const start = performance.now();
      const draw = now => {
        const elapsed = Math.max(0, now-start);
        if (elapsed >= 840 || RM) {
          dolls.preview(body, draft, "idle", 0);
          return;
        }
        dolls.preview(body, draft, clip, elapsed);
        animation = requestAnimationFrame(draw);
      };
      draw(start);
    }
    function refresh(clip = "idle") {
      dolls.preview(head, draft, "idle", 0, true);
      pose(clip);
      get(".wearing").textContent = categories.map(c=>label(c,draft[c])).join(member ? " · " : "　·　");
      for (const b of wardrobe.querySelectorAll("[data-cat]")) b.setAttribute("aria-pressed", b.dataset.cat === category);
      const grid = get(".ward-grid");
      grid.innerHTML = looks[category].map(id=>`<button data-choice="${id}" aria-pressed="${draft[category]===id}">
        <canvas width="48" height="48"></canvas><span>${label(category,id)}</span></button>`).join("");
      for (const b of grid.children) {
        const option = {...draft, [category]:b.dataset.choice};
        // Leave the torso visible in the clothing swatches.
        if (category === "outfit") Object.assign(option, {cape:"none",gear:"none"});
        dolls.preview(b.firstElementChild,option,"idle",0,member ? ["hair","hat"].includes(category) : category==="cape");
      }
    }
    wardrobe.onclick = e => {
      const b = e.target.closest("button");
      if (!b) return;
      const d = b.dataset;
      if (d.dismiss != null) wardrobe.close();
      if (d.cat) { category=d.cat; refresh(); get(".ward-grid").scrollTop=0; }
      if (d.choice) {
        draft[category] = d.choice;
        refresh(category === "gear" ? "attack" : "cheer");
        get(`[data-choice="${d.choice}"]`).focus({preventScroll:true});
      }
      if (d.motion != null) pose("attack");
      if (d.restore != null) { Object.assign(draft,base); refresh(); }
      if (d.wear != null) {
        if (findAny(kind, uid) !== o || formKey(kind,o) !== key) { wardrobe.close(); return; }
        const saved = {...o.costumes};
        if (categories.every(c=>draft[c]===base[c])) delete saved[key];
        else saved[key] = Object.fromEntries(categories.map(c=>[c,draft[c]]));
        if (Object.keys(saved).length) o.costumes = saved;
        else delete o.costumes;
        dressed.delete(o);
        save(); dirty=true;
        wardrobe.close();
        toast(t("dress_done", {name:title}), dolls.badge(costumeLook(kind,o)));
      }
    };
    wardrobe.onclose = () => {
      if (wardrobe.open) return;
      cancelAnimationFrame(animation);
      wardrobe.onclick = null;
      wardrobe.replaceChildren();
      wardrobe.onclose = null;
    };
    refresh();
    wardrobe.showModal();
  }
