#!/bin/bash
# 开合并请求前的检查。测试和评估工具用 fast 档编译，WebAssembly 用检查用的 wasm-check 档（engine/Cargo.toml）；
# 提交的 web/src/engine/pkg/ 仍用 release 编（在 web/ 下 npm run wasm）。
# 每项打印“名字=退出码 (秒)”，最后一行 ALLDONE；有一项不是 0 就以 1 退出。
#   scripts/check.sh          按改动挑（#214、#230）：和 origin/main 的分叉点比，加上没提交的改动，按 scripts/check_plan.mjs
#                             里的表只跑相关的几步。引擎测试按模块挑（#310）：先把全部测试编一遍，再只跑接口测试
#                             （战斗报告逐字节、分层）和改动模块相关的测试；评估冻结（#390，设计者 2026-12-07）：
#                             评估工具不跑测试、不跑评估，只在它自己或评估数据改动时和整套里编一遍（evalkit 一步）；
#                             24 小时参考轨迹每日整套里只出读数；巡检只在网页读的
#                             东西变了时跑；检查脚本自身、自动检查配置和没登记的路径跑整套
#   scripts/check.sh all      整套：全部步骤，引擎测试跑固定区的全部（快慢分区 #389，见 check_plan.mjs 的 FIXED_TESTS）
#   scripts/check.sh engine   只查引擎层：格式、固定区的全部测试、评估工具编一遍（每天在 main 上跑一次兜底：
#                             scripts/daily.mjs、.github/workflows/daily.yml；设计者 2026-12-07“每日先只跑引擎层”）
#   scripts/check.sh web      只查网页（没动引擎和数据时）：类型检查和网页巡检的快检
#   scripts/check.sh docs     只查文档：链接和格式
# 按改动挑的那一档，最后从跳过的检查里随机抽几小块抽查（spot），总用时封顶在整套的一成（见文件末尾）。
# 不管哪一档，art、pkg、whitespace（git diff --check：行尾空白、冲突标记）、docs（文档链接）都跑，都只要一两秒。
cd "$(dirname "$0")/.." || exit 1
log=$(mktemp)
fail=0
mode=${1:-auto}
base=
tests_sel=all
# 这一次检查里引擎测试编过了（按模块挑的测试或抽查前编好的），抽查就不用再看编出来的新不新。
built_mark=$(mktemp -u)
case $mode in
  all)
    steps="art pkg whitespace docs fmt tests evalkit wasm tsc audit-coverage audit"
    tests_sel=$(node scripts/check_plan.mjs --full 2>/dev/null | sed -n 4p)
    ;;
  engine)
    steps="art pkg whitespace docs fmt tests evalkit"
    tests_sel=$(node scripts/check_plan.mjs --full 2>/dev/null | sed -n 4p)
    ;;
  web) steps="art pkg whitespace docs tsc audit-coverage audit" ;;
  docs) steps="art pkg whitespace docs" ;;
  auto)
    plan=$(node scripts/check_plan.mjs) || exit 1
    steps=$(sed -n 1p <<<"$plan")
    base=$(sed -n 2p <<<"$plan")
    tests_sel=$(sed -n 3p <<<"$plan")
    fixed_sel=$(sed -n 4p <<<"$plan")
    [ -n "$tests_sel" ] || tests_sel=all
    ;;
  *) echo "不认识的档：$mode（可用：all、engine、web、docs，不写就按改动挑）"; exit 1 ;;
esac
[ -n "$tests_sel" ] || tests_sel=all
if [ -z "$base" ]; then base=$(git merge-base HEAD origin/main 2>/dev/null || git merge-base HEAD main 2>/dev/null); fi
# 手选 web、docs 时，按改动本该跑、这一档却不跑的步骤提醒一声（不拦）。
if [ "$mode" = web ] || [ "$mode" = docs ]; then
  for s in $(node scripts/check_plan.mjs 2>/dev/null | sed -n 1p); do
    [[ " $steps " == *" $s "* ]] || missing="$missing $s"
  done
  if [ -n "$missing" ]; then echo "注意：按改动还该跑$missing，$mode 这一档不跑；不确定就不写档，让它按改动挑。"; fi
fi
want() { [[ " $steps " == *" $1 "* ]]; }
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
want art && step art node scripts/art.mjs check
# 提交（和暂存）里的 WebAssembly 必须是 release 编的：检查用的快档编完会在 pkg/ 里留一个 CHECK_BUILD 标记
# （web/scripts/check_build_mark.mjs），release 编完会删掉它。
want pkg && step pkg bash -c 'if git cat-file -e HEAD:web/src/engine/pkg/CHECK_BUILD 2>/dev/null || git diff --cached --name-only | grep -q "pkg/CHECK_BUILD"; then echo "提交或暂存里的 web/src/engine/pkg/ 是检查用快档编的：在 web/ 下跑 npm run wasm 用 release 重编再提交"; exit 1; fi'
# 格式：改动里没有行尾空白和冲突标记（和分叉点比，含没提交的改动）。
if want whitespace && [ -n "$base" ]; then step whitespace git diff --check "$base" -- . ':!web/src/engine/pkg'; fi
# 文档：全部 .md 里的相对链接指向的文件都在（scripts/doc_check.mjs）。
want docs && step docs node scripts/doc_check.mjs --all
# 检查用的快档 WebAssembly 会盖掉 pkg/ 里提交过的那份：检查前 pkg/ 没有改动的，检查完还原，免得被误提交。
# 检查前自己用 release 重编过（有改动）的不还原。
pkg_clean=0
if [ -z "$(git status --porcelain -- web/src/engine/pkg)" ]; then pkg_clean=1; fi
cd engine || exit 1
want fmt && step fmt cargo fmt --check
# 引擎的测试一条命令跑（--workspace --exclude evalkit：引擎和美术出图；评估工具冻结，#390）：分开按包跑，
# 几个包用的依赖选项不一样，引擎每换一步就要重编一遍。按改动挑的（tests_sel 不是 all，#310）：先把全部测试和实验程序编一遍（编不过照样拦），
# 再只跑挑出来的测试文件（test:）、包（pkg:）和库里改动模块的单元测试（lib:，按测试名前缀过滤）。
sel_tests() {
  local targs=() pkgs=() filters=() x
  for x in $tests_sel; do
    case $x in
      test:*) targs+=(--test "${x#test:}") ;;
      pkg:*) pkgs+=("${x#pkg:}") ;;
      lib:*) filters+=("${x#lib:}") ;;
    esac
  done
  cargo test --profile fast --workspace --exclude evalkit --no-run || return
  touch "$built_mark"
  if [ ${#targs[@]} -gt 0 ]; then cargo test --profile fast --workspace --exclude evalkit "${targs[@]}" || return; fi
  for x in "${pkgs[@]}"; do cargo test --profile fast -p "$x" || return; done
  if [ ${#filters[@]} -gt 0 ]; then cargo test --profile fast -p idle_engine --lib -- "${filters[@]}" || return; fi
}
if want tests; then
  if [ "$tests_sel" = all ]; then
    step tests cargo test --profile fast --workspace --exclude evalkit
  else
    step tests sel_tests
  fi
fi
# 评估工具冻结（#390）：只编一遍（测试和实验程序），保证引擎改了接口它还编得过。
want evalkit && step evalkit cargo test --profile fast -p evalkit --no-run
cd ../web || exit 1
want wasm && step wasm npm run wasm:check
want tsc && step tsc npx tsc --noEmit -p .
# 巡检走查完成情况的归并（audit/coverage.mjs）的定向自检：中断能报出来、可选入口没有不算失败。
want audit-coverage && step audit-coverage node audit/coverage_test.mjs
# 网页巡检的快检（docs/web-audit.md）：问题比 web/audit/baseline.json 多就失败。
# CHECK_NO_AUDIT=1 时跳过（自动检查里巡检单独跑一个只作参考的任务）。
if want audit && [ -z "$CHECK_NO_AUDIT" ]; then
  step audit node audit/run.mjs --quick
fi
# 抽查（#214）：按改动跳过的检查里随机抽几小块跑，防止挑法的表漏了依赖。候选是跳过的那几步里能单独跑的小块：
# 引擎的单个测试文件、网页类型检查、单个场景的手机宽度巡检（点名场景不比基线，只拦报错和画面走不完）。
# 用时封顶：预算是整套参考用时（CHECK_FULL_SECONDS，四核机器上约 450 秒）的一成。每种块有参考用时（spot_ref，#237）：
# 放不进剩下预算的块不去试，跳到下一块（单场景巡检约 25 秒，一次大多只抽得到一块；随机走查 invariants 约 90 秒，
# 抽查里不跑）；每块最多给参考用时的两倍（也不超过剩下的），超时的记“没跑完”、不算失败。测试和整套一样带
# --workspace --exclude evalkit；引擎没编过、或编出来的比源码旧时不抽测试（时间会全花在编译上），除非 CHECK_SPOT_BUILD=1
# （自动检查里设，#310）：那样先编好（不计入预算）再抽。引擎测试按模块挑过的，没挑上的测试文件和库的全部单元测试
# 也进候选。抽到哪几块由种子定，失败时用打印的 CHECK_SEED=… 重跑同样的抽法。CHECK_SPOT=0 关掉；手选的 all、web、
# docs 三档不抽。
if [ "$mode" = auto ] && [ "${CHECK_SPOT:-1}" != 0 ]; then
  budget=$(( ${CHECK_FULL_SECONDS:-450} / 10 ))
  seed=${CHECK_SEED:-$RANDOM}
  cands=()
  # 引擎编过、且比源码新（编出来的文件比 engine/、locales/ 里最新的源文件晚）才抽测试。
  fresh() {
    local bin src
    bin=$(find "$1" -maxdepth 1 -type f -name "$2" -printf '%T@\n' 2>/dev/null | sort -n | tail -1)
    src=$(find ../engine/src ../engine/tests ../engine/content ../engine/scenes ../engine/evalkit ../engine/Cargo.toml ../engine/Cargo.lock ../locales \
      -path ../engine/evalkit/target -prune -o -type f -printf '%T@\n' 2>/dev/null | sort -n | tail -1)
    [ -n "$bin" ] && awk -v b="$bin" -v s="${src:-0}" 'BEGIN { exit !(b >= s) }'
  }
  if [ "${CHECK_SPOT_BUILD:-0}" = 1 ] && command -v cargo >/dev/null && { [ "$tests_sel" != all ] || ! want tests; }; then
    # 不计入预算：把全部测试和实验程序编好（评估工具冻结，不编），抽到哪块都不用再编。
    t0=$SECONDS
    if (cd ../engine && cargo test --profile fast --workspace --exclude evalkit --no-run) >"$log" 2>&1; then
      touch "$built_mark"
      echo "抽查：先编好引擎测试 ($((SECONDS - t0))s，不计入预算)"
    else
      fail=1
      tail -40 "$log"
      echo "抽查：编引擎测试失败"
    fi
  fi
  if [ "$tests_sel" != all ] || ! want tests; then
    if ! command -v cargo >/dev/null; then
      :
    elif [ -e "$built_mark" ] || fresh ../engine/target/fast/deps 'layers-*'; then
      # 快慢分区（#389）：只从固定区的测试里抽（快速区的测试文件默认不跑）。
      for c in $fixed_sel; do
        case $c in
          lib:*) continue ;;
        esac
        if ! want tests || [[ " $tests_sel " != *" $c "* ]]; then cands+=("$c"); fi
      done
      cands+=(lib) # 固定区库里的全部单元测试
    else
      echo "抽查：引擎测试没编过或比源码旧，不抽测试"
    fi
  fi
  if [ -d node_modules ]; then
    want tsc || cands+=(tsc)
    if ! want audit && [ -z "$CHECK_NO_AUDIT" ]; then
      for f in ../engine/scenes/*.json; do cands+=("audit:$(basename "$f" .json)"); done
    fi
  fi
  if [ ${#cands[@]} -gt 0 ]; then
    echo "抽查：种子 $seed，预算 ${budget} 秒，候选 ${#cands[@]} 块"
    spot_t0=$SECONDS
    # 每种块的参考用时（秒，2026-12-05 在四核机器上量的，编好以后）：单场景手机巡检 7～23，测试文件大多 1 秒内、
    # offline_cap 约 6、invariants 约 90，类型检查几秒。巡检按 30 记，给慢一点的机器留余地：抽了一块
    # 巡检以后剩下的预算一般放不下第二块，用来抽测试。
    spot_ref() {
      case $1 in
        test:*) echo 8 ;;
        lib) echo 20 ;;
        tsc) echo 8 ;;
        audit:*) echo 30 ;;
        *) echo 30 ;;
      esac
    }
    while read -r c; do
      left=$(( budget - (SECONDS - spot_t0) ))
      [ $left -lt 5 ] && break
      ref=$(spot_ref "$c")
      [ "$ref" -gt $left ] && continue
      [ $left -gt $(( ref * 2 )) ] && left=$(( ref * 2 ))
      t0=$SECONDS
      case $c in
        test:*) (cd ../engine && timeout "$left" cargo test --profile fast --workspace --exclude evalkit --test "${c#test:}") >"$log" 2>&1 ;;
        pkg:*) (cd ../engine && timeout "$left" cargo test --profile fast -p "${c#pkg:}") >"$log" 2>&1 ;;
        lib) (cd ../engine && timeout "$left" cargo test --profile fast -p idle_engine --lib -- $(for x in $fixed_sel; do [[ $x == lib:* ]] && echo "${x#lib:}"; done)) >"$log" 2>&1 ;;
        tsc) timeout "$left" npx tsc --noEmit -p . >"$log" 2>&1 ;;
        audit:*) timeout "$left" node audit/run.mjs --scenes "${c#audit:}" --vp phone >"$log" 2>&1 ;;
      esac
      rc=$?
      if [ $rc = 124 ]; then
        echo "抽查 $c=没跑完，超过这块的时限 ($((SECONDS - t0))s，参考用时 ${ref}s；常见就调 spot_ref)"
        continue
      fi
      if [ $rc -ne 0 ]; then
        fail=1
        tail -40 "$log"
        echo "抽查 $c 失败：挑法的表可能漏了依赖，在 scripts/check_plan.mjs 里补上；重跑同样的抽法用 CHECK_SEED=$seed"
      fi
      echo "抽查 $c=$rc ($((SECONDS - t0))s)"
    done < <(printf '%s\n' "${cands[@]}" | shuf --random-source=<(yes "$seed"))
  fi
fi
if [ $pkg_clean = 1 ]; then
  (cd .. && git checkout -q -- web/src/engine/pkg && rm -f web/src/engine/pkg/CHECK_BUILD)
fi
rm -f "$built_mark"
echo "跑了：$steps"
echo ALLDONE
exit $fail
