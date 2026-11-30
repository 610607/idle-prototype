// Screenshots of debug scenes (docs/debug.md): serves the app with vite, opens `?scene=<name>`
// for every built-in scene (or the ones named) in a fresh phone-sized page, and saves one PNG per
// scene. Page errors and console errors are printed and make the exit code 1.
//
//   node scripts/scene_shots.mjs <out-dir> [scene …] [--port 5344] [--size 390x844] [--debug]
//                                [--click <selector> | --fill <selector>=<text>]… [--suffix <text>]
//
// `--debug` also opens the debug panel before the shot. Each `--click <selector>` clicks and each
// `--fill <selector>=<text>` types into a Playwright selector before the shot, in the order given;
// `--suffix` goes into the file names. Run `npm run wasm` first when the engine changed (the
// scenes are compiled into the WebAssembly).
import { createRequire } from 'node:module';
import { mkdirSync, readdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';

const { chromium } = createRequire(import.meta.url)('playwright');
const args = process.argv.slice(2);
const flag = (name, dflt) => {
  const k = args.indexOf(name);
  if (k < 0) return dflt;
  const v = args[k + 1];
  args.splice(k, 2);
  return v;
};
const port = Number(flag('--port', '5344'));
const [w, h] = flag('--size', '390x844').split('x').map(Number);
// Steps in the order given: ['click', selector] or ['fill', selector, text].
const steps = [];
for (let k = 0; k < args.length; ) {
  if (args[k] === '--click' || args[k] === '--fill') {
    const v = args[k + 1] ?? '';
    if (args[k] === '--click') steps.push(['click', v]);
    else {
      const eq = v.lastIndexOf('=');
      steps.push(['fill', v.slice(0, eq), v.slice(eq + 1)]);
    }
    args.splice(k, 2);
  } else k++;
}
const suffix = flag('--suffix', '');
const k = args.indexOf('--debug');
const panel = k >= 0;
if (panel) args.splice(k, 1);
const out = args.shift();
if (!out) {
  console.error('usage: node scripts/scene_shots.mjs <out-dir> [scene …] [--port 5344] [--size 390x844] [--debug] [--click <selector> | --fill <selector>=<text>]… [--suffix <text>]');
  process.exit(2);
}
const web = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const scenes = args.length
  ? args
  : readdirSync(join(web, '../engine/scenes'))
      .filter((f) => f.endsWith('.json'))
      .map((f) => f.slice(0, -5))
      .sort();
mkdirSync(out, { recursive: true });

const server = await createServer({ root: web, logLevel: 'error', server: { port, strictPort: true } });
await server.listen();
const browser = await chromium.launch();
let bad = 0;
try {
  for (const name of scenes) {
    const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 1 });
    const page = await ctx.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    page.on('console', (m) => {
      if (m.type() === 'error') errors.push(m.text());
    });
    await page.goto(`http://localhost:${port}/?scene=${encodeURIComponent(name)}${panel ? '&debug' : ''}`);
    await page.waitForSelector('.app', { timeout: 30_000 }).catch((e) => errors.push(String(e)));
    await page.waitForTimeout(1500);
    if (panel) {
      await page.click('.debug-fab').catch((e) => errors.push(String(e)));
      await page.waitForTimeout(300);
    }
    for (const [what, sel, text] of steps) {
      const done = what === 'click' ? page.click(sel, { timeout: 5000 }) : page.fill(sel, text, { timeout: 5000 });
      await done.catch((e) => errors.push(String(e)));
      await page.waitForTimeout(400);
    }
    const file = join(out, `${name}${suffix}.png`);
    await page.screenshot({ path: file });
    console.log(`${name}: ${file}${errors.length ? `\n  errors:\n  ${errors.join('\n  ')}` : ''}`);
    if (errors.length) bad = 1;
    await ctx.close();
  }
} finally {
  await browser.close();
  await server.close();
}
process.exit(bad);
