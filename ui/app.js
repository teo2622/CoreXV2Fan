// Main window: status, tabs, banners, light, rotor, profile row.
// Outside Tauri (in a browser) fake_tauri.js provides fake data with the same command and event names.

import { applyTheme } from "./themes.js";
import { curveEditor } from "./curve_editor.js";
import { t, chooseLang, loadDictionary, applyTexts, decimal, percentText } from "./i18n.js";
import {
  setUpSettings, drawSettings, settingsStatus, settingsLanguageChanged, settingsOpen, openWizard, wizardOpen, importTheme,
  filePicker, fileText, THEME_LIMIT,
} from "./settings.js";

if (!window.__TAURI__) await import("./fake_tauri.js");

export const invoke = window.__TAURI__.core.invoke;
const listen = window.__TAURI__.event.listen;

const $ = (id) => document.getElementById(id);

/** The last settings read (Settings, core/src/settings.rs). */
export let settings = null;
/** The last StatusSummary received (core/src/service.rs). */
export let lastStatus = null;

// ---------------------------------------------------------------- settings

let queue = Promise.resolve();
/** If the changeSettings function returns this, nothing is saved (what was to be changed is gone). */
const CANCEL = Symbol("cancel");

/**
 * Read-change-write of the settings. The tray menu can change the settings too, so the current settings
 * are read every time and changes are written one after another. After saving, the version normalized by
 * the shell is read again and drawn (the local copy is not trusted).
 * If `f` returns a value, changeSettings' promise resolves with it; undefined if saving failed.
 * If `f` returns CANCEL nothing is written and the promise resolves with CANCEL.
 * If `errorAction` ([label, function]) is given it is shown next to "Close" in the error banner;
 * `onErrorBanner(banner)` gives the opened error banner to the caller.
 */
export function changeSettings(f, errorAction = null, onErrorBanner = null) {
  const job = queue.then(async () => {
    const a = await invoke("get_settings");
    const result = f(a);
    if (result !== CANCEL) autostartWarning(await invoke("save_settings", { settings: a }));
    settings = await invoke("get_settings");
    drawAll();
    return result;
  });
  queue = job.catch((e) => {
    const m = translateError(e);
    // an error from the shell that starts with "Settings could not be saved: ..." already explains itself
    const b = showError(m.startsWith(t("error.save_prefix")) ? m : t("error.save", { error: m }), errorAction);
    onErrorBanner?.(b);
    refreshSettings();
  });
  return job.catch(() => undefined);
}

let autostartBanner = null;

/** A warning banner if the shell saved the settings but could not write the start-with-Windows entry
 *  (`reason` is set); the save succeeded. The same warning is not announced again while visible and goes away once fixed. */
function autostartWarning(reason) {
  if (!reason) {
    removeLocalBanner(autostartBanner);
    autostartBanner = null;
    return;
  }
  const text = t("error.startup", { error: reason });
  if (autostartBanner?.isConnected && autostartBanner.firstElementChild.textContent === text) return;
  autostartBanner = localBanner("", "status", text);
}

async function refreshSettings() {
  try {
    settings = await invoke("get_settings");
    drawAll();
  } catch (e) {
    showError(t("error.read", { error: translateError(e) }));
  }
}

/** The active profile; the single source of truth is `aktif_profil` in the settings. */
export function activeProfile(a = settings) {
  return a?.profiller.find((p) => p.ad === a.aktif_profil) ?? a?.profiller[0] ?? null;
}

const NAME_LIMIT = 32; // same as profile::validate_name (characters)

/** Same rule as profile::validate_name: trimmed, 1-32 characters, no control characters.
 *  The trimmed name if valid, otherwise null. */
export function validateName(name) {
  const a = name.trim();
  const n = [...a].length;
  return n >= 1 && n <= NAME_LIMIT && !/\p{Cc}/u.test(a) ? a : null;
}

/** A free name for a copy of profile `p`: displayed name + " (özel)" / " (custom)", then "(özel 2)",
 *  "(özel 3)"… if taken; the base is truncated beyond 32 characters. The name is saved and does not change with the language. */
function customName(p, a) {
  const name = displayName(p) || t("profile.group");
  const label = t("profile.custom_suffix");
  const exists = (x) => a.profiller.some((q) => q.ad === x);
  for (let n = 1; ; n++) {
    const suffix = n === 1 ? ` (${label})` : ` (${label} ${n})`;
    const base = [...name].slice(0, NAME_LIMIT - [...suffix].length).join("").trimEnd();
    const candidate = base + suffix;
    if (!exists(candidate)) return candidate;
  }
}

/**
 * Makes the active profile of settings `a` editable and returns it.
 * Presets can't be edited because they are rebuilt when saving: on the first edit a user profile named
 * "<name> (özel)" (customName) is copied from it and made active. If a copy was made, `newName` is
 * set (the caller announces it with `announceCopy(newName)`). Curve edits use this too.
 */
export function editableProfile(a) {
  const p = activeProfile(a);
  if (!p || !p.hazir) return { profile: p, newName: null };
  const copy = JSON.parse(JSON.stringify(p));
  copy.ad = customName(p, a);
  copy.hazir = false;
  a.profiller.push(copy);
  a.aktif_profil = copy.ad;
  return { profile: copy, newName: copy.ad };
}

let copyBanner = null; // { banner, name }: the "built-in profiles don't change" notice and the copy it describes

/** A short notice when a preset has been copied. */
export function announceCopy(newName) {
  if (newName) copyBanner = { banner: showInfo(t("profile.copied", { name: newName })), name: newName };
}

/** If the copy the banner describes was deleted or renamed, the notice goes away too. */
function checkCopyBanner() {
  if (!copyBanner || settings.profiller.some((p) => p.ad === copyBanner.name)) return;
  removeLocalBanner(copyBanner.banner);
  copyBanner = null;
}

/** Changes the source or GPU sensor of the active profile. These are kept in presets as well
 *  (Settings::normalize keeps them), no copy is made; for curves see `editableProfile`. */
export function changeActiveProfile(f) {
  return changeSettings((a) => {
    const p = activeProfile(a);
    if (!p) return CANCEL;
    f(p);
    return undefined;
  });
}

/** (lowest, highest) rpm; same as FanType::limits. */
export function fanLimits(t = settings?.fan_tipi) {
  if (t?.tip === "stok") return [1000, 2800];
  if (t?.tip === "ozel") {
    const min = Math.min(2800, Math.max(300, t.min));
    return [min, Math.min(2800, Math.max(min, t.max))];
  }
  return [400, 1800];
}

/** Request to open the settings dialog (settings.js listens). Section: "appearance", "fan", "sensors", ... */
export function openSettings(section) {
  document.dispatchEvent(new CustomEvent("open-settings", { detail: { section } }));
}

// ---------------------------------------------------------------- formatting

const fahrenheit = () => !!settings?.birim_f;
function temperature(c) {
  if (c == null) return "—";
  return fahrenheit() ? `${Math.round(c * 9 / 5 + 32)} °F` : `${Math.round(c)} °C`;
}
const percent = (x, high) => `${Math.max(0, Math.min(100, (x / high) * 100))}%`;

function bar(id, ratio) {
  $(id).style.width = ratio ?? "0%";
}

// ---------------------------------------------------------------- banners

// [class, dictionary key (fixed, trusted HTML), action: [label key, function] | null]
const BANNER = {
  SynapseInfo: ["info", "banner.synapse_info", null],
  SynapseControls: ["", "banner.synapse_controls", ["general.try_again", () => invoke("try_again").catch((e) => showError(translateError(e)))]],
  WaitingForCase: ["info", "banner.waiting_for_case", null],
  NoGpu: ["", "banner.no_gpu", ["settings.sensors", () => openSettings("sensors")]],
  NoEnclosure: ["error", "banner.no_enclosure", null],
  EnclosureRejecting: ["", "banner.enclosure_rejecting", null],
};

let bannerKey = null;

function createBanner(cls, text, button, plainText = false) {
  const b = document.createElement("div");
  b.className = "banner " + cls;
  const s = document.createElement("span");
  if (plainText) s.textContent = text; // may come from outside (file, service, profile name)
  else s.innerHTML = text; // only the fixed banner texts of the dictionary
  b.append(s);
  if (button) {
    const d = document.createElement("button");
    d.className = "button";
    d.textContent = button[0];
    d.addEventListener("click", button[1]);
    b.append(d);
  }
  return b;
}

function drawBanners(list) {
  const key = list.join(",");
  if (key === bannerKey) return; // don't make the screen reader read it again every second
  bannerKey = key;
  const k = $("banners");
  const items = list.filter((b) => BANNER[b]).map((b) => {
    const [cls, text, action] = BANNER[b];
    return createBanner(cls, t(text), action && [t(action[0]), action[1]]);
  });
  k.replaceChildren(...items);
  k.classList.toggle("hidden", items.length === 0);
}

/** Where the banner goes: inside the dialog while the settings are open (the background is inert), otherwise in the main window. */
const bannerSlot = () => (settingsOpen() ? $("settings-banner") : $("local-banner"));
/** Where focus goes after a banner is closed. */
const focusAfterBanner = () => (settingsOpen() ? $("settings-close") : $("open-settings"));

/** The app's own closable banner (one slot: a new one replaces the old one).
 *  If `action` ([label, function]) is given there is a second button before "Close". Returns the banner. */
function localBanner(cls, role, text, action = null) {
  const k = bannerSlot();
  const b = createBanner(cls, text, [t("general.close"), () => removeLocalBanner(b)], true);
  b.setAttribute("role", role);
  if (action) {
    const d = document.createElement("button");
    d.className = "button";
    d.dataset.action = "";
    d.textContent = action[0];
    d.addEventListener("click", action[1]);
    b.lastElementChild.before(d);
  }
  k.replaceChildren(b);
  k.classList.remove("hidden");
  return b;
}

/** Removes `banner` if it is still visible (e.g. an error that was fixed on the next try). */
function removeLocalBanner(banner) {
  if (!banner?.isConnected) return;
  const k = banner.parentElement;
  const focusInside = banner.contains(document.activeElement);
  banner.remove();
  k.classList.toggle("hidden", k.childElementCount === 0);
  if (focusInside) focusAfterBanner().focus();
}

/** Removes the banner's action button, its text and "Close" stay (when the action no longer applies). */
function removeBannerAction(banner) {
  const d = banner?.querySelector("[data-action]");
  if (!d) return;
  if (d === document.activeElement) d.nextElementSibling?.focus();
  d.remove();
}

/** Closable error banner (errors when saving settings or importing a profile); with an optional action
 *  button ([label, function], e.g. "Try again"). */
export function showError(text, action = null) {
  console.error(text);
  return localBanner("error", "alert", text, action);
}

const INFO_MS = 8000;

/** Closable info banner; closes by itself after a while. It waits while being read (mouse or focus
 *  on it) and while the curve is dragged: the page shifting on close would move the point away from the cursor. */
export function showInfo(text) {
  const b = localBanner("info", "status", text);
  const close = () => {
    if (!b.isConnected) return;
    if (b.matches(":hover, :focus-within") || editor?.busy()) setTimeout(close, 1000);
    else removeLocalBanner(b);
  };
  setTimeout(close, INFO_MS);
  return b;
}

// ---------------------------------------------------------------- rotor
// Turns faster as the speed rises; does not show the real speed (1800 rpm = 30 turns/s, which looks still to the eye).
// 400 rpm = 2.4 s/turn, 1800 rpm = 0.5 s/turn, linear in between; clamped outside the range.
// If the fan is stopped (0 rpm) the drawing slows down and stops too.

const reduceMq = matchMedia("(prefers-reduced-motion: reduce)");
const BASE_TURN_MS = 2400;
// Heavy like a real fan: the speed approaches its target with these time constants (s), not at once.
const SPEED_UP_S = 0.9;
const SLOW_DOWN_S = 1.5;
// Frame rate while the window is not in front: turning at the display's full rate wastes CPU.
const BACKGROUND_FPS = 30;
let rotorAnim = null;
let rotorRate = 0.05; // current playbackRate
let rotorTarget = null;
let rotorFrame = null; // the requestAnimationFrame running while the speed changes
let rotorTime = 0;

export function turnSeconds(rpm) {
  const r = Math.min(1800, Math.max(400, rpm));
  return 2.4 - ((r - 400) / 1400) * 1.9;
}

function animationOn() {
  const g = settings?.gorunum;
  return typeof g?.fan_animasyonu === "boolean" ? g.fan_animasyonu : !reduceMq.matches;
}

function drawRotor(rpm) {
  if (rpm == null || !animationOn()) {
    if (rotorFrame !== null) cancelAnimationFrame(rotorFrame);
    rotorFrame = null;
    rotorAnim?.pause();
    return;
  }
  rotorAnim ??= $("rotor").animate(
    [{ transform: "rotate(0deg)" }, { transform: "rotate(-360deg)" }], // counterclockwise seen from the front
    { duration: BASE_TURN_MS, iterations: Infinity },
  );
  rotorTarget = rpm > 0 ? 2.4 / turnSeconds(rpm) : 0;
  if (rotorTarget === 0 && rotorRate === 0) {
    rotorAnim.pause();
    return;
  }
  smoothRotor();
  if (rotorAnim.playState !== "running") {
    rotorAnim.playbackRate = rotorRate;
    rotorAnim.play();
  }
  // Once the speed has settled the frame loop stops; the browser keeps the rotation going.
  if (rotorRate !== rotorTarget && rotorFrame === null) {
    rotorTime = 0;
    rotorFrame = requestAnimationFrame(rotorStep);
  }
}

// Smooth in front, stepped in the background; the number of steps gives ~30 frames/s for the speed.
function smoothRotor() {
  if (!rotorAnim || !rotorTarget) return; // the number of steps can't be calculated while stopped
  const steps = Math.round((2.4 / rotorTarget) * BACKGROUND_FPS);
  const easing = document.hasFocus() ? "linear" : `steps(${steps})`;
  const effect = rotorAnim.effect;
  if (effect.getTiming().easing !== easing) effect.updateTiming({ easing });
}
addEventListener("focus", smoothRotor);
addEventListener("blur", smoothRotor);

function rotorStep(now) {
  const dt = rotorTime ? Math.min(0.25, (now - rotorTime) / 1000) : 1 / 60;
  rotorTime = now;
  const difference = rotorTarget - rotorRate;
  rotorRate += difference * (1 - Math.exp(-dt / (difference > 0 ? SPEED_UP_S : SLOW_DOWN_S)));
  const settled = Math.abs(rotorTarget - rotorRate) < (rotorTarget > 0 ? 0.004 : 0.02);
  if (settled) rotorRate = rotorTarget;
  rotorAnim.playbackRate = rotorRate; // the angle is kept, the rotor does not jump
  if (rotorRate === 0) rotorAnim.pause();
  // Motion blur: as the speed rises the blades' trail appears and the grooves on the surface disappear.
  const blur = Math.min(1, Math.max(0, (rotorRate - 1.05) / 2.6));
  $("rotor-blur").setAttribute("opacity", blur.toFixed(3));
  $("rotor-grooves").setAttribute("opacity", (0.45 * (1 - blur)).toFixed(3));
  rotorFrame = settled ? null : requestAnimationFrame(rotorStep);
}
reduceMq.addEventListener("change", () => drawRotor(lastStatus?.fan_rpm));

// ---------------------------------------------------------------- light

let light = { acik: true, parlaklik: 60, efekt: "Sabit", ekran_kapaninca_sondur: true };
let previewTimer = null;

function drawLight() {
  const p = light.acik ? light.parlaklik : 0;
  const logo = $("logo");
  logo.setAttribute("opacity", Math.max(p / 100, 0.08));
  logo.classList.toggle("breathing", light.efekt === "Nefes" && p > 0);
  const text = p === 0 ? t("light.logo_off")
    : t("light.logo_status", { percent: percentText(p), effect: t(light.efekt === "Nefes" ? "light.breathing_lower" : "light.static_lower") });
  $("logo-status").textContent = text;
  $("enclosure-button").setAttribute("aria-label", t("light.open_status", { status: text }));
  $("brightness").value = light.parlaklik;
  $("brightness-value").textContent = percentText(light.parlaklik);
  for (const b of $("effect").querySelectorAll("button")) {
    const s = b.dataset.e === light.efekt;
    b.classList.toggle("selected", s);
    b.setAttribute("aria-checked", String(s));
  }
  $("display-off").checked = light.ekran_kapaninca_sondur;
}

// While the user drags the slider or a preview is pending, the saved setting is not written to the screen.
let dragging = false;
let lastAppliedLight = null; // the saved light last written to the screen (JSON)

const lightBusy = () => dragging || previewTimer !== null;

/** Writes the saved light setting to the screen if it changed and the user is not interacting. */
function lightFromSettings(saved) {
  if (!saved || lightBusy()) return;
  const j = JSON.stringify(saved);
  if (j === lastAppliedLight) return;
  lastAppliedLight = j;
  light = { ...saved };
  drawLight();
}

function previewLight() {
  clearTimeout(previewTimer);
  previewTimer = setTimeout(() => {
    previewTimer = null;
    invoke("preview_light", { light: { ...light } }).catch((e) => showError(translateError(e)));
  }, 150);
}

/** Saves; a pending preview is cancelled (no old preview should arrive after the save).
 *  Saving also makes the service apply the light. */
function saveLight() {
  clearTimeout(previewTimer);
  previewTimer = null;
  dragging = false;
  const record = { ...light };
  lastAppliedLight = JSON.stringify(record);
  return changeSettings((a) => { a.isik = record; });
}

$("brightness").addEventListener("input", (e) => {
  dragging = true;
  light.parlaklik = Number(e.target.value);
  // A light turned off from the tray turns on again when the slider is moved above 0%.
  if (light.parlaklik > 0) light.acik = true;
  drawLight();
  previewLight();
});
$("brightness").addEventListener("change", saveLight);
// If the window is hidden/closed during a drag, the previewed value is saved
// (so the enclosure isn't left with the previewed light and the settings with the old value).
const saveUnfinished = () => {
  if (lightBusy()) saveLight();
  savePendingCurve();
};
document.addEventListener("visibilitychange", () => { if (document.hidden) saveUnfinished(); });
window.addEventListener("pagehide", saveUnfinished);
for (const b of $("effect").querySelectorAll("button")) {
  b.addEventListener("click", () => {
    light.efekt = b.dataset.e;
    drawLight();
    saveLight();
  });
}
$("display-off").addEventListener("change", (e) => {
  light.ekran_kapaninca_sondur = e.target.checked;
  saveLight();
});

// ---------------------------------------------------------------- tabs

const tabs = [$("tab-fan"), $("tab-light")];
function selectTab(i) {
  tabs.forEach((s, j) => {
    s.classList.toggle("selected", i === j);
    s.setAttribute("aria-selected", String(i === j));
  });
  $("view-fan").classList.toggle("hidden", i !== 0);
  $("view-light").classList.toggle("hidden", i !== 1);
}
tabs.forEach((s, i) => {
  s.addEventListener("click", () => selectTab(i));
  s.addEventListener("keydown", (e) => {
    const direction = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!direction) return;
    e.preventDefault();
    const j = (i + direction + tabs.length) % tabs.length;
    selectTab(j);
    tabs[j].focus();
  });
});
$("enclosure-button").addEventListener("click", () => {
  selectTab(1);
  tabs[1].focus();
});
$("open-settings").addEventListener("click", () => openSettings("fan"));

// ---------------------------------------------------------------- profile row

let profileKey = null;

function selectSegment(container, condition) {
  for (const b of container.querySelectorAll("button")) {
    const s = condition(b);
    b.classList.toggle("selected", s);
    b.setAttribute("aria-checked", String(s));
  }
}

const PRESET_NAMES = { Sessiz: "profile.name_sessiz", Dengeli: "profile.name_dengeli", Performans: "profile.name_performans" };
/** A user profile, but named by 1.1 (when migrating 1.0 settings): shown in the UI language too. */
const OLD_VERSION_NAME = "Önceki ayarım";

/** The profile name shown on screen: presets depend on the language (the saved name does not change). */
export function displayName(p) {
  if (p?.hazir && PRESET_NAMES[p.ad]) return t(PRESET_NAMES[p.ad]);
  if (p && !p.hazir && p.ad === OLD_VERSION_NAME) return t("profile.name_previous");
  return p?.ad ?? "";
}

function drawProfiles() {
  checkCopyBanner();
  const k = $("profiles");
  const names = settings.profiller.map((p) => [p.ad, displayName(p)]);
  const key = JSON.stringify(names);
  if (key !== profileKey) {
    profileKey = key;
    k.replaceChildren(...names.map(([name, shown]) => {
      const b = document.createElement("button");
      b.setAttribute("role", "radio");
      b.dataset.name = name;
      b.textContent = shown;
      b.addEventListener("click", async () => {
        try {
          autostartWarning(await invoke("select_profile", { name }));
        } catch (e) {
          showError(translateError(e));
        }
        await refreshSettings();
      });
      return b;
    }));
  }
  const active = activeProfile()?.ad;
  selectSegment(k, (b) => b.dataset.name === active);
  drawProfilePanel();
}

// ---------------------------------------------------------------- new profile, name, delete, import/export

const PROFILE_LIMIT = 256 * 1024; // maximum size of a profile file (bytes)

// What is open in the profile row: the name form ("new" | "rename") or the delete confirmation ("delete"); null if nothing.
// `name`: the profile to rename/delete. `inProgress`: its save has not finished (not started twice).
let panel = null;

/** The buttons of the profile row, the name form and the delete confirmation. "Rename" and "Delete" are only
 *  visible while the active profile is a user profile. If the active profile was changed from outside (tray), what is open closes. */
function drawProfilePanel() {
  const p = activeProfile();
  if (panel?.name && !panel.inProgress && p?.ad !== panel.name) {
    const focusInside = $("name-form").contains(document.activeElement) || $("delete-confirm").contains(document.activeElement);
    panel = null;
    if (focusInside) {
      $("new-profile").classList.remove("hidden");
      $("new-profile").focus();
    }
  }
  const kind = panel?.kind ?? null;
  const focused = document.activeElement;
  $("new-profile").classList.toggle("hidden", kind !== null);
  for (const id of ["rename-profile", "delete-profile"]) {
    const hidden = kind !== null || !p || p.hazir;
    $(id).classList.toggle("hidden", hidden);
    if (hidden && kind === null && focused === $(id)) $("new-profile").focus();
  }
  $("name-form").classList.toggle("hidden", kind !== "new" && kind !== "rename");
  $("delete-confirm").classList.toggle("hidden", kind !== "delete");
  const question = kind === "delete" ? t("profile.delete_question", { name: displayName({ ad: panel.name }) }) : "";
  if ($("delete-question").textContent !== question) $("delete-question").textContent = question;
}

function nameError(m) {
  $("name-error").textContent = m;
  if (m) $("name-input").setAttribute("aria-invalid", "true");
  else $("name-input").removeAttribute("aria-invalid");
}

/** Name form: "new" (a copy of the active profile) or "rename" (the name of the active user profile). */
function openNameForm(kind) {
  const p = activeProfile();
  if (!p || (kind === "rename" && p.hazir)) return;
  panel = { kind, name: kind === "rename" ? p.ad : null, inProgress: false };
  $("name-input").value = kind === "rename" ? displayName(p) : customName(p, settings);
  // data-i18n* changes too: the right text is written when the language changes
  const label = kind === "rename" ? "profile.change_name" : "profile.new_name";
  $("name-input").dataset.i18nAria = label;
  $("name-input").setAttribute("aria-label", t(label));
  const button = kind === "rename" ? "general.save" : "profile.create";
  $("name-ok").dataset.i18n = button;
  $("name-ok").textContent = t(button);
  nameError("");
  drawProfilePanel();
  $("name-input").focus();
  $("name-input").select();
}

function openDeleteConfirm() {
  const p = activeProfile();
  if (!p || p.hazir) return;
  panel = { kind: "delete", name: p.ad, inProgress: false };
  drawProfilePanel();
  $("delete-cancel").focus();
}

const PANEL_BUTTON = { new: "new-profile", rename: "rename-profile", delete: "delete-profile" };

/** Closes what is open; focus returns to the button that opened it. */
function closePanel() {
  const kind = panel?.kind;
  if (!kind || panel.inProgress) return;
  panel = null;
  nameError("");
  drawProfilePanel();
  $(PANEL_BUTTON[kind]).focus();
}

const profileButton = (name) => [...$("profiles").querySelectorAll("button")].find((x) => x.dataset.name === name);

/** A copy of the active profile named `name`; it becomes the active profile. */
function createProfile(name) {
  return changeSettings((a) => {
    if (a.profiller.some((p) => p.ad === name)) return "exists";
    const source = activeProfile(a);
    if (!source) return "missing";
    const p = JSON.parse(JSON.stringify(source));
    p.ad = name;
    p.hazir = false;
    a.profiller.push(p);
    a.aktif_profil = name;
    return "ok";
  });
}

/** Renames a user profile in place. A pending curve edit is saved under the old name first;
 *  if it can't be saved the name does not change (the error banner is visible). */
async function renameProfile(oldName, name) {
  if (!(await savePendingCurve())) return undefined;
  const result = await changeSettings((a) => {
    const p = a.profiller.find((q) => q.ad === oldName && !q.hazir);
    if (!p) return CANCEL;
    if (a.profiller.some((q) => q !== p && q.ad === name)) return "exists";
    p.ad = name;
    if (a.aktif_profil === oldName) a.aktif_profil = name;
    rename = { oldName, newName: name }; // handed to the editor on the first draw after the save
    return "ok";
  });
  rename = null;
  return result;
}

async function submitNameForm() {
  const job = panel;
  if (!job || job.inProgress || job.kind === "delete") return;
  const error = (m) => {
    nameError(m);
    $("name-input").focus();
  };
  const name = validateName($("name-input").value);
  if (!name) return error(t("error.profile_name"));
  // the name stayed the same (as saved or as shown on screen)
  if (job.kind === "rename" && (name === job.name || name === displayName({ ad: job.name }))) return closePanel();
  if (settings?.profiller.some((p) => p.ad === name)) return error(t("profile.name_exists"));
  job.inProgress = true;
  const result = await (job.kind === "rename" ? renameProfile(job.name, name) : createProfile(name));
  job.inProgress = false;
  if (result === "exists") return error(t("profile.name_exists"));
  if (result === undefined || result === "missing") return drawProfilePanel(); // the error banner is visible; the form stays open
  closePanel();
  if (job.kind === "new") (profileButton(name) ?? $("new-profile")).focus();
}

/** Confirmed delete. The profile's pending curve edit is dropped (so the profile isn't created again);
 *  if the delete can't be saved the edit is scheduled for saving again. */
async function deleteProfile() {
  const job = panel;
  if (job?.kind !== "delete" || job.inProgress) return;
  job.inProgress = true;
  const pending = saveTimer !== null;
  clearTimeout(saveTimer);
  saveTimer = null;
  const result = await changeSettings((a) => {
    const i = a.profiller.findIndex((q) => q.ad === job.name && !q.hazir);
    if (i < 0) return CANCEL;
    a.profiller.splice(i, 1);
    if (a.aktif_profil === job.name) a.aktif_profil = "Dengeli";
    return "ok";
  });
  job.inProgress = false;
  if (result === undefined) {
    if (pending && saveTimer === null) saveTimer = setTimeout(saveCurve, 400);
    drawProfilePanel();
    return;
  }
  if (editor?.profile.ad === job.name || curveProfile?.ad === job.name) {
    // an edit made while the delete was being saved goes too; the undo stack empties with the new name
    clearTimeout(saveTimer);
    saveTimer = null;
    dropCurveEdit();
    const p = activeProfile();
    editor?.replace(clone(p), curveOptions(p));
  }
  panel = null;
  drawProfilePanel();
  (profileButton(activeProfile()?.ad) ?? $("new-profile")).focus();
}

$("new-profile").addEventListener("click", () => openNameForm("new"));
$("rename-profile").addEventListener("click", () => openNameForm("rename"));
$("delete-profile").addEventListener("click", openDeleteConfirm);
$("name-form").addEventListener("submit", (e) => {
  e.preventDefault();
  submitNameForm();
});
$("name-cancel").addEventListener("click", closePanel);
$("delete-cancel").addEventListener("click", closePanel);
$("delete-yes").addEventListener("click", deleteProfile);
for (const id of ["name-form", "delete-confirm"]) {
  $(id).addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    closePanel();
  });
}
$("name-input").addEventListener("input", () => nameError(""));

/** Imports the text of a profile file; an error is shown as a banner and the settings don't change. */
async function importProfile(text) {
  try {
    const name = await invoke("import_profile", { json: text });
    await refreshSettings();
    showInfo(t("profile.imported", { name }));
  } catch (e) {
    showError(t("profile.import_error", { error: translateError(e) }));
  }
}

/** A chosen or dropped .json file: imported as a theme if it is a theme file, otherwise as a profile. */
async function importJsonFile(file) {
  if (!/\.json$/i.test(file.name)) {
    showError(t("profile.import_error", { error: t("error.not_a_profile") }));
    return;
  }
  // a theme file may contain an embedded image; a profile file is small
  if (file.size > THEME_LIMIT) {
    showError(t("profile.import_error", { error: t("profile.too_large") }));
    return;
  }
  const text = await fileText(file);
  if (text === null) return;
  let type = null;
  try {
    type = JSON.parse(text)?.tip;
  } catch {
    // invalid JSON: import_profile gives a readable error
  }
  if (type === "CoreXV2Fan-tema") return importTheme(text);
  if (file.size > PROFILE_LIMIT) {
    showError(t("profile.import_error", { error: t("profile.too_large") }));
    return;
  }
  return importProfile(text);
}

$("import-button").addEventListener("click", () => $("profile-file").click());
filePicker($("profile-file"), async (d) => {
  if (d.size > PROFILE_LIMIT) {
    showError(t("profile.import_error", { error: t("profile.too_large") }));
    return;
  }
  const text = await fileText(d);
  if (text !== null) await importProfile(text);
});

$("export-button").addEventListener("click", async () => {
  const p = activeProfile();
  if (!p) return;
  try {
    if (await invoke("export_profile_to_file", { name: p.ad })) showInfo(t("profile.exported", { name: displayName(p) }));
  } catch (e) {
    showError(translateError(e));
  }
});

// Dropping .json on the window (Tauri's drop handler is off: shell.rs).
{
  const windowElement = $("window");
  let depth = 0;
  const types = (e) => [...(e.dataTransfer?.types ?? [])];
  // no files are accepted while the wizard is open (the window listener disables the drop)
  const hasFile = (e) => types(e).includes("Files") && !wizardOpen();
  windowElement.addEventListener("dragenter", (e) => {
    if (!hasFile(e)) return;
    e.preventDefault();
    depth++;
    windowElement.classList.add("dragging");
  });
  windowElement.addEventListener("dragover", (e) => {
    if (!hasFile(e)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "copy";
  });
  windowElement.addEventListener("dragleave", () => {
    depth = Math.max(0, depth - 1);
    if (depth === 0) windowElement.classList.remove("dragging");
  });
  windowElement.addEventListener("drop", (e) => {
    if (!hasFile(e)) return;
    e.preventDefault();
    depth = 0;
    windowElement.classList.remove("dragging");
    const d = e.dataTransfer.files?.[0];
    if (d) importJsonFile(d);
  });
  // Nothing else can be dropped: a link or file dragged from a browser must not take the window to
  // that address (`on_navigation` in shell.rs is the second barrier). Plain text into a text field is allowed.
  const isTextField = (x) => x instanceof Element && x.matches('input[type="text"], input[type="number"], textarea') && !x.disabled;
  const plainText = (e) => types(e).includes("text/plain") && !types(e).some((x) => x === "text/uri-list" || x === "Files");
  for (const event of ["dragover", "drop"]) {
    window.addEventListener(event, (e) => {
      if (plainText(e) && isTextField(e.target)) return;
      e.preventDefault();
      if (event === "dragover" && e.dataTransfer && !hasFile(e)) e.dataTransfer.dropEffect = "none";
    });
  }
}

for (const b of $("source").querySelectorAll("button")) {
  b.addEventListener("click", () => {
    // when a single source is chosen, that curve also stays in front when switching to "Higher"
    if (b.dataset.k !== "yuksek_olan") frontCurve = b.dataset.k;
    changeActiveProfile((p) => { p.kaynak = b.dataset.k; });
  });
}
$("gpu-sensor").addEventListener("change", (e) => changeActiveProfile((p) => { p.gpu_sensor = e.target.value; }));
for (const b of $("unit").querySelectorAll("button")) {
  b.addEventListener("click", () => changeSettings((a) => { a.birim_f = b.dataset.f === "1"; }));
}

const SENSOR_FIELDS = { hotspot: "hotspot_c", cekirdek: "core_c", bellek: "memory_c" };
const SENSOR_TEXTS = { hotspot: "sensor.hotspot", cekirdek: "sensor.core", bellek: "sensor.memory" };

function drawSource() {
  const p = activeProfile();
  if (!p) return;
  selectSegment($("source"), (b) => b.dataset.k === p.kaynak);
  $("gpu-sensor").classList.toggle("hidden", p.kaynak === "kasa");
  // a sensor the card does not provide can't be chosen (the selected one is still shown)
  const g = lastStatus?.gpu ?? null;
  for (const o of $("gpu-sensor").options) {
    const missing = g !== null && g[SENSOR_FIELDS[o.value]] == null;
    o.disabled = missing && o.value !== p.gpu_sensor;
    const text = t(SENSOR_TEXTS[o.value]) + (missing ? ` (${t("sensor.not_provided_lower")})` : "");
    if (o.textContent !== text) o.textContent = text; // writing it every second makes an open list flicker
  }
  $("gpu-sensor").value = p.gpu_sensor;
  selectSegment($("unit"), (b) => (b.dataset.f === "1") === fahrenheit());
}

// ---------------------------------------------------------------- curve

// The curve in front (being edited) with "Higher"; kept only for this session.
let frontCurve = "kasa";
let editor = null;
// The profile held by the editor (comes with onChange) and, if it was copied from a preset, its source.
let curveProfile = null;
let curveSourceName = null;
let saveTimer = null; // a save delayed by 400 ms is pending
let savesInProgress = 0; // curve saves in the changeSettings queue
// The last curve save failed: the local edit stays on screen as "not saved"; "Try again" or
// the next edit saves it again. It is dropped when switching to another profile.
let unsaved = false;
let curveErrorBanner = null;
let rename = null; // the rename being saved: { oldName, newName }

/** The user is editing the curve or its save has not finished: saved data is not written over the curve. */
const curveBusy = () => !!editor?.busy() || saveTimer !== null || savesInProgress > 0 || unsaved;

function setUnsaved(yes) {
  unsaved = yes;
  $("curve-unsaved").classList.toggle("hidden", !yes);
}
const clone = (x) => JSON.parse(JSON.stringify(x));

function curveOptions(p) {
  return {
    source: p.kaynak,
    front: frontCurve,
    limits: fanLimits(),
    fahrenheit: fahrenheit(),
    axisPercent: settings?.gorunum?.eksen_yuzde === true,
  };
}

/** Every change from the editor: a preset is copied once, saving is delayed by 400 ms. */
function curveChanged(profile) {
  if (profile.hazir) {
    // Presets are rebuilt when saving: on the first change (at the start of a drag) it gets the name
    // "<name> (özel)"; later moves edit this copy. The copy is created when saving.
    const { profile: copy } = editableProfile(clone({ ...settings, aktif_profil: profile.ad }));
    curveSourceName = profile.ad;
    profile.ad = copy.ad;
    profile.hazir = false;
  }
  curveProfile = profile;
  clearTimeout(saveTimer);
  saveTimer = null;
  // Not saved while dragging (so the copy banner doesn't shift the window and move the point away from
  // the cursor); the editor calls onChange again when the drag ends.
  if (!editor?.busy()) saveTimer = setTimeout(saveCurve, 400);
}

/** "Try again" in the error banner. A second click while saving is ignored (so the copied profile isn't
 *  created twice); if saving fails again, a new banner comes with an enabled button. */
function retryCurve() {
  if (savesInProgress > 0) return;
  // not `disabled`: keyboard focus should stay on the button
  curveErrorBanner?.querySelector("[data-action]")?.setAttribute("aria-disabled", "true");
  saveCurve();
}

/** No local edit is left to save: the mark and the old banner's "Try again" go away, its text stays. */
function dropCurveEdit() {
  setUnsaved(false);
  removeBannerAction(curveErrorBanner);
  curveErrorBanner = null;
  curveProfile = null;
  curveSourceName = null;
}

/** Curve saves waiting in the queue: if the profile is renamed meanwhile, they are saved under the new name. */
const runningCurves = new Set();

async function saveCurve() {
  clearTimeout(saveTimer);
  saveTimer = null;
  if (!curveProfile) return;
  const p = clone(curveProfile);
  const sourceName = curveSourceName;
  runningCurves.add(p);
  savesInProgress++;
  try {
    const result = await changeSettings((a) => {
      let target = a.profiller.find((q) => q.ad === p.ad && !q.hazir);
      let newName = null;
      if (!target) {
        // a copy that is not saved yet: its preset source is copied with editableProfile
        if (!sourceName || !a.profiller.some((q) => q.ad === sourceName && q.hazir)) return CANCEL;
        const active = a.aktif_profil;
        a.aktif_profil = sourceName;
        ({ profile: target, newName } = editableProfile(a));
        // if another profile was chosen meanwhile, that choice is kept (the copy is still made)
        if (active !== sourceName) a.aktif_profil = active;
      }
      target.kasa_egrisi = p.kasa_egrisi;
      target.gpu_egrisi = p.gpu_egrisi;
      return { newName };
    }, [t("general.try_again"), retryCurve], (b) => { curveErrorBanner = b; });
    if (result === undefined) {
      // changeSettings showed the error banner with "Try again"; the edit stays local
      setUnsaved(true);
      return;
    }
    if (result === CANCEL) {
      // the profile (or the preset to copy) is gone: not a save error, back to the saved state
      dropCurveEdit();
      return;
    }
    setUnsaved(false);
    removeLocalBanner(curveErrorBanner);
    curveErrorBanner = null;
    const { newName } = result;
    if (newName) {
      if (curveSourceName === sourceName) curveSourceName = null;
      if (curveProfile?.ad === p.ad) curveProfile.ad = newName; // if the name turned out different when saving
      announceCopy(newName);
    }
  } finally {
    runningCurves.delete(p);
    savesInProgress--;
    if (!curveBusy()) drawCurve();
  }
}

/** Writes a pending curve save at once (when the window is hidden/closed, before the profile is renamed).
 *  True if no unsaved edit is left. */
async function savePendingCurve() {
  if (saveTimer !== null || (curveProfile && (editor?.busy() || unsaved))) await saveCurve();
  return !unsaved;
}

/** If the profile was renamed, the profile in the editor gets the new name too: the edit in progress is
 *  saved under the new name and the undo stack is kept (`replace` empties the stack when the name changes). */
function carryRename() {
  if (!rename || !settings.profiller.some((p) => p.ad === rename.newName)) return;
  for (const p of [editor?.profile, curveProfile, ...runningCurves]) if (p?.ad === rename.oldName) p.ad = rename.newName;
}

function drawLegend(p) {
  const k = $("curve-select");
  k.classList.toggle("hidden", p.kaynak !== "yuksek_olan");
  selectSegment(k, (b) => b.dataset.e === frontCurve);
}

function selectCurve(k) {
  frontCurve = k;
  const p = activeProfile();
  if (p) drawLegend(p);
  editor?.configure({ front: k });
}

for (const b of $("curve-select").querySelectorAll("button")) b.addEventListener("click", () => selectCurve(b.dataset.e));

function drawCurve() {
  const p = activeProfile();
  if (!p) return;
  carryRename();
  if (!editor) {
    editor = curveEditor($("curve"), {
      profile: clone(p), ...curveOptions(p), onChange: curveChanged, onCurveSelected: selectCurve,
    });
  } else if (unsaved && !editor.busy() && saveTimer === null && savesInProgress === 0
      && p.ad !== editor.profile.ad && p.ad !== curveSourceName) {
    // switched to another profile with an edit that could not be saved: the edit is dropped, the error text stays
    dropCurveEdit();
    editor.replace(clone(p), curveOptions(p));
  } else if (curveBusy()) {
    // only the display (unit, limits, source) is updated, not the data
    editor.configure(curveOptions(p));
  } else {
    curveProfile = null;
    curveSourceName = null;
    editor.replace(clone(p), curveOptions(p));
  }
  drawLegend(p);
  editor.draw(lastStatus);
}

// ---------------------------------------------------------------- status

/** Draws the StatusSummary (arrives every second with the "status" event). */
export function drawStatus(d) {
  // If the profile was changed outside the window (tray menu), read the settings again; the settings are the
  // single source of truth for the active profile. Only triggered when the name reported by the service changes.
  const profileChanged = lastStatus && d.active_profile !== lastStatus.active_profile && d.active_profile !== settings?.aktif_profil;
  lastStatus = d;
  if (profileChanged) refreshSettings();

  const dz = $("status");
  dz.classList.toggle("disconnected", !d.connected);
  $("status-text").textContent = t(d.waiting ? "status.connecting" : !d.connected ? "status.not_connected" : d.synapse === "Off" ? "status.synapse_closed" : "status.synapse_running");

  drawBanners(d.banners ?? []);

  $("r-case").textContent = temperature(d.case_c);
  bar("bar-case", d.case_c == null ? null : percent(d.case_c, 100));

  const g = d.gpu;
  const gc = g ? g.core_c ?? g.hotspot_c : null;
  $("r-gpu").textContent = temperature(gc);
  bar("bar-gpu", gc == null ? null : percent(gc, 100));
  // color + text when the GPU gets hot (meaning is not given by color alone)
  const level = gc == null ? null : gc >= 85 ? "hot" : gc >= 65 ? "warm" : null;
  $("bar-gpu").className = level ?? "";
  const tag = $("gpu-tag");
  tag.className = "tag" + (level ? (level === "hot" ? " hot" : "") : " hidden");
  tag.textContent = level ? t("reading." + level) : "";

  $("r-voltage").textContent = g?.voltage_v != null ? `${decimal(g.voltage_v, 2)} V` : "—";
  bar("bar-voltage", g?.voltage_v != null ? percent(g.voltage_v, 1.3) : null);
  $("r-power").textContent = g?.power_w != null ? `${Math.round(g.power_w)} W` : "—";
  bar("bar-power", g?.power_w != null ? percent(g.power_w, 350) : null);
  $("r-load").textContent = g?.load_percent != null ? percentText(Math.round(g.load_percent)) : "—";
  bar("bar-load", g?.load_percent != null ? percent(g.load_percent, 100) : null);
  $("r-clock").textContent = g?.clock_mhz != null ? `${Math.round(g.clock_mhz)} MHz` : "—";
  bar("bar-clock", g?.clock_mhz != null ? percent(g.clock_mhz, 3000) : null);

  const [, max] = fanLimits();
  $("fan-rpm").textContent = d.fan_rpm != null ? `${d.fan_rpm} rpm` : "—";
  bar("bar-fan", d.fan_rpm != null ? percent(d.fan_rpm, max) : null);
  const targetDiffers = d.fan_rpm != null && d.target_rpm != null && d.target_rpm !== d.fan_rpm;
  $("fan-target").classList.toggle("hidden", !targetDiffers);
  $("fan-target").textContent = targetDiffers ? t("reading.target", { rpm: d.target_rpm }) : "";
  drawRotor(d.fan_rpm);

  if (settings) {
    drawProfiles();
    drawSource();
    drawCurve();
  }
  settingsStatus();
}

function drawAll() {
  if (!settings) return;
  applyTheme(settings.gorunum);
  lightFromSettings(settings.isik);
  drawProfiles();
  drawSource();
  if (lastStatus) drawStatus(lastStatus);
  else drawCurve();
  drawSettings();
}

// ---------------------------------------------------------------- language

// Known error texts of the shell to dictionary keys; unknown ones are shown as they are.
const ERRORS = [
  [/^Profile not found: (.*)$/s, (m) => t("error.profile_missing", { name: m[1] })],
  [/^This file isn't a Core X V2 Fan profile$/, () => t("error.not_a_profile")],
  [/^This profile file's version isn't supported$/, () => t("error.profile_version")],
  [/^A profile name must be 1-32 characters$/, () => t("error.profile_name")],
  [/^'(.+)' is missing from the profile file$/, (m) => t("error.profile_field_missing", { field: m[1] })],
  [/^'(.+)' is invalid in the profile file$/, (m) => t("error.profile_field_invalid", { field: m[1] })],
  [/^A curve must have 2-10 points$/, () => t("error.curve_count")],
  [/^A curve point is outside the allowed range$/, () => t("error.curve_range")],
  [/^Two points can't have the same temperature$/, () => t("error.curve_duplicate")],
  [/^A curve point must be \[temperature, rpm\]$/, () => t("error.curve_format")],
  [/^The service isn't running$/, () => t("error.service")],
  [/^Settings could not be saved: The settings file can't be read$/, () => t("error.save_unreadable")],
  [/^Settings could not be saved: (.*)$/s, (m) => t("error.save", { error: m[1] })],
  [/^Invalid settings: (.*)$/s, (m) => t("error.invalid_settings", { error: m[1] })],
  [/^The file could not be written: (.*)$/s, (m) => t("error.file_write", { error: m[1] })],
  [/^This isn't a Core X V2 Fan theme$/, () => t("appearance.not_a_theme")],
];

/** Translates an IPC error into the user's language. */
export function translateError(e) {
  const m = String(e?.message ?? e);
  for (const [d, f] of ERRORS) {
    const r = m.match(d);
    if (r) return f(r);
  }
  return m;
}

/** Changes the UI language: loads the dictionary and rewrites static and generated texts. */
export async function loadLanguage(code) {
  try {
    await loadDictionary(code);
  } catch (e) {
    console.error("could not load the language", e);
    return;
  }
  applyTexts(document);
  bannerKey = null;
  // a local banner left in the old language is removed (the "Try again" banner of an unsaved curve stays)
  if (!unsaved) for (const y of [$("local-banner"), $("settings-banner")]) removeLocalBanner(y?.firstElementChild);
  drawLight();
  settingsLanguageChanged();
  if (settings) drawAll();
}

// ---------------------------------------------------------------- startup

setUpSettings({
  invoke, settings: () => settings, status: () => lastStatus, changeSettings, activeProfile, changeActiveProfile,
  fanLimits, showError, showInfo, translateError, loadLanguage, displayName, removeBanner: removeLocalBanner, CANCEL,
});
// Language: the choice in the settings, otherwise that of Windows. The dictionary is loaded before the first draw.
let firstError = null;
try {
  settings = await invoke("get_settings");
} catch (e) {
  firstError = e;
}
await loadLanguage(chooseLang(settings?.dil));
if (firstError !== null) showError(t("error.read", { error: translateError(firstError) }));
drawLight();
drawAll();
try {
  drawStatus(await invoke("get_status"));
} catch (e) {
  showError(t("error.status", { error: translateError(e) }));
}
await listen("status", (event) => drawStatus(event.payload));
// The tray menu (light on/off, profile) can change the settings outside the window.
window.addEventListener("focus", refreshSettings);
// First run: at every start until the wizard is finished (or skipped with Esc).
if (settings && !settings.sihirbaz_tamam) openWizard();
