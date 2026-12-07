// `npm run wasm:check` 编完以后在 pkg/ 里放一个标记：这份 WebAssembly 是检查用的快档，不能提交。
// `npm run wasm`（release）编完会删掉它；`scripts/trial.mjs` 编完试玩页前查它。pkg/ 本身不进仓库（#391）。
import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const pkg = join(dirname(fileURLToPath(import.meta.url)), '../src/engine/pkg');
writeFileSync(
  join(pkg, 'CHECK_BUILD'),
  '这份 pkg 是用快档（wasm-check，不做全程序优化）编的，开发和检查用。\n试玩页要 release：在 web/ 下跑 npm run wasm，这个文件会被删掉。\n',
);
