// Render only from the public region view. Same command as the region page.
function targetShelf(region, info, t, artStyle) {
  const tiles = info.options.map(key => {
    const [kind,id] = key.split(":"), active = info.key === key;
    const target = t(kind + "." + id);
    const label = active ? t("hunt.cancel",{target}) : t("hunt.focus", {target});
    return `<button class="target" aria-label="${label}" aria-pressed="${active}" title="${label}" data-huntset="${region}|${active ? "" : key}">
      <span class="art-icon" style="${artStyle(kind+"."+id,48)}"></span>
      <span>${target}</span>
    </button>`;
  });
  return `<section class="targets"><div class="shelf-title">${t("hunt.ground",{region:t("region."+region)})}
    ${info.key ? `<strong>${t("hunt.selected")} · ${t(info.key.replace(":", "."))}</strong><button class="sm" data-huntset="${region}|">${t("hunt.none")}</button>` : ""}</div>
    <div class="target-list">${tiles.join("")}</div></section>`;
}
