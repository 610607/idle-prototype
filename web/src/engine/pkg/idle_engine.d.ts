/* tslint:disable */
/* eslint-disable */

export class WasmEngine {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Catch up to `now`; returns how many new events happened.
     */
    advance(now: number): number;
    static balance(): string;
    command(json: string): string;
    static content(): string;
    /**
     * Debug: run a debug command (`mech::scene::DebugCmd` as JSON); returns the ack JSON.
     */
    debug(json: string): string;
    dry_run(json: string): string;
    /**
     * Debug: this game written as a scene file.
     */
    export_scene(): string;
    garrison_options(tile: number): string;
    /**
     * 词条（`Engine::glossary`），JSON。
     */
    glossary(): string;
    /**
     * The map a new game's home starts on (`start.json` `home_map`).
     */
    static home_map(): string;
    static load(save: string): WasmEngine;
    constructor(seed: number, now: number, device: string);
    /**
     * A new game on a fixed map (`maps.json` id, e.g. `tutorial`).
     */
    static new_map(seed: number, now: number, device: string, map: string): WasmEngine;
    /**
     * Parse-check a command without running it (lets the client validate saved macros).
     */
    static parse_command(json: string): boolean;
    /**
     * 出击预演 (`Engine::preview_sortie`), as JSON. `anchors_json` is the anchors as a JSON
     * array of tile indices.
     */
    preview_sortie(squad: number, anchors_json: string, repeat: boolean): string;
    /**
     * `op`: -1 = current setup, 0 = nobody, otherwise an operative id.
     */
    preview_surge(tile: number, op: number): string;
    /**
     * 小地图走路预演 (`Engine::preview_walk`), as JSON.
     */
    preview_walk(cell: number): string;
    report(id: number): string;
    /**
     * The diagnosis behind report `id`, kept with its event after the replay is gone.
     */
    report_diagnosis(id: number): string;
    /**
     * 研究三选一每张牌对现在的队伍有什么影响（`Engine::research_impact`），JSON。
     */
    research_impact(): string;
    /**
     * The resource table, as JSON (`Engine::resources_json`).
     */
    static resources(): string;
    revision(): number;
    /**
     * 本局套路（`Engine::routine`），JSON。
     */
    routine(): string;
    save(): string;
    /**
     * Debug: a built-in scene (`engine/scenes/<name>.json`, docs/debug.md) at `now`.
     */
    static scene(name: string, now: number, device: string): WasmEngine;
    /**
     * Debug: a scene from its JSON (an exported or hand-written scene file).
     */
    static scene_json(json: string, now: number, device: string): WasmEngine;
    /**
     * Debug: the built-in scene names, as a JSON array.
     */
    static scenes(): string;
    /**
     * Play the pending forecast on by at most `secs` game seconds; true once it is done
     * (`Engine::tide_work`).
     */
    tide_work(secs: number): boolean;
    time(): number;
    trip_battle(squad: number, tile: number): string;
    view(): string;
    /**
     * The view without waiting for a new forecast (#354, `Engine::view_json_quick`): it may carry
     * the last forecast and `tide_pending`; then call `tide_work` from frame to frame.
     */
    view_quick(): string;
    /**
     * 小地图原地等一回合会打的仗的战报 (`Engine::wait_fights`), as JSON.
     */
    wait_fights(): string;
    /**
     * 小地图走一趟以后的样子 (`Engine::walk_after`), as JSON (`null` when it cannot go).
     */
    walk_after(cell: number): string;
    /**
     * 小地图走一趟路上每一仗的战报 (`Engine::walk_fights`), as JSON.
     */
    walk_fights(cell: number): string;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_wasmengine_free: (a: number, b: number) => void;
    readonly wasmengine_advance: (a: number, b: number) => number;
    readonly wasmengine_balance: () => [number, number];
    readonly wasmengine_command: (a: number, b: number, c: number) => [number, number];
    readonly wasmengine_content: () => [number, number];
    readonly wasmengine_debug: (a: number, b: number, c: number) => [number, number];
    readonly wasmengine_dry_run: (a: number, b: number, c: number) => [number, number];
    readonly wasmengine_export_scene: (a: number) => [number, number];
    readonly wasmengine_garrison_options: (a: number, b: number) => [number, number];
    readonly wasmengine_glossary: (a: number) => [number, number];
    readonly wasmengine_home_map: () => [number, number];
    readonly wasmengine_load: (a: number, b: number) => [number, number, number];
    readonly wasmengine_new: (a: number, b: number, c: number, d: number) => number;
    readonly wasmengine_new_map: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly wasmengine_parse_command: (a: number, b: number) => number;
    readonly wasmengine_preview_sortie: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly wasmengine_preview_surge: (a: number, b: number, c: number) => [number, number];
    readonly wasmengine_preview_walk: (a: number, b: number) => [number, number];
    readonly wasmengine_report: (a: number, b: number) => [number, number];
    readonly wasmengine_report_diagnosis: (a: number, b: number) => [number, number];
    readonly wasmengine_research_impact: (a: number) => [number, number];
    readonly wasmengine_resources: () => [number, number];
    readonly wasmengine_revision: (a: number) => number;
    readonly wasmengine_routine: (a: number) => [number, number];
    readonly wasmengine_save: (a: number) => [number, number];
    readonly wasmengine_scene: (a: number, b: number, c: number, d: number, e: number) => [number, number, number];
    readonly wasmengine_scene_json: (a: number, b: number, c: number, d: number, e: number) => [number, number, number];
    readonly wasmengine_scenes: () => [number, number];
    readonly wasmengine_tide_work: (a: number, b: number) => number;
    readonly wasmengine_time: (a: number) => number;
    readonly wasmengine_trip_battle: (a: number, b: number, c: number) => [number, number];
    readonly wasmengine_view: (a: number) => [number, number];
    readonly wasmengine_view_quick: (a: number) => [number, number];
    readonly wasmengine_wait_fights: (a: number) => [number, number];
    readonly wasmengine_walk_after: (a: number, b: number) => [number, number];
    readonly wasmengine_walk_fights: (a: number, b: number) => [number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
