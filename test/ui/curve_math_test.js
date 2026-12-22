// Tests of curve_math.js. The page ends with "N/N OK" if all pass.

const list = document.getElementById("list");
const result = document.getElementById("result");
let passed = 0;
let total = 0;

function write(name, ok, detail = "") {
  const li = document.createElement("li");
  li.className = ok ? "ok" : "error";
  li.textContent = `${ok ? "OK" : "ERROR"}  ${name}${detail ? "  " + detail : ""}`;
  list.append(li);
}

function equal(name, actual, expected) {
  total++;
  const ok = JSON.stringify(actual) === JSON.stringify(expected);
  if (ok) passed++;
  write(name, ok, ok ? "" : `expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
}

let m;
try {
  m = await import("../../ui/curve_math.js");
} catch (e) {
  result.className = "error";
  result.textContent = `ERROR: could not load curve_math.js (${e.message})`;
  throw e;
}
const { snap, neighbourLimits, cToF, fToC, rpmPercent, UndoStack, stepBy, axisRange, separate } = m;

equal("snap(41.4, 1123)", snap(41.4, 1123), [41, 1100]);
equal("neighbourLimits: middle point", neighbourLimits([[30, 550], [38, 700], [42, 1000]], 1), [31, 41]);
equal("cToF(40)", cToF(40), 104);
equal("fToC(104)", fToC(104), 40);
equal("rpmPercent(1100, 400, 1800)", rpmPercent(1100, 400, 1800), 50);
{
  const g = new UndoStack();
  for (let i = 0; i < 51; i++) g.add(i);
  const pop = [];
  for (let i = 0; i < 50; i++) pop.push(g.pop());
  const expected = Array.from({ length: 50 }, (_, i) => 50 - i); // the oldest (0) was dropped
  equal("UndoStack: 50 steps back after 51 additions, then null", [pop, g.pop()], [expected, null]);
}
// more cases
equal("snap rounds halves up (41.5, 1125)", snap(41.5, 1125), [42, 1150]);
equal("neighbourLimits ends: low 0 at the first point, high 110 at the last", [neighbourLimits([[30, 550], [38, 700]], 0), neighbourLimits([[30, 550], [38, 700]], 1)], [[0, 37], [31, 110]]);
equal("rpmPercent limits and an empty range", [rpmPercent(400, 400, 1800), rpmPercent(1800, 400, 1800), rpmPercent(500, 500, 500)], [0, 100, 0]);

equal("stepBy: a fractional °C goes to the whole number in that direction", [stepBy(41.5, 1, 1), stepBy(41.5, -1, 1), stepBy(41, 1, 1), stepBy(41, -1, 1, 5)], [42, 41, 42, 36]);
equal("stepBy: rpm to a multiple of 50, Shift 5 times", [stepBy(1123, 1, 50), stepBy(1123, -1, 50), stepBy(1100, 1, 50, 5), stepBy(1123, -1, 50, 5)], [1150, 1100, 1350, 900]);
equal("axisRange: unchanged when the base is enough", axisRange([[20, 60]], [[[40, 600], [52, 1800]]]), [20, 60]);
equal("axisRange: margin for a point at 60 °C, 0-110 limit", [axisRange([[20, 60]], [[[40, 600], [60, 1800]]]), axisRange([[30, 100]], [[[3, 600], [108, 1800]]])], [[20, 70], [0, 110]]);

{
  let a = separate({ x: false, y: false }, 2, -2, 3);
  const steps = [a];
  for (const [dx, dy] of [[1, -3], [0, 0], [-4, 1], [0, 0]]) steps.push((a = separate(a, dx, dy, 3)));
  equal("separate: locked below the threshold; a separated axis stays unlocked back at the start", steps.map((d) => [d.x, d.y]),
    [[false, false], [false, true], [false, true], [true, true], [true, true]]);
}

result.className = passed === total ? "ok" : "error";
result.textContent = `${passed}/${total} ${passed === total ? "OK" : "ERROR"}`;
