const CUE_COLORS = {
    fire:"#ff7b36", poison:"#b5ed55", dark:"#d29aff", blade:"#93eaff",
    bite:"#fc6380", claw:"#ff9a69", impact:"#ffe29b", ring:"#73eeff",
    spark:"#ffca65", boom:"#ff7734", bolt:"#8bcaff", holy:"#fff5a2",
    heal:"#73ffc7", stars:"#ffd670", smoke:"#a198cb", gem:"#eb88ff", skull:"#c5abff"
};
// One visual clock per cue. It has no access to the battle model or its RNG.
function drawCue(c, key, x, y, k, scale = 1, flip = false) {
  if (k < 0 || k >= 1) return;
  const kind = key.slice(3), color = CUE_COLORS[kind] || "#ffe497";
  c.save();
  c.translate(Math.round(x), Math.round(y));
  c.scale(flip ? -scale : scale, scale);
  c.globalAlpha = Math.min(1, (1-k)*2);
  const dot = (u,v,w,h,col) => {
    c.fillStyle=col;
    c.fillRect(Math.round(u),Math.round(v),w,h);
  };
  if (k<.28 && ["impact","claw","blade","bite"].includes(kind)) {
    const r = Math.ceil(8*(1-k/.28));
    for(let i=-r;i<=r;i++) {
      dot(i,-i,2,2,color);
      dot(i*.5,i*.5,2,2,"#fff8cb");
    }
    dot(-1,-1,4,4,"#fff");
  }
  if (kind === "claw" || kind === "blade" || kind === "bite") {
    const count = kind === "claw" ? 3 : 1;
    for(let i=0;i<count;i++) for(let j=0;j<13;j++){
      const a = k*1.65-j*.047;
      if(a<0 || a>1)continue;
      const u=-12+25*a+i*4,v=-15+27*a*a-i*3;
      dot(u,v,3,3,color);
      dot(u,v,2,1,"#fff9e2");
      if(kind==="bite")dot(u,-v,2,2,color);
    }
  } else if (kind === "ring" || kind === "boom") {
    const r=6+22*Math.sqrt(k);
    for(let i=0;i<48;i++){
      const a=i*Math.PI/24;
      dot(Math.cos(a)*r,Math.sin(a)*r*.53,3,2,i%3?color:"#fff");
    }
  }
  const n=kind==="impact"?5:9;
  for(let i=0;i<n;i++){
    const a=(i+.35)*Math.PI*2/n, r=(3+18*(1-(1-k)**3))*(i%2?1:.7);
    let u=Math.cos(a)*r, v=Math.sin(a)*r;
    if(["heal","fire","stars","smoke","poison"].includes(kind))v-=k*17;
    const w=k<.42?2:1;
    dot(u-1,v-1,w+1,w+1,color);
    if(i%3===0 && kind!=="impact"){
      dot(u-3,v,6,1,color);
      dot(u,v-3,1,6,color);
    }
    dot(u,v,w,w,"#fffadf");
  }
  c.restore();
}

// A separate foreground row follows the victim's feet, even between walk frames.
function springSpikes(c, x, y, k) {
  const h = Math.round(17 * Math.min(1,k*6,(1-k)*2));
  for(let i=0;i<4;i++){
    const u=Math.round(x)+i*6-5;
    for(let j=0;j<h;j++){
      const w=Math.floor(2*j/h);
      c.fillStyle="#251833"; c.fillRect(u-w-1,y-h+j,2*w+3,1);
      c.fillStyle=j<h*.35?"#ffffff":"#b9deff"; c.fillRect(u-w,y-h+j,w+1,1);
      c.fillStyle="#786ca3"; c.fillRect(u+1,y-h+j,w,1);
    }
  }
}
