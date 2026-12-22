// Settings dialog (7 sections), first-run wizard (3 steps), Appearance (preset/custom theme,
// pattern, own image, theme import/export).
//
// Does not depend on app.js (no circular import): the functions it needs are passed in with
// `setUpSettings(context)`.

import { t, langCode, decimal, percentText } from "./i18n.js";
import { PRESET_THEMES, PATTERNS, COLOR_FIELDS, resolveTheme, applyTheme, patternUrl, cssUrl } from "./themes.js";

const $ = (id) => document.getElementById(id);

/** @type {{invoke: Function, settings: () => any, status: () => any, changeSettings: Function,
 *   activeProfile: Function, changeActiveProfile: Function, fanLimits: Function,
 *   showError: Function, showInfo: Function, removeBanner: Function, translateError: Function,
 *   loadLanguage: Function, displayName: Function}} */
let app = null;

export const IMAGE_LIMIT = 2 * 1024 * 1024; // own pattern image
export const THEME_LIMIT = 3 * 1024 * 1024; // theme file (with an embedded image)
const THEME_TYPE = "CoreXV2Fan-tema";
const THEME_FIELDS = ["hazir", "renkler", "desen", "desen_resmi", "desen_renk", "opak", "olcek", "aci"];
const COLOR = /^#[0-9a-f]{6}$/i;
const COLOR_NAMES = ["zemin", "yuzey", "yazi", "soluk", "vurgu"];

const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
const object = (x) => (x && typeof x === "object" && !Array.isArray(x) ? x : {});

// ---------------------------------------------------------------- dialogs
// Focus stays inside (Tab cycle), Esc closes, and on closing focus returns to the button that opened it.

let opener = null;

function focusable(k) {
  const o = [...k.querySelectorAll("button, input, select, textarea, [tabindex]")]
    .filter((x) => !x.disabled && x.tabIndex >= 0 && x.offsetParent !== null && !x.closest("[inert]")
      && getComputedStyle(x).visibility !== "hidden");
  // Tab stops only at the selected button of a radio group that has one
  const selected = new Set(o.filter((x) => x.type === "radio" && x.checked).map((x) => x.name));
  return o.filter((x) => x.type !== "radio" || x.checked || !selected.has(x.name));
}

function blockBackground(blocked) {
  for (const c of $("window").children) if (!c.classList.contains("layer")) c.inert = blocked;
}

function openDialog(k, first = null) {
  if (k.classList.contains("hidden")) opener = document.activeElement;
  k.classList.remove("hidden");
  blockBackground(true);
  (first ?? focusable(k)[0])?.focus();
}

function closeDialog(k) {
  k.classList.add("hidden");
  if (draft) {
    // a preview left without saving (the color picker was cancelled)
    draft = null;
    applyTheme(appearance());
  }
  if (document.querySelector(".layer:not(.hidden)")) return;
  blockBackground(false);
  // a banner inside the dialog (error/info) moves to its slot in the main window
  const inner = $("settings-banner");
  if (inner?.childElementCount) {
    $("local-banner").replaceChildren(...inner.children);
    $("local-banner").classList.remove("hidden");
  }
  if (opener?.isConnected) opener.focus();
  opener = null;
}

function trapFocus(k, esc) {
  k.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      e.preventDefault();
      esc();
      return;
    }
    if (e.key !== "Tab") return;
    const o = focusable(k);
    if (!o.length) return;
    if (e.shiftKey && document.activeElement === o[0]) {
      e.preventDefault();
      o.at(-1).focus();
    } else if (!e.shiftKey && document.activeElement === o.at(-1)) {
      e.preventDefault();
      o[0].focus();
    }
  });
}

/** Is the settings dialog open (decides where banners go). */
export const settingsOpen = () => !$("settings-layer").classList.contains("hidden");
/** Is the first-run wizard open (dropped files are not accepted meanwhile). */
export const wizardOpen = () => !$("wizard-layer").classList.contains("hidden");

// ---------------------------------------------------------------- settings dialog

let section = "fan";

function selectSection(b) {
  section = b;
  for (const s of $("settings-body").querySelectorAll("section")) s.classList.toggle("hidden", s.dataset.b !== b);
  for (const n of $("settings-nav").querySelectorAll("button")) {
    if (n.dataset.b === b) n.setAttribute("aria-current", "true");
    else n.removeAttribute("aria-current");
  }
  $("settings-body").scrollTop = 0;
  drawSettings();
}

/** Opens the settings at section `b` ("appearance", "fan", "sensors", ...). */
export function openSettings(b = "fan") {
  const valid = [...$("settings-nav").querySelectorAll("button")].find((n) => n.dataset.b === b);
  openDialog($("settings-layer"));
  selectSection(valid ? b : "fan");
  $("settings-nav").querySelector(`button[data-b="${section}"]`).focus();
}

const notTyping = (el) => document.activeElement !== el; // don't touch it while the user is typing in this field

function value(el, v) {
  if (notTyping(el)) el.value = v;
}

/** Draws the open dialog with the current settings (after every save and language change). */
export function drawSettings() {
  const a = app?.settings();
  if (!a) return;
  if (wizardOpen()) drawWizard();
  if (!settingsOpen()) return;
  ({ appearance: drawAppearance, fan: drawFan, sensors: drawSensors, startup: drawStartup,
    notifications: drawNotifications, language: drawLanguage }[section])?.(a);
}

// ---------------------------------------------------------------- appearance

const appearance = () => object(app.settings()?.gorunum);
let draft = null; // the appearance being previewed (not saved yet)

function preview(changes) {
  draft = { ...(draft ?? appearance()), ...changes };
  applyTheme(draft);
  drawContrast(resolveTheme(draft));
}

/** Saves only the given fields of the appearance (an undefined field is removed). True if saved.
 *  For a change that depends on the saved value a function is passed: it is called with the current appearance
 *  when its turn in the queue comes (so consecutive saves don't overwrite each other). */
async function saveAppearance(changes) {
  draft = null;
  const saved = await app.changeSettings((a) => {
    const g = object(a.gorunum);
    a.gorunum = { ...g, ...(typeof changes === "function" ? changes(g) : changes) };
    return true;
  });
  return saved === true;
}

/** Choosing a preset theme clears the custom fields: switching to "Custom" continues from that theme.
 *  The uploaded image is kept (it can still be chosen in the pattern list). */
function selectPreset(id) {
  const cleared = Object.fromEntries(THEME_FIELDS.filter((k) => k !== "desen_resmi").map((k) => [k, undefined]));
  saveAppearance({ ...cleared, mod: "hazir", hazir: id });
}

function drawPresets(g) {
  const k = $("presets");
  const selected = PRESET_THEMES.some((h) => h.id === g.hazir) ? g.hazir : "klasik";
  if (k.childElementCount !== PRESET_THEMES.length || k.dataset.lang !== langCode()) {
    k.dataset.lang = langCode();
    k.replaceChildren(...PRESET_THEMES.map((h) => {
      const b = document.createElement("button");
      b.className = "preset";
      b.setAttribute("role", "radio");
      b.dataset.id = h.id;
      const sample = document.createElement("div");
      sample.className = "preview";
      sample.style.backgroundColor = h.r.background;
      sample.style.backgroundImage = patternUrl(h.pattern, h.patternColor, Math.max(h.opacity * 3, 22), h.scale, h.angle);
      const card = document.createElement("span");
      Object.assign(card.style, { top: "8px", width: "60px", height: "22px", borderRadius: "5px", background: h.r.surface, border: `1px solid ${h.r.line}` });
      const accent = document.createElement("span");
      Object.assign(accent.style, { bottom: "8px", width: "34px", height: "8px", borderRadius: "4px", background: h.r.accent });
      sample.append(card, accent);
      const name = document.createElement("div");
      name.className = "name";
      const tr = langCode() === "tr";
      const primary = tr ? h.tr : h.en;
      const small = document.createElement("small");
      small.textContent = tr ? h.en : ""; // the Turkish second name is not shown in English
      name.append(primary, small);
      b.append(sample, name);
      b.setAttribute("aria-label", primary);
      b.addEventListener("click", () => selectPreset(h.id));
      return b;
    }));
  }
  for (const b of k.children) {
    const s = b.dataset.id === selected;
    b.classList.toggle("selected", s);
    b.setAttribute("aria-checked", String(s));
  }
}

/** WCAG relative luminance and contrast ratio. */
function luminance(h) {
  const n = parseInt(h.slice(1), 16);
  const k = [n >> 16, (n >> 8) & 255, n & 255].map((c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * k[0] + 0.7152 * k[1] + 0.0722 * k[2];
}
export function contrast(a, b) {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

/** Text/background pairs that fall below 4.5:1. */
function drawContrast(theme) {
  const r = theme.r;
  const pairs = [["text", "background"], ["text", "surface"], ["muted", "background"], ["muted", "surface"], ["accent", "surface"], ["accentText", "accent"]];
  const low = pairs
    .map(([fg, bg]) => [fg, bg, contrast(r[fg], r[bg])])
    .filter(([, , k]) => k < 4.5)
    .map(([fg, bg, k]) => `${t("color." + fg)} / ${t("color." + bg)} ${decimal(k, 1)}:1`);
  const box = $("contrast");
  const show = theme.id === "ozel" && low.length > 0;
  box.classList.toggle("hidden", !show);
  box.textContent = show ? t("appearance.contrast", { list: low.join(", ") }) : "";
}

let patternKey = null;

/** Removes the uploaded image from the settings; if it was the background, the pattern becomes "None". */
async function removeImage() {
  await saveAppearance((g) => ({ desen_resmi: undefined, ...(g.desen === "resim" ? { desen: null } : {}) }));
  if ($("pattern-remove").classList.contains("hidden")) $("pattern-upload").focus();
}

function drawPatterns(g, theme) {
  const k = $("patterns");
  const image = typeof g.desen_resmi === "string" && g.desen_resmi.startsWith("data:image/") ? g.desen_resmi : null;
  $("pattern-remove").classList.toggle("hidden", !image);
  const key = `${langCode()}|${PATTERNS.length}|${image ? image.length + image.slice(-32) : ""}`;
  if (key !== patternKey) {
    patternKey = key;
    const swatch = (value, cls, label) => {
      const b = document.createElement("button");
      b.className = "swatch " + cls;
      b.dataset.pattern = value;
      b.setAttribute("aria-label", label);
      b.title = label;
      b.addEventListener("click", () => saveAppearance({ mod: "ozel", desen: value === "" ? null : value }));
      return b;
    };
    const none = swatch("", "none", t("appearance.pattern_none"));
    none.textContent = t("appearance.pattern_none");
    const items = [none, ...PATTERNS.map((d) => {
      const b = swatch(d.slug, "", t("appearance.pattern_name", { name: d.title }));
      b.style.backgroundImage = patternUrl(d.slug, "#cfcfcf", 45, 0.8, 0);
      return b;
    })];
    if (image) {
      const b = swatch("resim", "image", t("appearance.pattern_image"));
      b.style.backgroundImage = cssUrl(image);
      items.push(b);
    }
    k.replaceChildren(...items);
  }
  const selected = theme.image ? "resim" : theme.pattern ?? "";
  for (const b of k.children) {
    const s = b.dataset.pattern === selected;
    b.classList.toggle("selected", s);
    b.setAttribute("aria-pressed", String(s));
  }
}

function numberText(v) {
  const s = String(Math.round(v * 100) / 100);
  return langCode() === "tr" ? s.replace(".", ",") : s;
}

const PATTERN_SETTINGS = [
  ["p-opacity", "opak", "opacity", (v) => percentText(v)],
  ["p-scale", "olcek", "scale", (v) => `${numberText(v)}x`],
  ["p-angle", "aci", "angle", (v) => `${v}°`],
];

function drawAppearance() {
  const g = draft ?? appearance();
  const custom = g.mod === "ozel";
  for (const [id, s] of [["mode-preset", !custom], ["mode-custom", custom]]) {
    $(id).classList.toggle("selected", s);
    $(id).setAttribute("aria-checked", String(s));
  }
  $("panel-preset").classList.toggle("hidden", custom);
  $("panel-custom").classList.toggle("hidden", !custom);
  drawPresets(g);
  const theme = resolveTheme({ ...g, mod: "ozel" });
  // colors
  const colorRow = $("colors");
  if (colorRow.childElementCount !== COLOR_NAMES.length || colorRow.dataset.lang !== langCode()) {
    colorRow.dataset.lang = langCode();
    colorRow.replaceChildren(...COLOR_NAMES.map((k) => {
      const l = document.createElement("label");
      const i = document.createElement("input");
      i.type = "color";
      i.dataset.color = k;
      i.addEventListener("input", () => preview({ renkler: { ...object((draft ?? appearance()).renkler), [k]: i.value } }));
      i.addEventListener("change", () => {
        const color = i.value;
        saveAppearance((g) => ({ mod: "ozel", renkler: { ...object(g.renkler), [k]: color } }));
      });
      l.append(i, t("color." + COLOR_FIELDS[k]));
      return l;
    }));
  }
  for (const i of colorRow.querySelectorAll("input")) value(i, theme.r[COLOR_FIELDS[i.dataset.color]]);
  drawContrast(custom ? theme : resolveTheme(g));
  drawPatterns(g, theme);
  value($("p-color"), theme.patternColor);
  for (const [id, , field, format] of PATTERN_SETTINGS) {
    value($(id), theme[field]);
    $(id + "-d").textContent = format(Number($(id).value));
  }
  // the settings don't apply without a pattern; color and angle don't apply to an image
  const noPattern = !theme.image && !theme.pattern;
  for (const id of ["p-color", "p-angle"]) $(id).disabled = noPattern || !!theme.image;
  for (const id of ["p-opacity", "p-scale"]) $(id).disabled = noPattern;
  // motion and axis
  $("animation").checked = typeof g.fan_animasyonu === "boolean" ? g.fan_animasyonu : !matchMedia("(prefers-reduced-motion: reduce)").matches;
  for (const b of $("axis").querySelectorAll("button")) {
    const s = (b.dataset.y === "1") === (g.eksen_yuzde === true);
    b.classList.toggle("selected", s);
    b.setAttribute("aria-checked", String(s));
  }
}

// ---------------------------------------------------------------- own image and theme file

function base64(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/** SVG text is only drawn as a background; scripts and event attributes are rejected anyway. */
function svgSafe(text) {
  return !/<script/i.test(text) && !/[\s"'/]on[a-z]+\s*=/i.test(text) && !/javascript:/i.test(text);
}

function signatureMatches(bytes, kind) {
  if (kind === "svg") return /<svg[\s>]/i.test(new TextDecoder().decode(bytes));
  if (kind === "png") return [0x89, 0x50, 0x4e, 0x47].every((b, i) => bytes[i] === b);
  if (kind === "jpeg") return bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff;
  return true;
}

/** Validates the chosen image file and returns it as a data URL (on error: Error with a dictionary text). */
export async function readImage(file) {
  if (file.size > IMAGE_LIMIT) throw new Error(t("appearance.image_too_large"));
  const name = file.name.toLowerCase();
  const kind = /\.svg$/.test(name) ? "svg" : /\.png$/.test(name) ? "png" : /\.jpe?g$/.test(name) ? "jpeg" : null;
  if (!kind) throw new Error(t("appearance.image_type"));
  const bytes = new Uint8Array(await file.arrayBuffer().catch((e) => {
    console.error("could not read the file", e);
    throw new Error(t("error.file_read"));
  }));
  if (!signatureMatches(bytes, kind)) throw new Error(t("appearance.image_type"));
  if (kind === "svg" && !svgSafe(new TextDecoder().decode(bytes))) throw new Error(t("appearance.svg_unsafe"));
  return `data:image/${kind === "svg" ? "svg+xml" : kind};base64,${base64(bytes)}`;
}

/** A data URL from a theme file: checks the type, the size and (for SVG) the content. */
function validateImage(v) {
  const m = typeof v === "string" && v.match(/^data:image\/(png|jpeg|svg\+xml);base64,([A-Za-z0-9+/=]+)$/);
  if (!m || m[2].length > Math.ceil(IMAGE_LIMIT / 3) * 4) return null;
  let bytes;
  try {
    bytes = Uint8Array.from(atob(m[2]), (c) => c.charCodeAt(0));
  } catch {
    return null;
  }
  const svg = m[1] === "svg+xml";
  if (!signatureMatches(bytes, svg ? "svg" : m[1])) return null;
  return svg && !svgSafe(new TextDecoder().decode(bytes)) ? null : v;
}

/** Validates the text of a theme file; returns the valid appearance fields or throws an Error. */
export function parseThemeFile(text) {
  let v;
  try {
    v = JSON.parse(text);
  } catch {
    throw new Error(t("appearance.not_a_theme"));
  }
  if (object(v).tip !== THEME_TYPE || typeof v.gorunum !== "object") throw new Error(t("appearance.not_a_theme"));
  const g = object(v.gorunum);
  const result = Object.fromEntries(THEME_FIELDS.map((k) => [k, undefined]));
  result.mod = "ozel";
  result.hazir = PRESET_THEMES.some((h) => h.id === g.hazir) ? g.hazir : "klasik";
  const colors = {};
  for (const k of [...COLOR_NAMES, "cizgi"]) if (COLOR.test(object(g.renkler)[k] ?? "")) colors[k] = g.renkler[k];
  if (Object.keys(colors).length) result.renkler = colors;
  if (g.desen === null || PATTERNS.some((d) => d.slug === g.desen)) result.desen = g.desen;
  if (g.desen === "resim") {
    const r = validateImage(g.desen_resmi);
    if (!r) throw new Error(t("appearance.theme_image"));
    result.desen = "resim";
    result.desen_resmi = r;
  }
  if (COLOR.test(g.desen_renk ?? "")) result.desen_renk = g.desen_renk;
  for (const [k, a, b] of [["opak", 0, 40], ["olcek", 0.5, 4], ["aci", 0, 180]]) {
    if (Number.isFinite(g[k])) result[k] = clamp(g[k], a, b);
  }
  return result;
}

/** Imports the text of a theme file (button or drag and drop). */
export async function importTheme(text) {
  let g;
  try {
    if (text.length > THEME_LIMIT) throw new Error(t("appearance.theme_too_large"));
    g = parseThemeFile(text);
  } catch (e) {
    app.showError(e.message);
    return;
  }
  if (await saveAppearance(g)) app.showInfo(t("appearance.theme_imported"));
}

function themeJson() {
  const g = appearance();
  const theme = {};
  for (const k of THEME_FIELDS) if (g[k] !== undefined) theme[k] = g[k];
  if (theme.desen !== "resim") delete theme.desen_resmi;
  theme.hazir ??= "klasik";
  return JSON.stringify({ tip: THEME_TYPE, surum: 1, gorunum: theme }, null, 2);
}

async function exportTheme() {
  try {
    if (await app.invoke("export_theme_to_file", { json: themeJson() })) app.showInfo(t("appearance.theme_exported"));
  } catch (e) {
    app.showError(app.translateError(e));
  }
}

/** The file's text; if it can't be read (moved, deleted, locked) shows an error banner and returns null. */
export async function fileText(file) {
  try {
    return await file.text();
  } catch (e) {
    console.error("could not read the file", e);
    app.showError(t("error.file_read"));
    return null;
  }
}

/** File picker: passes the chosen file to `f`, then resets the selection (so the same file can be chosen again). */
export function filePicker(input, f) {
  input.addEventListener("change", async () => {
    const d = input.files?.[0];
    input.value = "";
    if (d) await f(d);
  });
}

// ---------------------------------------------------------------- fan

const wholeNumber = (el) => {
  const n = Number(el.value);
  return el.value.trim() !== "" && Number.isFinite(n) ? Math.round(n) : null;
};

function drawFan(a) {
  const type = a.fan_tipi?.tip ?? "noctua";
  for (const r of document.querySelectorAll('input[name="fan-type"]')) r.checked = r.value === type;
  const [min, max] = app.fanLimits(a.fan_tipi);
  value($("f-min"), min);
  value($("f-max"), max);
  // if the fields returned to the saved (valid) values, the old error should not stay
  if (readLimits()) $("f-error").textContent = "";
  $("f-min").disabled = $("f-max").disabled = type !== "ozel";
  for (const id of ["f-fallback", "f-exit"]) {
    $(id).min = min;
    $(id).max = max;
  }
  value($("f-fallback"), a.yedek_rpm);
  const kind = a.cikis?.tur ?? "kutuya_birak";
  for (const r of document.querySelectorAll('input[name="exit"]')) r.checked = r.value === kind;
  value($("f-exit"), clamp(a.cikis?.rpm ?? 1000, min, max));
}

/** The limits in the fields: [min, max] if valid, otherwise null. */
function readLimits() {
  const min = wholeNumber($("f-min"));
  const max = wholeNumber($("f-max"));
  return min !== null && max !== null && min >= 300 && max <= 2800 && min < max ? [min, max] : null;
}

function saveLimits() {
  const s = readLimits();
  $("f-error").textContent = s ? "" : t("fan.limit_error");
  if (s) app.changeSettings((a) => { a.fan_tipi = { tip: "ozel", min: s[0], max: s[1] }; });
}

function saveExit(kind) {
  const [min, max] = app.fanLimits();
  const rpm = clamp(wholeNumber($("f-exit")) ?? 1000, min, max);
  $("f-exit").value = rpm;
  app.changeSettings((a) => { a.cikis = kind === "sabit" ? { tur: kind, rpm } : { tur: kind }; });
}

// ---------------------------------------------------------------- sensors

const SENSORS = [["cekirdek", "core_c", "s-core"], ["hotspot", "hotspot_c", "s-hotspot"], ["bellek", "memory_c", "s-memory"]];

function temperature(c, a) {
  if (c == null) return "—";
  return a?.birim_f ? `${Math.round(c * 9 / 5 + 32)} °F` : `${Math.round(c)} °C`;
}

let gpuKey = null;

function drawSensors(a) {
  const d = app.status();
  // graphics card choice: Automatic + the names reported by the service (+ a saved name that is not present now)
  const names = [...(d?.gpu_names ?? [])];
  if (a.gpu_adi && !names.includes(a.gpu_adi)) names.push(a.gpu_adi);
  const select = $("gpu-select");
  const key = JSON.stringify([langCode(), names, d?.gpu_names ?? []]);
  if (key !== gpuKey) {
    gpuKey = key;
    const automatic = new Option(t("sensor.automatic"), "");
    select.replaceChildren(automatic, ...names.map((name) => new Option(
      (d?.gpu_names ?? []).includes(name) ? name : t("sensor.card_missing", { name }), name)));
  }
  if (notTyping(select)) select.value = a.gpu_adi ?? "";
  // live values
  const g = d?.gpu ?? null;
  $("s-case").textContent = temperature(d?.case_c, a);
  for (const [, field, id] of SENSORS) {
    const td = $(id);
    const missing = g !== null && g[field] == null;
    td.classList.toggle("none", missing);
    td.textContent = missing ? t("sensor.not_provided") : temperature(g?.[field], a);
  }
  // the active profile's GPU sensor
  const p = app.activeProfile(a);
  $("s-profile-title").textContent = t("sensor.profile", { name: app.displayName(p) });
  for (const r of document.querySelectorAll('input[name="profile-sensor"]')) {
    const field = SENSORS.find(([s]) => s === r.value)[1];
    const missing = g !== null && g[field] == null;
    r.checked = p?.gpu_sensor === r.value;
    r.disabled = missing && !r.checked;
    r.closest("label").querySelector(".not-provided").classList.toggle("hidden", !missing);
  }
}

// ---------------------------------------------------------------- startup, notifications, language

function drawStartup(a) {
  $("start-windows").checked = !!a.windows_ile_baslat;
  $("start-tray").checked = !!a.tepside_baslat;
}

const THRESHOLDS = [["case", "kasa_esik", 30, 80, 50], ["gpu", "gpu_esik", 50, 110, 95]];

function drawNotifications(a) {
  const b = object(a.bildirimler);
  for (const [k, field, , , fallback] of THRESHOLDS) {
    const enabled = b[field] != null;
    $("n-" + k).checked = enabled;
    $(`n-${k}-c`).disabled = !enabled;
    value($(`n-${k}-c`), b[field] ?? fallback);
  }
  $("n-fan").checked = b.fan_durdu !== false;
  $("n-connection").checked = b.baglanti !== false;
  $("n-synapse").checked = b.synapse !== false;
}

function saveThreshold(k) {
  const [, field, low, high, fallback] = THRESHOLDS.find((e) => e[0] === k);
  const enabled = $("n-" + k).checked;
  const v = clamp(wholeNumber($(`n-${k}-c`)) ?? fallback, low, high);
  $(`n-${k}-c`).value = v;
  app.changeSettings((a) => {
    a.bildirimler = { ...object(a.bildirimler), [field]: enabled ? v : null };
  });
}

function drawLanguage() {
  for (const r of document.querySelectorAll('input[name="language"]')) r.checked = r.value === langCode();
}

// ---------------------------------------------------------------- wizard

let step = 1;

function drawWizard() {
  const k = $("wizard-layer");
  for (const d of k.querySelectorAll("[data-step]")) d.classList.toggle("hidden", Number(d.dataset.step) !== step);
  k.querySelectorAll(".steps i").forEach((x, i) => x.classList.toggle("done", i < step));
  $("wizard-back").style.visibility = step === 1 ? "hidden" : "visible";
  $("wizard-next").textContent = t(step === 3 ? "wizard.finish" : "wizard.next");
  k.querySelector("#wizard-title")?.removeAttribute("id");
  k.querySelector(`[data-step="${step}"] h3`).id = "wizard-title";
  // step 1: enclosure status (live)
  const d = app.status();
  const h = k.querySelector('[data-step="1"] h3');
  if (d?.connected) {
    h.textContent = t("wizard.found");
    $("wizard-enclosure").textContent = d.case_c == null
      ? t("wizard.found_no_case", { rpm: d.fan_rpm ?? "—" })
      : t("wizard.found_description", { rpm: d.fan_rpm ?? "—", case: temperature(d.case_c, app.settings()) });
  } else {
    h.textContent = t("wizard.not_found");
    $("wizard-enclosure").textContent = t("wizard.not_found_description");
  }
  $("wizard-synapse").classList.toggle("hidden", !d || d.synapse === "Off");
}

export function openWizard() {
  step = 1;
  drawWizard();
  openDialog($("wizard-layer"), $("wizard-next"));
}

/** `apply` false: Esc (skip) — the choices are not applied and the wizard does not open again. Since it is
 *  not known which fan is installed, the enclosure's own fan is saved (except when migrated from 1.1). Starting with
 *  Windows stays as it is too: until the wizard is done the shell takes that setting from the Run entry. */
async function finishWizard(apply) {
  closeDialog($("wizard-layer"));
  const fan = document.querySelector('input[name="wizard-fan"]:checked')?.value ?? "noctua";
  const autostart = document.querySelector('input[name="wizard-start"]:checked')?.value !== "0";
  await app.changeSettings((a) => {
    // If the settings file could not be read at startup the wizard may have opened for nothing: the real settings are kept.
    if (a.sihirbaz_tamam) return app.CANCEL;
    a.sihirbaz_tamam = true;
    if (!apply) {
      if (!a.tasindi) a.fan_tipi = { tip: "stok" };
      return undefined;
    }
    a.fan_tipi = fan === "ozel" ? { tip: "ozel", min: 400, max: 1800 } : { tip: fan };
    a.windows_ile_baslat = autostart;
    if (autostart) a.tepside_baslat = true;
    return undefined;
  });
  if (apply && fan === "ozel") openSettings("fan");
}

// ---------------------------------------------------------------- setup

/** Takes the context and connects the events; called once. */
export function setUpSettings(context) {
  app = context;
  const settingsLayer = $("settings-layer");
  const wizardLayer = $("wizard-layer");
  trapFocus(settingsLayer, () => closeDialog(settingsLayer));
  trapFocus(wizardLayer, () => finishWizard(false));
  // Banner slot inside the dialog (errors/infos appear here while the dialog is open)
  const banner = document.createElement("div");
  banner.id = "settings-banner";
  banner.className = "settings-banner";
  $("settings-body").prepend(banner);

  for (const n of $("settings-nav").querySelectorAll("button")) n.addEventListener("click", () => selectSection(n.dataset.b));
  $("settings-close").addEventListener("click", () => closeDialog(settingsLayer));
  document.addEventListener("open-settings", (e) => openSettings(e.detail?.section));

  // appearance
  $("mode-preset").addEventListener("click", () => saveAppearance({ mod: "hazir" }));
  $("mode-custom").addEventListener("click", () => saveAppearance({ mod: "ozel" }));
  $("p-color").addEventListener("input", () => preview({ desen_renk: $("p-color").value }));
  $("p-color").addEventListener("change", () => saveAppearance({ mod: "ozel", desen_renk: $("p-color").value }));
  for (const [id, field, , format] of PATTERN_SETTINGS) {
    $(id).addEventListener("input", () => {
      $(id + "-d").textContent = format(Number($(id).value));
      preview({ [field]: Number($(id).value) });
    });
    $(id).addEventListener("change", () => saveAppearance({ mod: "ozel", [field]: Number($(id).value) }));
  }
  $("animation").addEventListener("change", () => saveAppearance({ fan_animasyonu: $("animation").checked }));
  for (const b of $("axis").querySelectorAll("button")) {
    b.addEventListener("click", () => saveAppearance({ eksen_yuzde: b.dataset.y === "1" }));
  }
  $("pattern-upload").addEventListener("click", () => $("pattern-file").click());
  $("pattern-remove").addEventListener("click", removeImage);
  let imageError = null;
  filePicker($("pattern-file"), async (d) => {
    try {
      const data = await readImage(d);
      app.removeBanner(imageError);
      await saveAppearance({ mod: "ozel", desen: "resim", desen_resmi: data });
    } catch (e) {
      imageError = app.showError(e.message ?? String(e));
    }
  });
  $("theme-export").addEventListener("click", exportTheme);
  $("theme-import").addEventListener("click", () => $("theme-file").click());
  filePicker($("theme-file"), async (d) => {
    if (d.size > THEME_LIMIT) {
      app.showError(t("appearance.theme_too_large"));
      return;
    }
    const text = await fileText(d);
    if (text !== null) await importTheme(text);
  });

  // fan
  for (const r of document.querySelectorAll('input[name="fan-type"]')) {
    r.addEventListener("change", () => {
      $("f-error").textContent = "";
      if (r.value !== "ozel") {
        app.changeSettings((a) => { a.fan_tipi = { tip: r.value }; });
        return;
      }
      const [min, max] = app.fanLimits();
      app.changeSettings((a) => { a.fan_tipi = { tip: "ozel", min, max }; });
    });
  }
  $("f-min").addEventListener("change", saveLimits);
  $("f-max").addEventListener("change", saveLimits);
  $("f-fallback").addEventListener("change", () => {
    const [min, max] = app.fanLimits();
    const v = clamp(wholeNumber($("f-fallback")) ?? 1000, min, max);
    $("f-fallback").value = v;
    app.changeSettings((a) => { a.yedek_rpm = v; });
  });
  for (const r of document.querySelectorAll('input[name="exit"]')) r.addEventListener("change", () => saveExit(r.value));
  $("f-exit").addEventListener("change", () => saveExit("sabit"));

  // sensors
  $("gpu-select").addEventListener("change", () => {
    const v = $("gpu-select").value;
    app.changeSettings((a) => { a.gpu_adi = v || null; });
  });
  for (const r of document.querySelectorAll('input[name="profile-sensor"]')) {
    r.addEventListener("change", () => app.changeActiveProfile((p) => { p.gpu_sensor = r.value; }));
  }

  // startup, notifications, language
  $("start-windows").addEventListener("change", (e) => app.changeSettings((a) => { a.windows_ile_baslat = e.target.checked; }));
  $("start-tray").addEventListener("change", (e) => app.changeSettings((a) => { a.tepside_baslat = e.target.checked; }));
  for (const [k] of THRESHOLDS) {
    $("n-" + k).addEventListener("change", () => saveThreshold(k));
    $(`n-${k}-c`).addEventListener("change", () => saveThreshold(k));
  }
  for (const [id, field] of [["n-fan", "fan_durdu"], ["n-connection", "baglanti"], ["n-synapse", "synapse"]]) {
    $(id).addEventListener("change", (e) => app.changeSettings((a) => {
      a.bildirimler = { ...object(a.bildirimler), [field]: e.target.checked };
    }));
  }
  for (const r of document.querySelectorAll('input[name="language"]')) {
    r.addEventListener("change", async () => {
      await app.loadLanguage(r.value);
      app.changeSettings((a) => { a.dil = r.value; });
    });
  }

  // wizard
  $("wizard-next").addEventListener("click", () => {
    if (step === 3) {
      finishWizard(true);
      return;
    }
    step++;
    drawWizard();
    $("wizard-next").focus();
  });
  $("wizard-back").addEventListener("click", () => {
    step = Math.max(1, step - 1);
    drawWizard();
    (step === 1 ? $("wizard-next") : $("wizard-back")).focus();
  });
}

/** Rebuilds the dynamic parts when the language changes. */
export function settingsLanguageChanged() {
  patternKey = null;
  gpuKey = null;
  drawSettings();
}

/** The status that arrives every second: updates the open section if it shows live values. */
export function settingsStatus() {
  if (wizardOpen()) drawWizard();
  if (settingsOpen() && section === "sensors") drawSensors(app.settings());
}
