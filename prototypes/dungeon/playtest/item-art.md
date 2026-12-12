# 地城道具与连爆试玩

## 认得出什么

桌面和手机各用一个新档，从夜里摆宝箱玩到第 2 天。两位试玩者都认出了宝箱和钉板。桌面玩家从「施加受伤」和「带伤者陷入恐惧」两句卡面说明推断出钉板和熄火把可以搭配。试玩时熄火把要读卡名才能辨认，后来把焦黑束头加宽，补了断续的灰烟，又在 28 像素下与油灯并排核对。手机玩家选择蝎尾狮和大厅，次日能看懂守城赏金和掉落的水池。

卡面、槽位和地图共用一张图集。60 件可用物件中，50 件新绘，10 件沿用已有素材。卡包用包面徽记区分，战场按真实槽位播放反应。手牌保留名称和属性，奖励卡能直接读到核心效果。夜间各房的反应次数用深色底，点选的房间才亮金色。

[日间图录](../../../art/out/dungeon-catalog-day.png) · [夜色图录](../../../art/out/dungeon-catalog-night.png) · 桌面卡包与手牌（`repo-media/dungeon-branch/prototypes/dungeon/playtest/desktop-pack-hand.png`） · 320 像素宽的四选一（`repo-media/dungeon-branch/prototypes/dungeon/playtest/narrow-boss-choice.png`）

## 从试玩发现的改动

- 桌面玩家看见钉板触发了两次割伤，却认不出是谁追加的。现在二重身触发时，房间短暂显示「二重身 · 再结算」。在入口旁放置二重身后，已用真实进房事件重放核对。
- 手机入口靠近结算条时，终结、家具来源和实收会挤在一起。现在先给终结和来源留位置，再给实收数字找空位。390×844 下的 33 个采样帧中，172 个文字框均避开彼此及活动浮层。另在路线选中时查了 20 帧，98 个战场文字框都避开了路线。入口实测（`repo-media/dungeon-branch/prototypes/dungeon/playtest/item-finish.png`） · 四个槽位七次连爆（`repo-media/dungeon-branch/prototypes/dungeon/playtest/item-relay.webp`）
- 手机玩家打出大厅后，教学仍要求再摆一件家具。引导现在写「试用一张手牌」。打出房间牌能继续，失败操作不会跳步，刷新后保留进度。
- 四包并排时，升阶价格曾被截断。等级和价格现在分两行。在 320 和 390 像素宽的界面实际升阶，800、2,400 和买不起的 7,200 均显示完整。
- 打开房间详情后可以直接点另一张手牌。390 像素宽时能看到四张手牌，320 像素宽时能看到三张。满房的六个槽位可独立滚动到底，换掉最后一件家具。房间与手牌（`repo-media/dungeon-branch/prototypes/dungeon/playtest/phone-room-hand.png`）

## 复验

用 Chromium 检查桌面、手机竖屏和手机横屏。覆核了点击立即翻牌、领取首领、同卡连放、满房换位与收回，以及减少动态效果和 16 倍速下的反馈。岔路预演、引擎 26 项测试和仓库整套检查通过。

在 390×844、两倍像素密度、CPU 四倍降速的 Chromium 单次采样中，连续缩放的帧间隔中位数为 16.8 毫秒，P95 为 66.7 毫秒。拖图 P95 为 33.4 毫秒，16 倍速跑到首夜为 50.1 毫秒。

手机首领选择（`repo-media/dungeon-branch/prototypes/dungeon/playtest/phone-boss-choice.png`） · 满房选槽（`repo-media/dungeon-branch/prototypes/dungeon/playtest/phone-full-room.png`）

> 截图和参考图 2026-12-12 起不进仓库（#621），原样放在项目文件夹 `repo-media/dungeon-branch/` 下，路径和这里相同。
