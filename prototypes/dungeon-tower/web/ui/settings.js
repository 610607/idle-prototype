  function pageSet() {
    const st = S(), aoLv = G.runeLv("auto_open"), cap = G.autoScrapCap(), cur = st.autoScrapRar ?? cap;
    const tog = (on, attr, dis) => `<button class="tog ${on ? "on" : ""}" ${attr} ${dis ? "disabled" : ""}>${t(on ? "set_on" : "set_off")}</button>`;
    const need = id => `<span class="small">${t("set_need", { name: t("rune." + id) })}</span>`;
    const scrapRars = cap >= 0 ? `<div class="seg">${Array.from({ length: cap + 1 }, (_, r) => `<button class="sm ${r === Math.min(cur, cap) ? "on" : ""}" data-scraprar="${r}">${t("set_upto", { r: LOC.rar[r] })}</button>`).join("")}</div>` : "";
    return `<div class="set-grid"><div class="box-card"><div class="lsec-h">${t("set_auto_h")}</div>
      <div class="set-row"><b>${t("auto_open_btn")}</b>${aoLv > 0 ? `<span class="small">${t(aoLv >= 2 ? "auto_open_lv2" : "auto_open_lv1")}</span>` + tog(st.autoOpenOn, 'data-toggle="open"') : need("auto_open")}</div>
      <div class="set-row"><b>${t("auto_scrap_btn")}</b>${cap >= 0 ? scrapRars + tog(st.autoScrapOn, 'data-toggle="scrap"') : need("auto_scrap")}</div>
      ${G.AUTO_FEATS.map(id => `<div class="set-row"><b>${t("rune." + id)}</b>${G.unlocked(id) ? `<span class="small">${t("rune_desc." + id)}</span>` + tog(G.autoOn(id), `data-feat="${id}"`) : need(id)}</div>`).join("")}
      <div class="set-row"><b>${t("set_heat")}</b>${tog(st.autoHeat !== false, 'data-autoheat="1"')}</div>
      <div class="set-row"><b>${t("set_rm")}</b>${RM_SYS ? `<span class="small">${t("set_rm_sys")}</span>` : tog(rmUser, 'data-rmtog="1"')}</div></div>
      <div class="box-card"><div class="lsec-h">${t("set_save_h")}</div>
      <textarea id="save-box" spellcheck="false" placeholder="${t("save_ph")}"></textarea>
      <div class="row-btns"><button data-exp="1">${t("save_export")}</button><button data-imp="1">${t("save_import")}</button><button class="sm" data-reset="1" style="margin-left:auto">${t("reset")}</button></div></div></div>`;
  }
