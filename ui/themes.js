// Preset themes, custom theme and background pattern generation.
//
// Format of `gorunum` in the settings file (all fields optional; empty object = Classic). The names are
//
// Turkish because the files of earlier versions use them:
//   mod:            "hazir" (preset) | "ozel" (custom)        (default "hazir")
//   hazir:          "klasik" | "buz" | "ametist" | "kagit"
//                   (in custom mode: the base theme for missing colors)
//   renkler:        { zemin, yuzey, yazi, soluk, vurgu, cizgi? }   (custom; see COLOR_FIELDS)
//   desen:          pattern slug | null (none) | "resim" (own image)   (custom)
//   desen_resmi:    "data:image/...;base64,..."  (when desen == "resim")
//   desen_renk:     "#rrggbb", opak: 0-40 (%), olcek: 0.5-4, aci: 0-180 (degrees)
//   fan_animasyonu: true | false  (missing: off if Windows animations are off)
//   eksen_yuzde:    true | false  (speed axis of the fan curve in %; always stored in rpm)

let patternList = [];
try {
  const response = await fetch("patterns.json");
  patternList = (await response.json()).patterns ?? [];
} catch {
  patternList = []; // continue without patterns: the theme colors still apply
}
export const PATTERNS = patternList;

export const PRESET_THEMES = [
  { id: "klasik", tr: "Klasik", en: "Classic", pattern: "circles-4", patternColor: "#ffffff", opacity: 8, scale: 1, angle: 0,
    r: { background: "#232326", surface: "#18181a", text: "#ececec", muted: "#9b9ba1", accent: "#4fd15a", accentText: "#0b2a0f", line: "#36363b" } },
  { id: "buz", tr: "Buz", en: "Frost", pattern: "geometric-9", patternColor: "#8fb3d9", opacity: 7, scale: 1.5, angle: 0,
    r: { background: "#10151b", surface: "#151c24", text: "#e4ebf3", muted: "#8593a3", accent: "#6cc3ff", accentText: "#06243a", line: "#243040" } },
  { id: "ametist", tr: "Ametist", en: "Amethyst", pattern: "new-3", patternColor: "#b69cff", opacity: 7, scale: 1.5, angle: 45,
    r: { background: "#141219", surface: "#1b1922", text: "#ece9f4", muted: "#8e88a0", accent: "#b69cff", accentText: "#21183d", line: "#2c2938" } },
  { id: "kagit", tr: "Kağıt", en: "Paper", pattern: "cubes-4", patternColor: "#1d2124", opacity: 4, scale: 1.5, angle: 0,
    r: { background: "#e9e8e3", surface: "#ffffff", text: "#1d2124", muted: "#61676b", accent: "#0f766e", accentText: "#ffffff", line: "#d6d4cd" } },
];

/** Color names in the settings file and theme files -> the theme's own color names (CSS variables). */
export const COLOR_FIELDS = {
  zemin: "background", yuzey: "surface", yazi: "text", soluk: "muted", vurgu: "accent", cizgi: "line",
};

const COLOR = /^#[0-9a-f]{6}$/i;

/** Is the color dark (to choose the text color on the accent). */
export function isDark(h) {
  const n = parseInt(h.slice(1), 16);
  return ((n >> 16) * 299 + ((n >> 8) & 255) * 587 + (n & 255) * 114) / 1000 < 140;
}

/** The pattern's CSS `background-image` value; "none" without a pattern. */
export function patternUrl(slug, color, opacity, scale, angle) {
  const d = slug && PATTERNS.find((x) => x.slug === slug);
  if (!d) return "none";
  const stroke = d.mode.startsWith("stroke");
  const attrs = stroke ? `fill="none" stroke="${color}" stroke-width="1"` : `fill="${color}"`;
  const inner = d.path.split("~").map((p) => p.replace(/<path /g, `<path ${attrs} `)).join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%"><defs><pattern id="a" patternUnits="userSpaceOnUse" width="${d.width}" height="${d.height}" patternTransform="scale(${scale}) rotate(${angle})"><g opacity="${opacity / 100}">${inner}</g></pattern></defs><rect width="800%" height="800%" fill="url(#a)"/></svg>`;
  return `url("data:image/svg+xml;utf8,${encodeURIComponent(svg).replace(/'/g, "%27").replace(/\(/g, "%28").replace(/\)/g, "%29")}")`;
}

function number(v, low, high, fallback) {
  const n = Number(v);
  return Number.isFinite(n) ? Math.min(high, Math.max(low, n)) : fallback;
}

/** Turns `appearance` into a complete theme (missing/invalid fields come from the base theme). */
export function resolveTheme(appearance) {
  const g = appearance && typeof appearance === "object" ? appearance : {};
  const base = PRESET_THEMES.find((t) => t.id === g.hazir) ?? PRESET_THEMES[0];
  if (g.mod !== "ozel") return { ...base, r: { ...base.r }, image: null };
  const r = { ...base.r };
  for (const [stored, k] of Object.entries(COLOR_FIELDS)) {
    if (COLOR.test(g.renkler?.[stored] ?? "")) r[k] = g.renkler[stored];
  }
  r.accentText = isDark(r.accent) ? "#ffffff" : "#111111";
  const image = g.desen === "resim" && typeof g.desen_resmi === "string" && g.desen_resmi.startsWith("data:image/")
    ? g.desen_resmi : null;
  return {
    id: "ozel", tr: "Özel", en: "Custom",
    pattern: g.desen === undefined ? base.pattern : g.desen,
    patternColor: COLOR.test(g.desen_renk ?? "") ? g.desen_renk : base.patternColor,
    opacity: number(g.opak, 0, 40, base.opacity),
    scale: number(g.olcek, 0.5, 4, base.scale),
    angle: number(g.aci, 0, 180, base.angle),
    r, image,
  };
}

// The last encoded image: it may be several MB, don't encode the same image again on every draw.
let lastUrl = { data: null, css: "" };

/** CSS `url("...")` from a data URL: quotes, parentheses, backslashes and spaces are %-encoded
 *  (so nothing can escape from url()). An SVG image is thus only drawn as a background, no script runs. */
export function cssUrl(data) {
  if (data !== lastUrl.data) {
    const safe = data.replace(/[\s"'()\\]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase().padStart(2, "0"));
    lastUrl = { data, css: `url("${safe}")` };
  }
  return lastUrl.css;
}

let lastTheme = null; // the theme last applied to the document

const sameTheme = (a, b) => ["id", "image", "pattern", "patternColor", "opacity", "scale", "angle"].every((k) => a[k] === b[k])
  && Object.keys(a.r).every((k) => a.r[k] === b.r[k]);

/** Applies the theme to the document: color variables, light/dark scrollbars and form controls,
 *  and the `#pattern` layer. Does nothing if the theme is already applied. */
export function applyTheme(appearance) {
  const t = resolveTheme(appearance);
  if (lastTheme && sameTheme(t, lastTheme)) return t;
  lastTheme = t;
  const s = document.documentElement.style;
  s.colorScheme = isDark(t.r.background) ? "dark" : "light";
  for (const [k, v] of Object.entries(t.r)) s.setProperty("--" + k, v);
  document.documentElement.dataset.theme = t.id;
  const pattern = document.getElementById("pattern");
  if (!pattern) return t;
  if (t.image) {
    pattern.style.backgroundImage = cssUrl(t.image);
    pattern.style.backgroundSize = `${Math.round(t.scale * 200)}px auto`;
    pattern.style.opacity = String(t.opacity / 100);
  } else {
    pattern.style.backgroundImage = patternUrl(t.pattern, t.patternColor, t.opacity, t.scale, t.angle);
    pattern.style.backgroundSize = "";
    pattern.style.opacity = "";
  }
  return t;
}
