// 巡检走完了多少（issue #165）：画面组排了哪些、哪些中断了、哪些可选入口不存在。
// 视觉问题和走查完成情况分开报：必查的画面组因为异常、超时、看门狗中断而没走完，命令以非零退出；
// 场景里本来就没有的可选入口（没有能规划出击的敌格、地块没有详情面板之类）只记下来，不算失败。
//
// 走查里的每一条记录：{ group, scene, vp, at, what, broken }。group 是画面组的键（“场景/视口”）。

/** 归并：groups 是排进队列的画面组键，notes 是走查记录。 */
export function coverage(groups, notes) {
  const broken = new Map();
  const skipped = [];
  for (const n of notes) {
    if (n.broken) {
      // 同一组可能记了几条（看门狗关页面后，组里的 catch 又记一条）：只留第一条，它是最先发生的。
      if (!broken.has(n.group)) broken.set(n.group, n);
    } else skipped.push(n);
  }
  const unknown = [...broken.keys()].filter((g) => !groups.includes(g));
  return {
    total: groups.length,
    done: groups.filter((g) => !broken.has(g)).length,
    broken: [...broken.values()],
    skipped,
    // 中断记录对不上任何排进去的组：也算没走完（别让它悄悄被忽略）。
    unknown,
    ok: broken.size === 0,
  };
}

/** 摘要里的几行。 */
export function coverageLines(c) {
  const lines = [`画面组 ${c.total} 组：走完 ${c.done} 组，中断 ${c.broken.length} 组；可选入口没有的 ${c.skipped.length} 处。`];
  for (const n of c.broken) lines.push(`- 中断 ${n.group}　最后一步 ${n.at || '（开始前）'}：${n.what}`);
  return lines;
}
