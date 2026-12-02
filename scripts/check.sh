#!/bin/bash
# 提交前的整套检查。测试和评估工具用 fast 档编译（engine/Cargo.toml），只有 WebAssembly 用 release。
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
if [ "$1" != "web" ]; then
  cd engine || exit 1
  step fmt cargo fmt --check
  # 引擎和评估工具的测试一条命令一起跑（--workspace）：分开按包跑，两边用的依赖选项不一样，
  # 引擎每换一步就要重编一遍。
  step tests cargo test --profile fast --workspace
  step golden cargo run --profile fast -p evalkit --example eval -- golden
  step tutorial cargo run --profile fast -p evalkit --example eval -- tutorial --check
  cd ../web || exit 1
  step wasm npm run wasm
else
  cd web || exit 1
fi
step tsc npx tsc --noEmit -p .
# 网页巡检的快检（docs/web-audit.md）：问题比 web/audit/baseline.json 多就失败。
# CHECK_NO_AUDIT=1 时跳过（自动检查里巡检单独跑一个只作参考的任务）。
if [ -z "$CHECK_NO_AUDIT" ]; then
  step audit node audit/run.mjs --quick
fi
echo ALLDONE
exit $fail
