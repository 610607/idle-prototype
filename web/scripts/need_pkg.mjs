// 编出来的 WebAssembly 不进仓库（#391）：开发服务器和编网页之前，没有就提示先编。
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const src = join(dirname(fileURLToPath(import.meta.url)), '../src');
const missing = ['engine/pkg/idle_engine.js', 'art/pkg/artkit.js'].filter((f) => !existsSync(join(src, f)));
if (missing.length) {
  console.error(`缺编出来的 WebAssembly（web/src/${missing.join('、web/src/')}）：先在 web/ 下跑 npm run wasm:check（快档，开发用）或 npm run wasm（release，试玩页用）。`);
  process.exit(1);
}
