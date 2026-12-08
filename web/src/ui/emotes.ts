// 小镇头顶的表情泡（#499 画的，24×24，自带泡和左下角的小尖）：镇上一件事按碰面那一行（`reactions.json`
// 的 id）或事的种类挑一个；没有对应的图就还是画字的小气泡。只是画面上的对照，不影响规则。
const urls = import.meta.glob('../assets/town/emote-*.png', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;

/** 表情泡的图（`fight`、`steal`……），没有这张图时是 undefined。 */
export function emote(id: string | undefined): string | undefined {
  return id ? urls[`../assets/town/emote-${id}.png`] : undefined;
}

/** 碰面那一行 → 发起的人（a）和对象（b）头上各冒什么。 */
const BY_ROW: Record<string, { a?: string; b?: string }> = {
  arrest: { a: 'chain', b: 'alert' },
  steal: { a: 'steal' },
  calm: { a: 'heart', b: 'heart' },
  quarrel: { a: 'anger', b: 'anger' },
  haggle: { a: 'coin', b: 'coin' },
  drink: { a: 'drunk', b: 'drunk' },
  cards: { a: 'cards', b: 'cards' },
  sing: { a: 'song', b: 'heart' },
  // 旁观（#521）：`a` 是看见的人
  guard_joins: { a: 'alert' },
  see_attack: { a: 'anger' },
  see_theft: { a: 'chain', b: 'alert' },
  see_pickpocket: { a: 'chain', b: 'alert' },
  see_brawl: { a: 'anger' },
  see_sing: { a: 'heart' },
};
/** 没有对应的行时按事的种类。 */
const BY_KIND: Record<string, { a?: string; b?: string }> = {
  trade: { a: 'coin', b: 'coin' },
  rumor: { a: 'alert' },
  doubt: { a: 'doubt' },
};

/** 一件事两边头上的表情泡（图的地址；没有的一边是 undefined）。 */
export function chatEmotes(row: string | undefined, kind: string): { a?: string; b?: string } {
  const e = (row && BY_ROW[row]) || BY_KIND[kind] || {};
  return { a: emote(e.a), b: emote(e.b) };
}
