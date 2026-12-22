// Pure curve helpers: snapping, neighbour limits, unit conversions, undo stack.
// Does not touch the DOM; tested in a browser with test/ui/curve_math_test.html.

/** Temperature limits of a curve (same as Curve::new in core/src/curve.rs). */
export const C_MIN = 0;
export const C_MAX = 110;

/** Snaps a point to 1 °C and 50 rpm. */
export function snap(c, rpm) {
  return [Math.round(c), Math.round(rpm / 50) * 50];
}

/**
 * The [low, high] temperature range point `i` can move in: it gets no closer than 1 °C to its
 * neighbours (two points can't have the same temperature). End points can go to the curve limits (0-110).
 */
export function neighbourLimits(points, i) {
  const low = i > 0 ? points[i - 1][0] + 1 : C_MIN;
  const high = i < points.length - 1 ? points[i + 1][0] - 1 : C_MAX;
  return [low, high];
}

/**
 * Keyboard step: if `value` is a multiple of `step` it moves `times` steps; otherwise (an imported 41.5 °C,
 * 1123 rpm) it first goes to the next multiple in that direction and counts the remaining `times - 1` steps from there.
 * Example: stepBy(41.5, +1, 1, 1) = 42, stepBy(41.5, -1, 1, 1) = 41, stepBy(41, +1, 1, 5) = 46.
 */
export function stepBy(value, direction, step, times = 1) {
  const x = value / step;
  const aligned = Math.abs(x - Math.round(x)) < 1e-9;
  const first = aligned ? Math.round(x) + direction : direction > 0 ? Math.ceil(x) : Math.floor(x);
  return (first + direction * (times - 1)) * step;
}

/**
 * Drag threshold, per axis: an axis is locked until the cursor has moved `threshold` away from the start
 * (a click or a drag in one direction does not snap the other value). Once an axis has separated it stays
 * separated for that drag; the point can be dragged back to its start value.
 */
export function separate(was, dx, dy, threshold) {
  return { x: was.x || Math.abs(dx) >= threshold, y: was.y || Math.abs(dy) >= threshold };
}

/**
 * Axis range (°C): covers the base ranges and all points, leaves at least 5 °C of margin at the ends
 * rounded to 10 (about 10 °C of space), and is limited to 0-110.
 * `bases`: [[low, high], ...], `curves`: [[[c, rpm], ...], ...]
 */
export function axisRange(bases, curves) {
  let lo = Math.min(...bases.map((t) => t[0]));
  let hi = Math.max(...bases.map((t) => t[1]));
  for (const e of curves) {
    for (const [c] of e) {
      lo = Math.min(lo, Math.floor((c - 5) / 10) * 10);
      hi = Math.max(hi, Math.ceil((c + 5) / 10) * 10);
    }
  }
  return [Math.max(C_MIN, lo), Math.min(C_MAX, hi)];
}

export function cToF(c) {
  return (c * 9) / 5 + 32;
}

export function fToC(f) {
  return ((f - 32) * 5) / 9;
}

/** Position of a speed in the fan's range: lowest speed 0%, highest 100%. */
export function rpmPercent(rpm, min, max) {
  if (max <= min) return 0;
  return ((rpm - min) / (max - min)) * 100;
}

/** Undo stack: at most 50 steps; when full the oldest is dropped. */
export class UndoStack {
  static LIMIT = 50;

  #stack = [];

  add(status) {
    this.#stack.push(status);
    if (this.#stack.length > UndoStack.LIMIT) this.#stack.shift();
  }

  /** The last state added; null if the stack is empty. */
  pop() {
    return this.#stack.pop() ?? null;
  }

  clear() {
    this.#stack = [];
  }

  get empty() {
    return this.#stack.length === 0;
  }
}
