// Cache only the poses actually visible. The static atlas covers startup and unknown kinds.
function partyLayer(roster, url, faceUrl, courtUrl, ready, adapt = null) {
  const cache = new Map(), appearances = new WeakMap();
  let rig;
  async function pixels(src) {
    const image = new Image();
    image.src = src;
    await image.decode();
    const sheet = document.createElement("canvas");
    sheet.width = image.width; sheet.height = image.height;
    const context = sheet.getContext("2d");
    context.drawImage(image, 0, 0);
    return context.getImageData(0, 0, sheet.width, sheet.height).data;
  }
  Promise.all([pixels(url),pixels(faceUrl),pixels(courtUrl)]).then(async ([body,faces,court]) => {
    const base = createParty48(roster, body, faces, court);
    rig = adapt ? await adapt(base, roster, pixels) : base;
    ready();
  }).catch(error => console.warn("Party atlas unavailable",error));
  // Combat and card views share an appearance. Extra troop members use their owner's id.
  function member(o, kind, role, seed) {
    if (!rig || !o || !kind) return null;
    const legacy = !!adapt?.cast && Object.values(o.costumes || {}).some(c=>c && !c.hair);
    const cached = appearances.get(o);
    if (cached && cached.role === role && cached.aw === o.aw && cached.legacy === legacy) return cached;
    const base = rig.identity({ id:o.visitorId ?? o.uid ?? o.id, kind, legacy,
      leader:role === "lord" || !!o.leader, rar:o.rar }, seed);
    if (!base) return null;
    const look = rig.uniform(base, role);
    if (!look) return null;
    look.aw = o.aw;
    look.legacy = legacy;
    if (role === "lord") look.cape = ["moon","court","sun","dusk"][o.aw || 0] || "moon";
    appearances.set(o, look);
    return look;
  }

  const badges = new Map();
  function badge(look, body = false) {
    if (!look) return null;
    const key = ["party",rig.face(look),look.role,look.cape,look.outfit,look.gear,+look.elite,+look.captain,body?"body":"head"].join("-");
    if (!badges.has(key)) {
      const tile = document.createElement("canvas");
      tile.width = tile.height = 48;
      for (const small of [false,true]) {
        const pixels = body ? rig.render(look, "idle", 0).pixels : rig.portrait(look,!small);
        tile.getContext("2d").putImageData(new ImageData(pixels,48,48),0,0);
        document.documentElement.style.setProperty("--"+key+(small?"-sm":""), "url("+tile.toDataURL()+")");
        if (body) break;
      }
      badges.set(key,body);
    }
    return key;
  }
  function style(key,px) {
    if (!badges.has(key)) return "";
    const small = px<40 && !badges.get(key);
    const size = px<48 ? px : 48*Math.floor(px/48), margin = (px-size)/2;
    return "width:"+size+"px;height:"+size+"px;margin:"+margin+"px;background-image:var(--"+
      key+(small?"-sm":"")+");background-size:100% 100%;image-rendering:pixelated;";
  }

  function draw(ctx, look, clip, frame, x, y, flip = false, opacity = 1, effects = true) {
    if (!look || !rig) return false;
    const key = [rig.face(look), look.elite, look.captain, look.outfit, look.cape, look.gear, look.role, clip, frame, effects].join("/");
    let tile = cache.get(key);
    if (!tile) {
      const pose = rig.render(look, clip, frame, effects);
      tile = document.createElement("canvas");
      tile.width = tile.height = 48;
      tile.getContext("2d").putImageData(new ImageData(pose.pixels, 48, 48), 0, 0);
      if (cache.size >= 256) cache.delete(cache.keys().next().value);
      tile = {canvas:tile, pivot:pose.pivot};
      cache.set(key, tile);
    }
    ctx.save();
    ctx.imageSmoothingEnabled = false;
    ctx.globalAlpha *= opacity;
    ctx.translate(Math.round(x), Math.round(y));
    if (flip) ctx.scale(-1, 1);
    ctx.drawImage(tile.canvas, -tile.pivot[0], -tile.pivot[1]);
    ctx.restore();
    return true;
  }

  function actor(ctx, look, v, now, x, y, lunge, hurt, rate, reduced, accumulator, engaged = true) {
    if (!look || !rig) return false;
    const ally = look.role !== "visitor";
    const time = now + (ally ? v.uid : v.id) * 139;
    if (v.revive > 0) return draw(ctx,look,"down",3,x,y,ally,.45,false);
    const until = (Math.ceil(v.atkT * 10) / 10 - accumulator) * 1000 / rate;
    let clip = "idle", frame = 0;
    if (!reduced) {
      if (lunge > 0) {
        // Strike on the existing damage event. No new timer or combat side effects.
        clip = "attack"; frame = 4 + Math.max(0, Math.min(3, Math.floor((1-lunge)*4)));
      } else if (hurt > 0) {
        clip = "hurt"; frame = Math.max(0, Math.min(3, Math.floor((1-hurt)*4)));
      } else if (v.state === "walk") {
        clip = "walk"; frame = rig.frameAt(clip, time);
      } else if (engaged && until >= 0 && until < 333 && rate < 3) {
        clip = "attack"; frame = Math.min(3, rig.frameAt(clip, 333-until));
      } else frame = rig.frameAt(clip, time);
    }
    const direction = ally ? -1 : 1;
    if (!reduced && rate < 3 && lunge > 0) {
      const track = roster.find(entry => entry[0] === look.gear)?.[3];
      const melee = !track || ["slash","bash","sweep","fan"].includes(track);
      // Inertia for melee, recoil for ranged. Preserve the original foot anchor at rest.
      const kick = Math.round(Math.min(1,lunge*1.32)**2*(melee ? 6 : -3));
      if (melee && lunge > .5 && rate < 1) draw(ctx,look,clip,3,x-direction*3,y,ally,.22,false);
      x += direction*kick;
    } else if (!reduced && rate < 1 && hurt > 0) x -= direction*Math.round(5*hurt*hurt);
    return draw(ctx, look, clip, frame, x, y, ally, 1, !reduced && rate < 3);
  }

  function depart(ctx, ghost, t, x, now) {
    if (!ghost.look || !rig) return false;
    const running = ghost.mode === "run", clip = running ? "walk" : "down";
    const frame = rig.frameAt(clip, running ? now*1.3 : t*ghost.dur, running);
    return draw(ctx, ghost.look, clip, frame, x, ghost.y, running, 1-t*t);
  }
  function appearance(v, seed) {
    if (!rig) return null;
    if (v.look48) return rig.identity(v, seed);
    if (!appearances.has(v)) appearances.set(v, rig.identity(v, seed));
    return appearances.get(v);
  }
  // Previews use a local canvas. Only committed looks enter the shared caches.
  const previewTile = document.createElement("canvas");
  previewTile.width = previewTile.height = 48;
  function preview(canvas, look, clip, time, face = false) {
    if (!rig) return;
    const pixels = face ? rig.portrait(look) : rig.render(look, clip, rig.frameAt(clip, time, false)).pixels;
    const tile = canvas.width === 48 ? canvas : previewTile;
    tile.getContext("2d").putImageData(new ImageData(pixels,48,48),0,0);
    if (tile !== canvas) {
      const ctx = canvas.getContext("2d");
      ctx.imageSmoothingEnabled = false;
      ctx.clearRect(0,0,canvas.width,canvas.height);
      ctx.drawImage(tile,0,0,canvas.width,canvas.height);
    }
  }
  return { company:adapt?.cast, appearance, member, badge, style, actor, depart, preview, roster, hasGear: i => rig.hasGear(i), ready: () => !!rig };
}
