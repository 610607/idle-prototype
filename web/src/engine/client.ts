// The only place the web client talks to the Rust engine. Everything is JSON across the wasm
// boundary; this wrapper parses it into the types in ../types.ts and owns saving and debug time.

import init, { WasmEngine } from './pkg/idle_engine.js';
import wasmUrl from './pkg/idle_engine_bg.wasm?url';
import { setBoard } from '../board';
import { setResources } from '../resources';
import type {
  CharSheet,
  RoutineView,
  ImpactView,
  Glossary,
  Balance,
  BattleReport,
  Command,
  Diagnosis,
  ContentView,
  ResourceDef,
  DryRun,
  GarrisonOption,
  SortiePreview,
  WalkPreview,
  SkirmishView,
  View,
} from '../types';

/** 分几帧算预测的两个入口（#354）；main 上旧的 WebAssembly 没有，见 `viewQuick`。 */
type QuickTide = { view_quick(): string; tide_work(secs: number): boolean };

const SAVE_KEY = 'idle-proto/v1/save';
const OFFSET_KEY = 'idle-proto/v1/time-offset';
const DEBUG_KEY = 'idle-proto/v1/debug-panel';

export interface DebugAck {
  ok: boolean;
  error?: string;
  report?: BattleReport;
}

export interface Ack {
  ok: boolean;
  error?: string;
  shape?: string;
}

function readOffset(): number {
  try {
    return Number(localStorage.getItem(OFFSET_KEY) ?? '0') || 0;
  } catch {
    return 0;
  }
}

/** Which game (`Game.generation`) each view was read from. */
const viewGen = new WeakMap<View, number>();
/** Whether two views were read from the same game (not one swapped in between: a scene, an
 *  imported save), so comparing them says what happened. */
export function sameGame(a: View, b: View): boolean {
  return viewGen.get(a) === viewGen.get(b);
}
/** The game a view was read from (`Game.generation`). */
export function gameOf(v: View): number {
  return viewGen.get(v) ?? 0;
}

export class Game {
  private engine: WasmEngine;
  /** Debug fast-forward: seconds added to the wall clock. Stored with the save. */
  offset: number;
  readonly content: ContentView;
  /** Balance numbers, for text that quotes them (never write them into components). */
  readonly balance: Balance;

  /** Goes up each time the engine underneath is swapped for another game (a scene, an imported
   *  save): views from before and after are not the same game, so nothing compares them. */
  generation = 0;

  /** The game as it was saved, before catching up to now (a loaded game only): what the player
   *  left behind, for the summary of what happened while away. */
  left: View | null = null;

  private constructor(engine: WasmEngine, offset: number, content: ContentView, balance: Balance) {
    this.engine = engine;
    this.offset = offset;
    this.content = content;
    this.balance = balance;
  }

  /** Load the engine and the saved game. Null: nothing saved yet, so the player picks how to start
   *  (`start`). `bootError` then says why a save could not be read, if there was one. */
  static async boot(): Promise<Game | null> {
    await init({ module_or_path: wasmUrl });
    Game.content = JSON.parse(WasmEngine.content()) as ContentView;
    Game.balanceJson = JSON.parse(WasmEngine.balance()) as Balance;
    // 默认的棋盘，第一个画面到之前用；之后按每个画面里这张图的（`view`）。
    setBoard(Game.balanceJson.board);
    setResources(JSON.parse(WasmEngine.resources()) as ResourceDef[]);
    // Debug entry: `?map=home` starts a new game on that fixed map (maps.json), replacing the
    // saved one; the parameter is dropped from the address so a reload keeps playing it. Static
    // hosts may drop query strings: the start screen offers the same choice in the page.
    const params = new URLSearchParams(window.location.search);
    // Debug entries (docs/debug.md): `?debug` shows the debug panel from now on (dev builds
    // always show it); `?scene=<name>` builds that scene (engine/scenes/) in place of the save.
    // Hosts that drop query strings keep a plain `#debug`.
    if (params.has('debug') || window.location.hash === '#debug') Game.setDebugPanel(true);
    const scene = params.get('scene');
    if (scene) {
      const url = new URL(window.location.href);
      url.searchParams.delete('scene');
      window.history.replaceState(null, '', url.toString());
      return Game.fromScene(scene);
    }
    const map = params.get('map');
    if (map) {
      const url = new URL(window.location.href);
      url.searchParams.delete('map');
      window.history.replaceState(null, '', url.toString());
      return Game.start(map);
    }
    let saved: string | null = null;
    try {
      saved = localStorage.getItem(SAVE_KEY);
    } catch {
      saved = null;
    }
    if (saved) {
      try {
        const g = new Game(WasmEngine.load(saved), readOffset(), Game.content, Game.balanceJson);
        g.left = g.view();
        g.tick();
        return g;
      } catch (e) {
        Game.bootError = String(e instanceof Error ? e.message : e);
      }
    }
    return null;
  }

  private static content: ContentView;
  private static balanceJson: Balance;
  /** Why the saved game could not be loaded (the start screen says so). */
  static bootError: string | null = null;

  /** The fixed map a new game's home starts on (`start.json` `home_map`). */
  static homeMap(): string {
    return WasmEngine.home_map();
  }

  /** A new game: a fixed map by id (`Game.homeMap()`), or null for the random three-map choice. */
  static start(map: string | null): Game {
    const seed = Math.floor(Math.random() * 2 ** 31);
    const now = Math.floor(Date.now() / 1000);
    const e = map ? WasmEngine.new_map(seed, now, 'web', map) : new WasmEngine(seed, now, 'web');
    const g = new Game(e, 0, Game.content, Game.balanceJson);
    Game.bootError = null;
    g.persist();
    return g;
  }

  /** Debug: a new game built from a scene (a built-in name, or a scene file's JSON text). The
   *  scene's clock may run ahead of the wall clock (a surge minutes away): the time offset
   *  makes up the difference. */
  static fromScene(scene: string): Game {
    const now = Math.floor(Date.now() / 1000);
    const g = new Game(Game.sceneEngine(scene, now), 0, Game.content, Game.balanceJson);
    g.syncClock();
    Game.bootError = null;
    g.persist();
    return g;
  }

  private static sceneEngine(scene: string, now: number): WasmEngine {
    return scene.trim().startsWith('{') ? WasmEngine.scene_json(scene, now, 'web') : WasmEngine.scene(scene, now, 'web');
  }

  /** Debug: the built-in scene names. */
  static scenes(): string[] {
    return JSON.parse(WasmEngine.scenes()) as string[];
  }

  /** Debug panel shown: dev builds and trial builds (`VITE_DEBUG_PANEL=1` at build time) always,
   *  otherwise once `?debug` was given. */
  static debugPanel(): boolean {
    if (import.meta.env.DEV || import.meta.env.VITE_DEBUG_PANEL === '1') return true;
    try {
      return localStorage.getItem(DEBUG_KEY) === '1';
    } catch {
      return false;
    }
  }

  static setDebugPanel(on: boolean): void {
    try {
      if (on) localStorage.setItem(DEBUG_KEY, '1');
      else localStorage.removeItem(DEBUG_KEY);
    } catch {
      // storage unavailable: the panel shows in dev builds only
    }
  }

  /** The engine's clock may be ahead of the wall clock (a scene, a debug skip): move the offset
   *  so the next tick does not wait for the wall clock to catch up. */
  private syncClock(): void {
    const ahead = this.engine.time() - this.now();
    if (ahead > 0) this.offset += ahead;
  }

  /** Debug: replace this game with a scene. Returns an error, or null. */
  loadScene(scene: string): string | null {
    try {
      const e = Game.sceneEngine(scene, Math.floor(Date.now() / 1000));
      this.engine.free();
      this.engine = e;
      this.generation++;
      this.offset = 0;
      this.syncClock();
      this.persist();
      return null;
    } catch (e) {
      return String(e instanceof Error ? e.message : e);
    }
  }

  /** Debug: run a debug command (`mech::scene::DebugCmd`, docs/debug.md). Not a player command:
   *  the game is marked as a debug game. A fight comes back with its report. */
  debug(cmd: object): DebugAck {
    this.tick();
    const ack = JSON.parse(this.engine.debug(JSON.stringify(cmd))) as DebugAck;
    if (ack.ok) {
      this.syncClock();
      this.persist();
    }
    return ack;
  }

  /** Debug: this game written as a scene file. */
  exportScene(): string {
    return this.engine.export_scene();
  }

  /** Drop this game and its save (back to the start screen). */
  discard(): void {
    this.engine.free();
    try {
      localStorage.removeItem(SAVE_KEY);
      localStorage.removeItem(OFFSET_KEY);
    } catch {
      // nothing saved
    }
  }

  now(): number {
    return Math.floor(Date.now() / 1000) + this.offset;
  }

  /** Catch the simulation up to now. Returns the number of new events. */
  tick(): number {
    return this.engine.advance(this.now());
  }

  view(): View {
    const v = JSON.parse(this.engine.view()) as View;
    // 格子按这张图的棋盘画（#245）：换了图，几何跟着换。
    setBoard(v.board ?? Game.balanceJson.board);
    // Locked blocks are absent; the forecast reads as empty.
    v.tide ??= [];
    viewGen.set(v, this.generation);
    return v;
  }

  /** The view without waiting for a new forecast (#354): after a command it may carry the last
   *  forecast with `tide_pending`; then play the new one on with `tideWork` and take it again. */
  viewQuick(): View {
    // 自动检查里网页用的是 main 上提交的 WebAssembly（合并请求不带 pkg），旧的没有 view_quick。
    const e = this.engine as unknown as Partial<QuickTide>;
    if (!e.view_quick) return this.view();
    const v = JSON.parse(e.view_quick.call(this.engine)) as View;
    setBoard(v.board ?? Game.balanceJson.board);
    v.tide ??= [];
    viewGen.set(v, this.generation);
    return v;
  }

  /** Play the pending forecast on by at most `secs` game seconds; true once it is done. */
  tideWork(secs: number): boolean {
    const e = this.engine as unknown as Partial<QuickTide>;
    return !e.tide_work || e.tide_work.call(this.engine, secs);
  }

  command(cmd: Command): Ack {
    this.tick();
    const ack = JSON.parse(this.engine.command(JSON.stringify(cmd))) as Ack;
    if (ack.ok) this.persist();
    return ack;
  }

  dryRun(cmd: Command): DryRun {
    this.tick();
    return JSON.parse(this.engine.dry_run(JSON.stringify(cmd))) as DryRun;
  }

  garrisonOptions(tile: number): GarrisonOption[] {
    return JSON.parse(this.engine.garrison_options(tile)) as GarrisonOption[];
  }

  /** op: undefined = current setup, null = nobody, number = that operative. */
  previewSurge(tile: number, op: number | null | undefined): BattleReport | null {
    const code = op === undefined ? -1 : op === null ? 0 : op;
    return JSON.parse(this.engine.preview_surge(tile, code)) as BattleReport | null;
  }

  /** 出击预演: what a `sortie` with these anchors would do now (filled-in route, each tile, closure,
   *  waiting at home, other squads' locks; for `repeat` the laps run ahead). */
  previewSortie(squad: number, anchors: number[], repeat: boolean): SortiePreview {
    return JSON.parse(this.engine.preview_sortie(squad, JSON.stringify(anchors), repeat)) as SortiePreview;
  }

  /** 小地图走路预演：点 `cell` 以后小队一格一格走过哪几格、在哪一格停下开打（没进门时 `cell` 是入口）。 */
  previewWalk(cell: number): WalkPreview {
    // main 上旧的 WebAssembly 没有这个入口（合并后才重编）：那时不播走路，直接走。
    const e = this.engine as unknown as { preview_walk?: (cell: number) => string };
    return e.preview_walk ? (JSON.parse(e.preview_walk(cell)) as WalkPreview) : { ok: false, path: [] };
  }

  /** 小地图原地等一回合会打的仗的战报（引擎 `wait_fights`）；旧的 WebAssembly 没有这个入口时是空的。 */
  waitFights(): BattleReport[] {
    const e = this.engine as unknown as { wait_fights?: () => string };
    return e.wait_fights ? (JSON.parse(e.wait_fights()) as BattleReport[]) : [];
  }

  /** 小地图走一趟路上每一仗的完整战报（引擎 `walk_fights`，开打时播放）。旧的 WebAssembly 没有时给空的。 */
  walkFights(cell: number): BattleReport[] {
    const e = this.engine as unknown as { walk_fights?: (cell: number) => string };
    return e.walk_fights ? (JSON.parse(e.walk_fights(cell)) as BattleReport[]) : [];
  }

  /** 小地图走一趟以后的样子（引擎 `walk_after`）：走完、打完站在哪、每人剩多少血、打掉了哪几组。旧的
   *  WebAssembly 没有这个入口时给 null。 */
  walkAfter(cell: number): SkirmishView | null {
    const e = this.engine as unknown as { walk_after?: (cell: number) => string };
    return e.walk_after ? (JSON.parse(e.walk_after(cell)) as SkirmishView | null) : null;
  }

  /** 角色定义的人物页（引擎 `character`，#378）；旧的 WebAssembly 没有这个入口、或不是角色时给 null。 */
  character(def: string): CharSheet | null {
    const w = WasmEngine as unknown as { character?: (def: string) => string };
    return w.character ? (JSON.parse(w.character(def)) as CharSheet | null) : null;
  }

  /** 本局套路: the reactions this cycle can set off, what is half there, marks for offers and candidates. */
  routine(): RoutineView {
    return JSON.parse(this.engine.routine()) as RoutineView;
  }

  /** 研究三选一每张牌对现在的队伍有什么影响 (engine `client/impact.rs`); empty without offers. */
  /** 词条 (engine `client/glossary.rs`): every card's content, and which tags someone can give. */
  glossary(): Glossary {
    return JSON.parse(this.engine.glossary()) as Glossary;
  }

  researchImpact(): ImpactView {
    return JSON.parse(this.engine.research_impact()) as ImpactView;
  }

  report(id: number): BattleReport | null {
    return JSON.parse(this.engine.report(id)) as BattleReport | null;
  }

  /** The diagnosis behind report `id`: kept with its event, so still there once the replay is gone. */
  reportDiagnosis(id: number): Diagnosis | null {
    return JSON.parse(this.engine.report_diagnosis(id)) as Diagnosis | null;
  }

  tripBattle(squad: number, tile: number): BattleReport | null {
    return JSON.parse(this.engine.trip_battle(squad, tile)) as BattleReport | null;
  }

  persist(): void {
    try {
      localStorage.setItem(SAVE_KEY, this.engine.save());
      localStorage.setItem(OFFSET_KEY, String(this.offset));
    } catch {
      // Storage can be unavailable (private mode); the game still runs in memory.
    }
  }

  exportSave(): string {
    return this.engine.save();
  }

  importSave(text: string): string | null {
    try {
      const e = WasmEngine.load(text.trim());
      this.engine.free();
      this.engine = e;
      this.generation++;
      this.tick();
      this.persist();
      return null;
    } catch (e) {
      return String(e instanceof Error ? e.message : e);
    }
  }

  /** Debug: jump the clock forward. Offline catch-up runs the same discrete-event path. */
  skip(seconds: number): number {
    this.offset += seconds;
    const n = this.tick();
    this.persist();
    return n;
  }
}
