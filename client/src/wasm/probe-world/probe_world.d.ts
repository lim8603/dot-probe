/* tslint:disable */
/* eslint-disable */

/**
 * The straight line from `from` to `to` as a cubic whose two inner control
 * points can be moved: a straight link made ready to bend freely.
 */
export function curveBendableLine(from_x: number, from_y: number, to_x: number, to_y: number): any;

/**
 * A link's curve length and tightest radius, `{ length, minRadius }` in
 * metres, `minRadius` null where it does not bend. Throws the rule the curve
 * breaks when it is not one a link may have.
 */
export function curveFacts(trajectory: any): any;

/**
 * The headings a link's curve leaves its start and arrives at its end with,
 * `{ start, end }` in radians. Throws the rule the curve breaks when it is
 * not one a link may have.
 */
export function curveHeadings(trajectory: any): any;

/**
 * The curve that joins `from`, heading `start_heading`, to `to`, heading
 * `end_heading`, straight at both ends: a lane change between parallel lanes.
 */
export function curveJoining(from_x: number, from_y: number, start_heading: number, to_x: number, to_y: number, end_heading: number): any;

/**
 * A link's curve as a polyline that strays from it by at most `tolerance_m`,
 * flat `[x0, y0, x1, y1, …]` in metres from start to end. Throws the rule the
 * curve breaks when it is not one a link may have.
 */
export function curvePolyline(trajectory: any, tolerance_m: number): Float64Array;

/**
 * The same curve driven the other way: the shape of a link's reverse twin.
 */
export function curveReversed(trajectory: any): any;

/**
 * A corner rounded off: the curve from where a link arriving at `corner`
 * heading `heading_in` is set back, to where the link leaving it heading
 * `heading_out` is, bending no tighter than `radius`, with `transition`
 * metres at each end over which its curvature grows from zero (0 = an exact
 * arc). `{ trajectory, setback }`, the setback in metres from the corner along
 * each link; `undefined` when the links do not turn or turn back.
 */
export function curveRoundedCorner(corner_x: number, corner_y: number, heading_in: number, heading_out: number, radius: number, transition: number): any;

/**
 * The curve moved, turned and scaled as one onto new ends: what a link's
 * curve does when a node it joins moves. `undefined` when either pair of ends
 * is one point. The curve is not checked: one already off its nodes follows
 * all the same, and the save says what is wrong with it.
 */
export function curveWithEnds(trajectory: any, from_x: number, from_y: number, to_x: number, to_y: number): any;

/**
 * The limits a robot model drives by carrying `carried`, each axis with the
 * source that set it — the numbers the robot itself works out. Throws where a
 * declared value is not a limit, mass or band. See ADR-099.
 */
export function driveLimits(robot: any, carried: any): any;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly curveBendableLine: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly curveFacts: (a: any) => [number, number, number];
    readonly curveHeadings: (a: any) => [number, number, number];
    readonly curveJoining: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly curvePolyline: (a: any, b: number) => [number, number, number, number];
    readonly curveReversed: (a: any) => [number, number, number];
    readonly curveRoundedCorner: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly curveWithEnds: (a: any, b: number, c: number, d: number, e: number) => [number, number, number];
    readonly driveLimits: (a: any, b: any) => [number, number, number];
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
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
