// SVG fan curve editor. Points are dragged with the mouse (Pointer Events) and moved with the
// keyboard (arrow 1 °C / 50 rpm, with Shift 5 °C / 250 rpm); they can't pass a neighbour. Ctrl+Z undoes.
// Stored values are always °C and rpm; °F and % are display only.
//
// Same curve rules as core/src/curve.rs: the number of points does not change (2-10), the temperature
// is a whole number in 0-110 °C at least 1 °C from its neighbours (sorted, unique), the speed is within the fan limits.

import { snap, neighbourLimits, cToF, rpmPercent, UndoStack, stepBy, axisRange, separate, C_MIN, C_MAX } from "./curve_math.js";
import { t as text, langCode, decimal, percentText as formatPercent } from "./i18n.js";

const SVG = "http://www.w3.org/2000/svg";

// viewBox 0 0 700 190 (same layout as the approved prototype). The fan's lowest speed is at YMIN;
// YMIN to YBOTTOM is "below the lowest speed" (hatched).
const X0 = 50, X1 = 690, YTOP = 15, YMIN = 150, YBOTTOM = 170;
const BASE = { kasa: [20, 60], gpu: [30, 100] }; // the smallest range the axis shows (°C)
const KEY_MERGE_MS = 1000; // consecutive keys on the same point are one undo step
const THRESHOLD = 3; // a drag starts after this much movement (viewBox units); a click does not move the point
const KEY = { kasa: "kasa_egrisi", gpu: "gpu_egrisi" };

const clamp = (x, a, b) => Math.min(b, Math.max(a, x));

function el(name, attrs = {}, ...children) {
  const e = document.createElementNS(SVG, name);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  e.append(...children);
  return e;
}

/** GPU temperature for the profile's GPU sensor (same order as gpu_temperature in core/src/control.rs). */
export function gpuTemperature(g, sensor) {
  if (!g) return null;
  const s = (x) => (Number.isFinite(x) ? x : null);
  const [core, hs, memory] = [s(g.core_c), s(g.hotspot_c), s(g.memory_c)];
  if (sensor === "cekirdek") return core ?? hs;
  if (sensor === "bellek") return memory ?? core ?? hs;
  return hs ?? core;
}

/**
 * @param {SVGSVGElement} svg  viewBox="0 0 700 190"
 * @param {object} o
 *   profile      an item of settings `profiller[]` (the editor changes this object in place)
 *   source       "kasa" | "gpu" | "yuksek_olan" (the temperature source shown)
 *   front        "kasa" | "gpu": the curve in front that is edited with "yuksek_olan" (default kasa)
 *   limits       [lowest, highest] rpm (FanType::limits)
 *   fahrenheit   axis and labels in °F
 *   axisPercent  speed axis in % (lowest speed 0%, highest 100%)
 *   onChange(profile)       on every change (including undo); once more when a drag ends
 *   onCurveSelected(front)  when the curve behind is clicked and brought to the front
 * @returns {{ draw(status), replace(profile, options?), configure(options), busy(), profile }}
 */
export function curveEditor(svg, { profile, source, front = "kasa", limits, fahrenheit = false, axisPercent = false, onChange, onCurveSelected }) {
  const s = { profile, source, front, limits, fahrenheit, axisPercent };
  const undoStack = new UndoStack();
  let drag = null; // { i, id, k, before, changed, x, y, ox, oy, separated }
  let pendingOptions = null; // display options that arrive during a drag; applied when it ends
  let lastKey = null; // { i, k, t }: to merge consecutive keyboard steps
  let lastStatus = null;
  let buildKey = null;
  let o = null; // scale + element references (filled by build())

  svg.setAttribute("role", "group");
  svg.classList.add("curve");

  // ------------------------------------------------------------ helpers

  const frontCurve = () => (s.source === "yuksek_olan" ? s.front : s.source === "gpu" ? "gpu" : "kasa");
  const backCurve = () => (s.source === "yuksek_olan" ? (frontCurve() === "kasa" ? "gpu" : "kasa") : null);
  const points = (k = frontCurve()) => s.profile[KEY[k]];

  function number(x) {
    return Number.isInteger(x) ? String(x) : decimal(x, 1);
  }
  function temperatureText(c) {
    return s.fahrenheit ? `${Math.round(cToF(c))} °F` : `${number(c)} °C`;
  }
  // For a saved speed outside the fan limits (limits were narrowed) the percentage is clamped to
  // 0-100%; the fan gets the clamped speed too. The rpm in parentheses is the saved value.
  const percentText = (r) => formatPercent(Math.round(clamp(rpmPercent(r, s.limits[0], s.limits[1]), 0, 100)));
  function speedText(r) {
    return s.axisPercent ? `${percentText(r)} (${r} rpm)` : `${r} rpm`;
  }

  /** Axis: base range + all points + ~10 °C margin (axisRange in curve_math). Editing is limited to
   *  0-110 °C, not by the axis; the axis grows between interactions (not in the middle of a drag). */
  function xRange() {
    const k = [frontCurve(), backCurve()].filter(Boolean);
    return axisRange(k.map((x) => BASE[x]), k.map((x) => points(x)));
  }

  /** A "nice" step for the grid lines: at most 7 divisions, in the displayed unit. */
  function xMarks(x0, x1) {
    const d = (c) => (s.fahrenheit ? cToF(c) : c);
    const [a, b] = [d(x0), d(x1)];
    const step = [5, 10, 20, 25, 50].find((st) => (b - a) / st <= 7) ?? 50;
    const result = [];
    for (let v = Math.ceil(a / step) * step; v <= b + 1e-9; v += step) result.push(v);
    return { result, toC: (v) => (s.fahrenheit ? ((v - 32) * 5) / 9 : v) };
  }

  // ------------------------------------------------------------ drawing

  /** Rebuilds everything if the layout changed (axis, unit, number of points...), otherwise only positions.
   *  Never rebuilds during a drag: the axis stays fixed and pointer capture is not lost. */
  function draw() {
    if (drag) return place();
    const [x0, x1] = xRange();
    const key = JSON.stringify([langCode(), x0, x1, s.limits, s.fahrenheit, s.axisPercent, s.source, frontCurve(),
      points("kasa").length, points("gpu").length]);
    if (key !== buildKey) build(x0, x1, key);
    place();
  }

  function build(x0, x1, key) {
    const focused = o?.front.points.findIndex((g) => g === document.activeElement) ?? -1;
    buildKey = key;
    const [min, max] = s.limits;
    const px = (c) => X0 + ((clamp(c, x0, x1) - x0) * (X1 - X0)) / (x1 - x0 || 1);
    const py = (r) => YMIN - ((clamp(r, min, max) - min) * (YMIN - YTOP)) / (max - min || 1);
    const toC = (x) => x0 + ((x - X0) * (x1 - x0)) / (X1 - X0);
    const toRpm = (y) => min + ((YMIN - y) * (max - min)) / (YMIN - YTOP);
    o = { x0, x1, px, py, toC, toRpm };
    const items = [];

    // below the lowest speed: hatched band
    items.push(el("defs", {}, el("pattern", { id: "curve-hatch", patternUnits: "userSpaceOnUse", width: 6, height: 6, patternTransform: "rotate(45)" },
      el("line", { x1: 0, y1: 0, x2: 0, y2: 6, stroke: "var(--line)", "stroke-width": 2 }))));
    items.push(el("rect", { x: X0, y: YMIN, width: X1 - X0, height: YBOTTOM - YMIN, fill: "url(#curve-hatch)", "pointer-events": "none" },
      el("title", {}, text("curve.below_lowest", { rpm: min }))));

    // grid and axis labels
    const ys = [0, 1, 2, 3].map((i) => YTOP + ((YMIN - YTOP) * i) / 3);
    const grid = el("g", { stroke: "var(--line)", "pointer-events": "none" });
    for (const y of [...ys, YBOTTOM]) grid.append(el("line", { x1: X0, y1: y, x2: X1, y2: y }));
    const { result: marks, toC: markC } = xMarks(x0, x1);
    const xs = marks.map((v) => px(markC(v)));
    for (const x of xs) if (x > X0 + 1 && x < X1 - 1) grid.append(el("line", { x1: x, y1: YTOP, x2: x, y2: YBOTTOM }));
    items.push(grid);

    const labels = el("g", { fill: "var(--muted)", "font-size": 11, class: "number", "pointer-events": "none", "aria-hidden": "true" });
    ys.forEach((y, i) => {
      const r = max - ((max - min) * i) / 3;
      const t = s.axisPercent ? formatPercent(Math.round(rpmPercent(r, min, max))) : String(Math.round(r / 10) * 10);
      labels.append(el("text", { x: X0 - 6, y: y + 4, "text-anchor": "end" }, t));
    });
    const unit = s.fahrenheit ? " °F" : " °C";
    marks.forEach((v, i) => {
      const x = xs[i];
      const anchor = x <= X0 + 12 ? "start" : x >= X1 - 12 ? "end" : "middle";
      labels.append(el("text", { x, y: YBOTTOM + 16, "text-anchor": anchor }, Math.round(v) + (i === 0 ? unit : "")));
    });
    items.push(labels);

    // the curve behind (higher of the two): muted, comes to the front when clicked
    const back = backCurve();
    o.back = null;
    if (back) {
      const line = el("polyline", { fill: "none", stroke: "var(--muted)", "stroke-width": 2, "stroke-opacity": ".7", "stroke-dasharray": "6 4" });
      const handle = el("polyline", { fill: "none", stroke: "transparent", "stroke-width": 14, class: "back-curve" },
        el("title", {}, text(back === "gpu" ? "curve.bring_gpu" : "curve.bring_case")));
      handle.addEventListener("click", () => selectCurve(back));
      const ng = el("g", { fill: "var(--muted)", "pointer-events": "none" });
      const circles = points(back).map(() => ng.appendChild(el("circle", { r: 3.5 })));
      items.push(el("g", { "aria-hidden": "true" }, line, handle, ng));
      o.back = { k: back, line, handle, circles };
    }

    // the curve in front: editable
    const frontKey = frontCurve();
    const line = el("polyline", { fill: "none", stroke: "var(--accent)", "stroke-width": 2.5, "pointer-events": "none" });
    const ng = el("g", {});
    const n = points(frontKey).length;
    const pointGroups = points(frontKey).map((_, i) => {
      const g = el("g", {
        class: "point", tabindex: 0, role: "slider",
        "aria-label": text("curve.point", { curve: text(frontKey === "gpu" ? "curve.gpu" : "curve.case"), i: i + 1, n }),
        "aria-valuemin": min, "aria-valuemax": max,
      },
      el("circle", { r: 13, fill: "transparent" }),
      el("circle", { r: 6, fill: "var(--accent)", class: "dot" }));
      addPointEvents(g, i);
      return ng.appendChild(g);
    });
    items.push(line, ng);
    o.front = { k: frontKey, line, points: pointGroups };

    // the live marker and the tooltip are on top and don't block clicks. The elements are created once,
    // drawMarker only updates their attributes.
    const markerLines = [el("line", { x1: X0 }), el("line", { y2: YBOTTOM })];
    const markerDiamonds = [el("rect", { x: X0 - 5, width: 10, height: 10 }), el("rect", { y: YBOTTOM - 5, width: 10, height: 10 })];
    const markerPoint = el("circle", { r: 4.5, fill: "var(--text)" });
    o.marker = el("g", { "pointer-events": "none", visibility: "hidden" },
      el("g", { stroke: "var(--text)", "stroke-opacity": ".55", "stroke-dasharray": "5 4", "stroke-width": 1.3 }, ...markerLines),
      el("g", { fill: "var(--text)", "fill-opacity": ".7" }, ...markerDiamonds),
      markerPoint);
    o.markerParts = { lines: markerLines, diamonds: markerDiamonds, point: markerPoint };
    o.tooltip = el("text", { class: "number tooltip", "font-size": 12, fill: "var(--text)", stroke: "var(--surface)", "stroke-width": 4,
      "paint-order": "stroke", "text-anchor": "middle", "pointer-events": "none", visibility: "hidden", "aria-hidden": "true" });
    items.push(o.marker, o.tooltip);

    svg.replaceChildren(...items);
    if (focused >= 0 && pointGroups[focused]) pointGroups[focused].focus({ preventScroll: true });
  }

  const linePoints = (n) =>
    [[o.x0, n[0][1]], ...n, [o.x1, n.at(-1)[1]]].map(([c, r]) => `${o.px(c)},${o.py(r)}`).join(" ");

  function place() {
    const n = points(o.front.k);
    o.front.line.setAttribute("points", linePoints(n));
    o.front.points.forEach((g, i) => {
      const [c, r] = n[i];
      g.setAttribute("transform", `translate(${o.px(c)} ${o.py(r)})`);
      g.setAttribute("aria-valuenow", clamp(r, s.limits[0], s.limits[1]));
      g.setAttribute("aria-valuetext", `${temperatureText(c)}, ${speedText(r)}`);
    });
    if (o.back) {
      const a = points(o.back.k);
      const p = linePoints(a);
      o.back.line.setAttribute("points", p);
      o.back.handle.setAttribute("points", p);
      o.back.circles.forEach((d, i) => {
        d.setAttribute("cx", o.px(a[i][0]));
        d.setAttribute("cy", o.py(a[i][1]));
      });
    }
    drawTooltip();
    drawMarker();
  }

  let tooltipPoint = null; // the point the tooltip shows (hover/focus/drag)

  function drawTooltip() {
    const i = drag?.i ?? tooltipPoint;
    if (i == null || !points(o.front.k)[i]) {
      o.tooltip.setAttribute("visibility", "hidden");
      return;
    }
    const [c, r] = points(o.front.k)[i];
    const x = clamp(o.px(c), X0 + 45, X1 - 45);
    const y = o.py(r) - 14 < 12 ? o.py(r) + 24 : o.py(r) - 14;
    o.tooltip.setAttribute("x", x);
    o.tooltip.setAttribute("y", y);
    o.tooltip.textContent = `${temperatureText(c)} · ${s.axisPercent ? percentText(r) : `${r} rpm`}`;
    o.tooltip.setAttribute("visibility", "visible");
  }

  // live marker: dashed line to both axes + a diamond on each axis (prototype)
  function drawMarker() {
    const d = lastStatus;
    const k = o.front.k;
    const t = k === "gpu" ? gpuTemperature(d?.gpu, s.profile.gpu_sensor) : d?.case_c;
    let label = text("curve.label", { name: text(k === "gpu" ? "curve.name_gpu" : "curve.name_case") });
    if (t == null || d?.fan_rpm == null) {
      o.marker.setAttribute("visibility", "hidden");
    } else {
      const x = o.px(t), y = o.py(d.fan_rpm);
      const { lines: [horizontal, vertical], diamonds: [leftE, bottomE], point } = o.markerParts;
      const attrs = (e, v) => { for (const [k, d] of Object.entries(v)) e.setAttribute(k, d); };
      attrs(horizontal, { y1: y, x2: x, y2: y });
      attrs(vertical, { x1: x, y1: y, x2: x });
      attrs(leftE, { y: y - 5, transform: `rotate(45 ${X0} ${y})` });
      attrs(bottomE, { x: x - 5, transform: `rotate(45 ${x} ${YBOTTOM})` });
      attrs(point, { cx: x, cy: y });
      o.marker.setAttribute("visibility", "visible");
      label = text("curve.label_live", { name: text(k === "gpu" ? "curve.name_gpu" : "curve.name_case"), c: temperatureText(Math.round(t)), rpm: d.fan_rpm });
    }
    if (svg.getAttribute("aria-label") !== label) svg.setAttribute("aria-label", label);
  }

  // ------------------------------------------------------------ editing

  const copy = (n) => n.map(([c, r]) => [c, r]);

  /**
   * Moves point `i` to (c, r); the axis that changes is limited: temperature to ±1 °C from the neighbours
   * and 0-110 °C (curve.rs; not the visible axis), speed to the fan limits. An axis that does not change stays
   * as it is (saved speeds are kept when the limits get narrower). A saved speed outside the limits only moves
   * towards the limit (to the limit in one step), never away from it. True if something changed.
   */
  function movePoint(i, c, r) {
    const n = points(o.front.k);
    const [c0, r0] = n[i];
    const [min, max] = s.limits;
    if (c !== c0) {
      const [low, high] = neighbourLimits(n, i);
      const a = Math.ceil(Math.max(low, C_MIN));
      const b = Math.floor(Math.min(high, C_MAX));
      c = a <= b ? clamp(c, a, b) : c0;
    }
    if (r !== r0) {
      if (r0 > max) r = r < r0 ? max : r0;
      else if (r0 < min) r = r > r0 ? min : r0;
      else r = clamp(r, min, max);
    }
    if (c === c0 && r === r0) return false;
    n[i] = [c, r];
    draw(); // outside a drag the axis may grow to include the new point
    return true;
  }

  function changed() {
    onChange?.(s.profile);
  }

  function addPointEvents(g, i) {
    g.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || drag) return;
      e.preventDefault();
      g.focus({ preventScroll: true });
      g.setPointerCapture(e.pointerId);
      const m = svg.getScreenCTM();
      const p = m ? new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse()) : { x: 0, y: 0 };
      const [c0, r0] = points(o.front.k)[i];
      // the distance between the cursor and the point's centre is kept: the point does not jump under the cursor
      drag = { i, id: e.pointerId, k: o.front.k, before: copy(points(o.front.k)), changed: false,
        x: p.x, y: p.y, ox: p.x - o.px(c0), oy: p.y - o.py(r0), separated: { x: false, y: false } };
      drawTooltip();
    });
    g.addEventListener("pointermove", (e) => {
      if (!drag || e.pointerId !== drag.id) return;
      const m = svg.getScreenCTM();
      if (!m) return;
      const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
      // if the cursor never passed the threshold on an axis, that axis (a fractional/out-of-limit saved value) is kept
      const separated = drag.separated = separate(drag.separated, p.x - drag.x, p.y - drag.y, THRESHOLD);
      const [c0, r0] = points(o.front.k)[i];
      const [yc, yr] = snap(o.toC(p.x - drag.ox), o.toRpm(p.y - drag.oy));
      const c = separated.x ? yc : c0;
      const r = separated.y ? yr : r0;
      if (!movePoint(i, c, r)) return;
      lastKey = null;
      drag.changed = true;
      changed();
    });
    const finish = (e) => {
      if (!drag || e.pointerId !== drag.id) return;
      const { changed: didChange, k, before } = drag;
      // one drag = one undo step; if it returned to the start there is nothing to undo
      if (didChange && JSON.stringify(before) !== JSON.stringify(points(k))) undoStack.add({ key: KEY[k], points: before });
      drag = null;
      if (pendingOptions) Object.assign(s, pendingOptions);
      pendingOptions = null;
      if (g.hasPointerCapture(e.pointerId)) g.releasePointerCapture(e.pointerId);
      draw(); // the axis may now grow to include the points
      if (didChange) changed(); // the drag has ended: busy() is false now, the caller can save
    };
    g.addEventListener("pointerup", finish);
    g.addEventListener("pointercancel", finish);
    g.addEventListener("lostpointercapture", finish);
    g.addEventListener("pointerenter", () => { tooltipPoint = i; drawTooltip(); });
    g.addEventListener("pointerleave", () => { if (tooltipPoint === i && document.activeElement !== g) { tooltipPoint = null; drawTooltip(); } });
    g.addEventListener("focus", () => { tooltipPoint = i; drawTooltip(); });
    g.addEventListener("blur", () => { if (tooltipPoint === i) { tooltipPoint = null; drawTooltip(); } });
    g.addEventListener("keydown", (e) => {
      const times = e.shiftKey ? 5 : 1;
      const direction = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
      if (!direction || e.ctrlKey || e.altKey || e.metaKey || drag) return;
      e.preventDefault();
      const [c0, r0] = points(o.front.k)[i];
      // only the changed axis is stepped; a fractional value first goes to the next whole step in that direction
      const c = direction[0] ? stepBy(c0, direction[0], 1, times) : c0;
      const r = direction[1] ? stepBy(r0, direction[1], 50, times) : r0;
      const k = o.front.k;
      const before = copy(points(k));
      if (!movePoint(i, c, r)) return;
      const now = performance.now();
      const merge = lastKey && lastKey.i === i && lastKey.k === k && now - lastKey.t < KEY_MERGE_MS;
      if (!merge) undoStack.add({ key: KEY[k], points: before });
      lastKey = { i, k, t: now };
      changed();
    });
  }

  function undo() {
    const d = undoStack.pop();
    if (!d) return false;
    lastKey = null;
    s.profile[d.key] = d.points;
    // if a change on the curve behind is undone, that curve comes to the front (so it can be seen)
    const k = d.key === KEY.gpu ? "gpu" : "kasa";
    const bringToFront = s.source === "yuksek_olan" && k !== frontCurve();
    if (bringToFront) s.front = k;
    draw();
    if (bringToFront) onCurveSelected?.(k);
    changed();
    return true;
  }

  function selectCurve(k) {
    if (s.source !== "yuksek_olan" || s.front === k) return;
    s.front = k;
    draw();
    onCurveSelected?.(k);
  }

  // Ctrl+Z: while the curve is visible and focus is not in a text field (keeps the native undo there)
  document.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== "z") return;
    const target = e.target;
    if (target instanceof HTMLElement && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName))) return;
    if (!svg.isConnected || svg.getClientRects().length === 0 || svg.closest("[inert]") || drag) return;
    if (undo()) e.preventDefault();
  });

  draw();

  return {
    /** Updates the live marker (StatusSummary). */
    draw(status) {
      lastStatus = status ?? null;
      drawMarker();
    },
    /** New profile data (read again after saving, or another profile). When switching to another
     *  profile the undo stack is emptied. */
    replace(fresh, options = {}) {
      if (fresh?.ad !== s.profile?.ad) {
        undoStack.clear();
        lastKey = null;
      }
      drag = null; // the data changed from outside: a drag in progress (the caller prevents it with busy()) is dropped
      s.profile = fresh;
      Object.assign(s, pendingOptions, options);
      pendingOptions = null;
      draw();
    },
    /** Display options only (source, front, limits, fahrenheit, axisPercent); held back during
     *  a drag. */
    configure(options) {
      if (drag) {
        pendingOptions = { ...pendingOptions, ...options };
        return;
      }
      Object.assign(s, options);
      draw();
    },
    /** Is a drag in progress (no data should be written from outside meanwhile). */
    busy: () => drag !== null,
    get profile() {
      return s.profile;
    },
  };
}
