#!/bin/bash
# 开合并请求前的整套检查。测试和评估工具用 fast 档编译，WebAssembly 用检查用的 wasm-check 档（engine/Cargo.toml）；
# 提交的 web/src/engine/pkg/ 仍用 release 编（在 web/ 下 npm run wasm）。
# 每项打印“名字=退出码 (秒)”，最后一行 ALLDONE；有一项不是 0 就以 1 退出。
#   scripts/check.sh          全套
#   scripts/check.sh web      只查网页（没动引擎和数据时）：类型检查和网页巡检的快检
cd "$(dirname "$0")/.." || exit 1
log=$(mktemp)
fail=0
step() {
  local name=$1 t0=$SECONDS
  shift
  "$@" >"$log" 2>&1
  local rc=$?
  if [ $rc -ne 0 ]; then
    fail=1
    tail -40 "$log"
  fi
  echo "$name=$rc ($((SECONDS - t0))s)"
}
# 美术素材注册表（art/registry.json）和磁盘上的素材文件对得上（docs/art-style.md）。
step art node scripts/art.mjs check
# 提交（和暂存）里的 WebAssembly 必须是 release 编的：检查用的快档编完会在 pkg/ 里留一个 CHECK_BUILD 标记
# （web/scripts/check_build_mark.mjs），release 编完会删掉它。
step pkg bash -c 'if git cat-file -e HEAD:web/src/engine/pkg/CHECK_BUILD 2>/dev/null || git diff --cached --name-only | grep -q "pkg/CHECK_BUILD"; then echo "提交或暂存里的 web/src/engine/pkg/ 是检查用快档编的：在 web/ 下跑 npm run wasm 用 release 重编再提交"; exit 1; fi'
# 检查用的快档 WebAssembly 会盖掉 pkg/ 里提交过的那份：检查前 pkg/ 没有改动的，检查完还原，免得被误提交。
# 检查前自己用 release 重编过（有改动）的不还原。
pkg_clean=0
if [ -z "$(git status --porcelain -- web/src/engine/pkg)" ]; then pkg_clean=1; fi
if [ "$1" != "web" ]; then
  cd engine || exit 1
  step fmt cargo fmt --check
  # 引擎和评估工具的测试一条命令一起跑（--workspace）：分开按包跑，两边用的依赖选项不一样，
  # 引擎每换一步就要重编一遍。
  step tests cargo test --profile fast --workspace
  step golden cargo run --profile fast -p evalkit --example eval -- golden
  step tutorial cargo run --profile fast -p evalkit --example eval -- tutorial --check
  cd ../web || exit 1
  step wasm npm run wasm:check
else
  cd web || exit 1
fi
step tsc npx tsc --noEmit -p .
# 巡检走查完成情况的归并（audit/coverage.mjs）的定向自检：中断能报出来、可选入口没有不算失败。
step audit-coverage node audit/coverage_test.mjs
# 网页巡检的快检（docs/web-audit.md）：问题比 web/audit/baseline.json 多就失败。
# CHECK_NO_AUDIT=1 时跳过（自动检查里巡检单独跑一个只作参考的任务）。
if [ -z "$CHECK_NO_AUDIT" ]; then
  step audit node audit/run.mjs --quick
fi
if [ $pkg_clean = 1 ]; then
  (cd .. && git checkout -q -- web/src/engine/pkg && rm -f web/src/engine/pkg/CHECK_BUILD)
fi
echo ALLDONE
exit $fail
