# 角色比例试稿

对应 dungeon 的美术样张，参照提交 a6dc41f。只做静态比较，不接入游戏。打开生成的 `out/index.html`，点任一角色可单独比较三稿和现版。勾选“固定现版剑士”时战场与横排使用原有待机首帧，单角色详情仍保留各稿。页面不联网。

在上级 `art-draft/court48` 目录运行以下命令。

```sh
npm ci --ignore-scripts
cd proportions
sha256sum -c sources.sha256
node bake.cjs
# 可选，需 Playwright 和 Chromium，可用 CHROME 指定浏览器路径
node check.cjs
```

## 生成记录

三批原图、请求文本、图片输入顺序和当时的战场背景保存在 src。原图带透明通道。第一批 request.json 用 novice.png 和 treasury.png 生成 abc.png。compact.json、tall.json 各自引用 abc.png。保留所有未选行。提示词描述目标比例，实际绘制存在偏差，比较页头身比按剑士发顶至下巴估算。

| 试稿 | 剑士 | 骷髅兵 | 火狐 | 月蛾妖精 | 鼠王 |
| --- | --- | --- | --- | --- | --- |
| A | compact 下 | abc 上 | abc 上 | abc 上 | abc 上 |
| B | compact 上 | abc 中 | abc 中 | compact 上 | abc 中 |
| C | abc 下 | tall | tall | tall | tall |

同一角色三稿共用一套调色板，按透明边界等比采样到 48×48，底边对齐，保留两行透明像素。没有逐张手改五官。原图、选行和脚本是复现起点。out/sheet.png 最后一行是现版参照，未经过新调色。

战场为 390 像素宽界面的静态排布模拟，取中间 312×128 的战斗区域，复用走廊、钉板和编队位置。现行小怪缩放取自 web/ui/stage.js 的窄屏分支，86% 和 100% 用来检视同一组位置上轮廓的重叠程度。数值、动作和战斗逻辑均未改动。

## 保留现版怪物的反向试稿

`out/hero.html` 只替换剑士。左起依次为游戏现版和四种重绘。原始请求见 `src/hero.json`，参考顺序为怪物母图、现版剑士动作表。四张重绘同时改变了脸型、发束、装备和比例，不能单独用来判断头身比。仅作存档，未替换纸娃娃和动作。

如需核对第一卷的画风，在 court48 目录执行下列命令。最后一步使用与 check.cjs 相同的 Playwright 环境。

```sh
npm run build
node proportions/bake.cjs
node proportions/lineage.cjs
```

`out/lineage.png` 并排展示第一卷头像、第一卷全身、游戏现版、上轮 B 稿。前三列取自已有的图。第一卷的参考顺序记录在 `prompts/v1/requests.json`。剑士的 m3 同时参考 p3 和 m1，怪物的 m1 参考 p1。后来 treasury 将独立的怪物图集直接切成精灵，鼠王的物种外观、骷髅兵的装备都发生过变化。检查新图先看同一个角色能否与原头像对应，再比较比例。
