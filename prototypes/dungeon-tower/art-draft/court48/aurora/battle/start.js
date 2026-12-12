// A prepared, reproducible save for the standalone preview only.
if (!saved) {
  G.startNew(1);
  const state = G.state;
  state.open.push("border","trade");
  state.magic = 500;
  Object.assign(state.items[1], {id:"weeping",rar:3,enh:6});
  G.uninstall("mob",state.floors[0].mobs[1]);
  G.drainFx();
}
