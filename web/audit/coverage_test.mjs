// coverage.mjs 的定向自检（issue #165）：正常走完、单个必查组中断、全部必查组中断、可选入口不存在。
//   node audit/coverage_test.mjs
import assert from 'node:assert/strict';
import { coverage, coverageLines } from './coverage.mjs';

const groups = ['a/phone', 'b/phone', 'start/phone'];
const skip = (group, what) => ({ group, scene: group.split('/')[0], vp: 'phone', at: 'map', what, broken: false });
const broke = (group, what, at = 'map') => ({ group, scene: group.split('/')[0], vp: 'phone', at, what, broken: true });

// 正常走完
let c = coverage(groups, []);
assert.equal(c.ok, true);
assert.equal(c.done, 3);
assert.match(coverageLines(c)[0], /走完 3 组，中断 0 组/);

// 可选入口不存在：记下来，不算失败
c = coverage(groups, [skip('a/phone', '没有能规划出击的敌格')]);
assert.equal(c.ok, true);
assert.equal(c.done, 3);
assert.equal(c.skipped.length, 1);

// 单个必查组中断：失败，摘要给出组和最后一步
c = coverage(groups, [broke('b/phone', '走到一半出错：boom', 'sheet:report'), broke('b/phone', '整组巡检超过 180 秒')]);
assert.equal(c.ok, false);
assert.equal(c.done, 2);
assert.equal(c.broken.length, 1, '同一组只算一次');
assert.match(coverageLines(c)[1], /b\/phone.*sheet:report.*boom/);

// 全部必查组中断
c = coverage(groups, groups.map((g) => broke(g, 'boom', '')));
assert.equal(c.ok, false);
assert.equal(c.done, 0);
assert.match(coverageLines(c)[0], /走完 0 组，中断 3 组/);

// 中断记录对不上排进去的组：也不算走完
c = coverage(groups, [broke('x/phone', 'boom')]);
assert.equal(c.ok, false);
assert.deepEqual(c.unknown, ['x/phone']);

console.log('coverage 自检通过');
