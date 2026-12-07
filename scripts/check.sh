#!/bin/bash
# 开合并请求前的检查。测试和评估工具用 fast 档编译，WebAssembly 用检查用的 wasm-check 档（engine/Cargo.toml）；
# 编出来的 WebAssembly（web/src/engine/pkg/、web/src/art/pkg/）不进仓库（#391）：网页的检查前先编快档（wasm 一步）。
# 每项打印“名字=退出码 (秒)”，最后一行 ALLDONE；有一项不是 0 就以 1 退出。
#   scripts/check.sh          按改动挑（#214、#230）：和 origin/main 的分叉点比，加上没提交的改动，按 scripts/check_plan.mjs
#                             里的表只跑相关的几步。引擎测试按模块挑（#310）：先把全部测试和实验程序做一遍类型检查
#                             （cargo check，#412），再只编、只跑接口测试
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
  web) steps="art pkg whitespace docs wasm tsc audit-coverage audit" ;;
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
# 编出来的 WebAssembly 不进仓库（#391，.gitignore）：提交和暂存里不能有 web/src/engine/pkg/、web/src/art/pkg/。
want pkg && step pkg bash -c 'if [ -n "$(git ls-files -- web/src/engine/pkg web/src/art/pkg)" ]; then echo "web/src/engine/pkg/ 或 web/src/art/pkg/ 被加进了仓库：编出来的 WebAssembly 不进仓库，git rm -r --cached 去掉"; exit 1; fi'
# 格式：改动里没有行尾空白和冲突标记（和分叉点比，含没提交的改动）。
if want whitespace && [ -n "$base" ]; then step whitespace git diff --check "$base" -- . ':!web/src/engine/pkg'; fi
# 文档：全部 .md 里的相对链接指向的文件都在（scripts/doc_check.mjs）。
want docs && step docs node scripts/doc_check.mjs --all
# 检查用的 WebAssembly 编到单独的目录（engine/target/web，#412），不抢测试的目录锁，和引擎测试同时编，
# 结果在测试那几步之后报。
if want wasm; then
  wasm_log=$(mktemp)
  wasm_t0=$SECONDS
  (cd web && npm run wasm:check) >"$wasm_log" 2>&1 &
  wasm_pid=$!
fi
cd engine || exit 1
want fmt && step fmt cargo fmt --check
# 引擎的测试一条命令跑（--workspace --exclude evalkit：引擎和美术出图；评估工具冻结，#390）：分开按包跑，
# 几个包用的依赖选项不一样，引擎每换一步就要重编一遍。按改动挑的（tests_sel 不是 all，#310）：先把全部测试和实验程序
# 做一遍类型检查（cargo check --all-targets，从零约 20 秒；编不过照样拦，#412），再只编、只跑挑出来的测试文件（test:）、
# 包（pkg:）和库里改动模块的单元测试（lib:，按测试名前缀过滤）。没挑上的不编：从零全编要三四分钟。
sel_tests() {
  local targs=() pkgs=() filters=() x
  for x in $tests_sel; do
    case $x in
      test:*) targs+=(--test "${x#test:}") ;;
      pkg:*) pkgs+=("${x#pkg:}") ;;
      lib:*) filters+=("${x#lib:}") ;;
    esac
  done
  cargo check --profile fast --workspace --exclude evalkit --all-targets || return
  touch "$built_mark"
  if [ ${#targs[@]} -gt 0 ]; then cargo test --profile fast --workspace --exclude evalkit "${targs[@]}" || return; fi
  for x in "${pkgs[@]}"; do cargo test --profile fast -p "$x" || return; done
  if [ ${#filters[@]} -gt 0 ]; then
    cargo test --profile fast -p idle_engine --lib -- "${filters[@]}" || return
    touch "$built_mark.lib"
  fi
}
if want tests; then
  if [ "$tests_sel" = all ]; then
    step tests cargo test --profile fast --workspace --exclude evalkit
  else
    step tests sel_tests
  fi
fi
# 评估工具冻结（#390）：只做类型检查（测试和实验程序），保证引擎改了接口它还编得过。
want evalkit && step evalkit cargo check --profile fast -p evalkit --all-targets
cd ../web || exit 1
if want wasm; then
  wait "$wasm_pid"
  rc=$?
  if [ $rc -ne 0 ]; then
    fail=1
    tail -40 "$wasm_log"
  fi
  echo "wasm=$rc ($((SECONDS - wasm_t0))s，和引擎测试同时编)"
  rm -f "$wasm_log"
fi
want tsc && step tsc npx tsc --noEmit -p .
# 基本部件的棘轮（docs/ui-kit.md）：页面里散写的部件类名只许变少。不用编，跟着类型检查一起跑。
want tsc && step kit-ratchet node audit/kit_ratchet.mjs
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
# --workspace --exclude evalkit；抽到的测试先编好再计时（编的时间不计入预算，#412），一次最多编 CHECK_SPOT_BUILDS 块
# （默认 3）；库的单元测试从零编要一分多钟，这一次没编过就不抽。这一次没碰引擎、编出来的又比源码旧时不抽测试
# （时间会全花在编译上），除非 CHECK_SPOT_BUILD=1（自动检查里设，#310；那里有 target 的缓存，编起来快）。引擎测试按模块挑过的，没挑上的测试文件和库的全部单元测试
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
  if [ "$tests_sel" != all ] || ! want tests; then
    if ! command -v cargo >/dev/null; then
      :
    elif [ -e "$built_mark" ] || [ "${CHECK_SPOT_BUILD:-0}" = 1 ] || fresh ../engine/target/fast/deps 'layers-*'; then
      # 快慢分区（#389）：只从固定区的测试里抽（快速区的测试文件默认不跑）。
      for c in $fixed_sel; do
        case $c in
          lib:*) continue ;;
        esac
        if ! want tests || [[ " $tests_sel " != *" $c "* ]]; then cands+=("$c"); fi
      done
      # 固定区库里的全部单元测试
      if [ -e "$built_mark.lib" ] || [ "${CHECK_SPOT_BUILD:-0}" = 1 ]; then cands+=(lib); fi
    else
      echo "抽查：引擎测试没编过或比源码旧，不抽测试"
    fi
  fi
  if [ -d node_modules ]; then
    # 没编过 WebAssembly 的（它不进仓库，#391）抽不了类型检查和巡检。
    if [ -f src/engine/pkg/idle_engine.js ] && [ -f src/art/pkg/artkit.js ]; then want tsc || cands+=(tsc); fi
    if ! want audit && [ -z "$CHECK_NO_AUDIT" ] && [ -f src/engine/pkg/idle_engine.js ]; then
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
    spot_builds=${CHECK_SPOT_BUILDS:-3}
    while read -r c; do
      # 抽到的引擎测试先编好，编的时间不计入预算。
      case $c in
        test:* | pkg:* | lib)
          [ "$spot_builds" -le 0 ] && continue
          spot_builds=$((spot_builds - 1))
          t0=$SECONDS
          case $c in
            test:*) (cd ../engine && cargo test --profile fast --workspace --exclude evalkit --test "${c#test:}" --no-run) >"$log" 2>&1 ;;
            pkg:*) (cd ../engine && cargo test --profile fast -p "${c#pkg:}" --no-run) >"$log" 2>&1 ;;
            lib) (cd ../engine && cargo test --profile fast -p idle_engine --lib --no-run) >"$log" 2>&1 ;;
          esac
          rc=$?
          spot_t0=$((spot_t0 + SECONDS - t0))
          if [ $rc -ne 0 ]; then
            fail=1
            tail -40 "$log"
            echo "抽查 $c 编不过"
            continue
          fi
          ;;
      esac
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
rm -f "$built_mark" "$built_mark.lib"
echo "跑了：$steps"
echo ALLDONE
exit $fail
