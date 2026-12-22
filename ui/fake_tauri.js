// Fake data when opened outside Tauri (in a browser). app.js loads it if there is no `window.__TAURI__`.
// Command and event names are the same as in src-tauri/src/commands.rs and shell.rs.
//
// URL parameters:
//   ?banner=NoEnclosure|WaitingForCase|NoGpu|SynapseInfo|SynapseControls|EnclosureRejecting  (several with commas)
//   ?rpm=<n>        current fan speed (default 700)
//   ?waiting=1      just woke up, the enclosure is not open yet
//   ?target=<n>     target speed (same as rpm if missing; if different "target N" is shown)
//   ?theme=klasik|buz|ametist|kagit   preset theme
//   ?anim=0|1       gorunum.fan_animasyonu
//   ?percent=1      gorunum.eksen_yuzde (speed axis of the curve in %)
//   ?fan=stok|ozel-<min>-<max>   fan type (limits; the presets stay those of the Noctua)
//   ?source=gpu|kasa|yuksek_olan source of the presets (default yuksek_olan)
//   ?lang=tr|en     settings.dil (the browser's language if missing)
//   ?wizard=1       first-run wizard (sihirbaz_tamam = false; no start-with-Windows entry)
//   ?migrated=1     with the wizard: settings were migrated from 1.1
//   ?autostart=1    with the wizard: a start-with-Windows entry was left by 1.1
//   ?gpu=nvidia     a card without hot spot (like NVIDIA consumer cards)
// Export writes to the console instead of a save dialog and returns true.
// From the console: window.__TAURI__.fakeSaveError = true  -> save_settings fails
//                   window.__TAURI__.fakeAutostartError = true  -> saves, but the autostart entry can't be written (returns a warning)

const p = new URLSearchParams(location.search);
const BANNERS = ["SynapseInfo", "SynapseControls", "WaitingForCase", "NoGpu", "NoEnclosure", "EnclosureRejecting"];
const banners = (p.get("banner") ?? "").split(",").filter((b) => BANNERS.includes(b));
const rpm = Number(p.get("rpm") ?? 700);
const target = Number(p.get("target")) || rpm;

const curve = (v) => v.map(([c, r]) => [c, r]);
const profile = (name, caseCurve, gpu) => ({
  ad: name, kaynak: ["gpu", "kasa"].includes(p.get("source")) ? p.get("source") : "yuksek_olan", gpu_sensor: "hotspot",
  kasa_egrisi: curve(caseCurve), gpu_egrisi: curve(gpu), bellek_egrisi: [[70, 400], [90, 1800]], hazir: true,
});

let settings = {
  surum: 2,
  fan_tipi: { tip: "noctua" },
  yedek_rpm: 1000,
  gpu_adi: null,
  aktif_profil: "Dengeli",
  profiller: [
    profile("Sessiz", [[42, 500], [45, 700], [48, 1000], [51, 1400], [53, 1800]], [[60, 450], [70, 650], [78, 1000], [85, 1400], [92, 1800]]),
    profile("Dengeli", [[40, 600], [43, 800], [46, 1100], [49, 1450], [52, 1800]], [[55, 550], [65, 750], [72, 1100], [80, 1500], [88, 1800]]),
    profile("Performans", [[38, 800], [41, 1000], [44, 1300], [47, 1600], [50, 1800]], [[50, 700], [60, 1000], [68, 1300], [75, 1600], [82, 1800]]),
  ],
  isik: { acik: true, parlaklik: 60, efekt: "Sabit", ekran_kapaninca_sondur: true },
  cikis: { tur: "kutuya_birak" },
  windows_ile_baslat: p.get("wizard") !== "1" || p.get("autostart") === "1",
  tepside_baslat: true,
  bildirimler: { kasa_esik: 50, gpu_esik: 95, fan_durdu: true, baglanti: true, synapse: true },
  dil: ["tr", "en"].includes(p.get("lang")) ? p.get("lang") : null,
  birim_f: false,
  gorunum: {},
  sihirbaz_tamam: p.get("wizard") !== "1",
  tasindi: p.get("migrated") === "1",
};
if (p.get("theme")) settings.gorunum.hazir = p.get("theme");
if (p.get("anim") !== null) settings.gorunum.fan_animasyonu = p.get("anim") === "1";
if (p.get("percent") === "1") settings.gorunum.eksen_yuzde = true;
{
  const f = (p.get("fan") ?? "").match(/^(stok)$|^ozel-(\d+)-(\d+)$/);
  if (f?.[1]) settings.fan_tipi = { tip: "stok" };
  else if (f) settings.fan_tipi = { tip: "ozel", min: Number(f[2]), max: Number(f[3]) };
}

const copy = (x) => JSON.parse(JSON.stringify(x));
const PRESETS = copy(settings.profiller);
let step = 0;

const nvidia = p.get("gpu") === "nvidia";
const GPU_NAME = nvidia ? "NVIDIA GeForce RTX 4070" : "AMD Radeon RX 9070 XT";

// same validation and error texts as core/src/curve.rs + profile.rs
function readCurve(o, key) {
  const v = o[key];
  if (v === undefined) throw `'${key}' is missing from the profile file`;
  if (!Array.isArray(v) || v.length < 2 || v.length > 10) throw "A curve must have 2-10 points";
  const n = v.map((x) => {
    if (!Array.isArray(x) || x.length !== 2 || typeof x[0] !== "number" || typeof x[1] !== "number") throw "A curve point must be [temperature, rpm]";
    if (x[0] < 0 || x[0] > 110 || x[1] < 0 || x[1] > 3000) throw "A curve point is outside the allowed range";
    return [Math.round(x[0] * 10) / 10, Math.round(x[1])];
  }).sort((a, b) => a[0] - b[0]);
  if (n.some((x, i) => i > 0 && x[0] === n[i - 1][0])) throw "Two points can't have the same temperature";
  return n;
}
function validateName(name) {
  const a = String(name ?? "").trim();
  if ([...a].length < 1 || [...a].length > 32 || /\p{Cc}/u.test(a)) throw "A profile name must be 1-32 characters";
  return a;
}
function parseProfile(json) {
  const notProfile = "This file isn't a Core X V2 Fan profile";
  let o;
  try { o = JSON.parse(json); } catch { throw notProfile; }
  if (!o || typeof o !== "object" || Array.isArray(o) || o.tip !== "CoreXV2Fan-profil") throw notProfile;
  if (o.surum !== 1 && o.surum !== 2) throw "This profile file's version isn't supported";
  const name = validateName(o.ad);
  const caseCurve = readCurve(o, "kasa_egrisi");
  const gpu = readCurve(o, "gpu_egrisi");
  if (o.surum === 1) return { ad: name, kaynak: "yuksek_olan", gpu_sensor: "hotspot", kasa_egrisi: caseCurve, gpu_egrisi: gpu, bellek_egrisi: [[70, 400], [90, 1800]], hazir: false };
  if (!["gpu", "kasa", "yuksek_olan"].includes(o.kaynak)) throw "'kaynak' is invalid in the profile file";
  if (!["cekirdek", "hotspot", "bellek"].includes(o.gpu_sensor)) throw "'gpu_sensor' is invalid in the profile file";
  return { ad: name, kaynak: o.kaynak, gpu_sensor: o.gpu_sensor, kasa_egrisi: caseCurve, gpu_egrisi: gpu, bellek_egrisi: readCurve(o, "bellek_egrisi"), hazir: false };
}

function status() {
  step++;
  const waiting = p.get("waiting") === "1";
  const connected = !waiting && !banners.includes("NoEnclosure");
  const wiggle = (x, d) => x + Math.round(Math.sin(step / 3) * d * 10) / 10;
  return {
    connected,
    waiting,
    synapse: banners.includes("SynapseControls") ? "Controlling" : banners.includes("SynapseInfo") ? "RunningIdle" : "Off",
    case_c: connected && !banners.includes("WaitingForCase") ? 40 : null,
    gpu: banners.includes("NoGpu") ? null : {
      name: GPU_NAME,
      core_c: wiggle(51, 0.6), hotspot_c: nvidia ? null : wiggle(64, 0.8), memory_c: nvidia ? null : 58,
      power_w: wiggle(41, 3), voltage_v: 0.82, clock_mhz: 540, load_percent: 6,
    },
    gpu_names: [GPU_NAME, "AMD Radeon(TM) 880M Graphics"],
    fan_rpm: connected ? rpm : null,
    target_rpm: connected && !banners.includes("EnclosureRejecting") ? target : null,
    active_profile: settings.aktif_profil,
    banners: [...banners],
  };
}

const listeners = new Map();
// like shell::change: Ok(None), or Ok(Some(reason)) if the autostart entry can't be written
const autostartResult = () => (window.__TAURI__.fakeAutostartError ? "Access is denied. (os error 5)" : null);

const commands = {
  get_status: () => status(),
  get_settings: () => copy(settings),
  // Normalizes like the shell: the presets' curves are rebuilt, source and sensor stay.
  save_settings: ({ settings: fresh }) => {
    if (window.__TAURI__.fakeSaveError) throw "Settings could not be saved: Fake save error (disk full)";
    for (const x of fresh.profiller) if (!x.hazir) validateName(x.ad);
    if (fresh.fan_tipi?.tip === "ozel" && !(fresh.fan_tipi.min < fresh.fan_tipi.max)) throw "Invalid settings: custom fan min >= max";
    settings = copy(fresh);
    settings.profiller = settings.profiller.map((x) =>
      (x.hazir ? { ...copy(PRESETS.find((h) => h.ad === x.ad) ?? x), kaynak: x.kaynak, gpu_sensor: x.gpu_sensor } : x));
    return autostartResult();
  },
  select_profile: ({ name }) => {
    if (!settings.profiller.some((x) => x.ad === name)) throw `Profile not found: ${name}`;
    settings.aktif_profil = name;
    return autostartResult();
  },
  export_profile: ({ name }) => {
    const x = settings.profiller.find((q) => q.ad === name);
    if (!x) throw `Profile not found: ${name}`;
    return JSON.stringify({ tip: "CoreXV2Fan-profil", surum: 2, ad: x.ad, kaynak: x.kaynak, gpu_sensor: x.gpu_sensor,
      kasa_egrisi: x.kasa_egrisi, gpu_egrisi: x.gpu_egrisi, bellek_egrisi: x.bellek_egrisi }, null, 2);
  },
  export_profile_to_file: ({ name }) => {
    console.info("[fake] export_profile_to_file", `${name}.corexv2fan.json`, commands.export_profile({ name }));
    return true;
  },
  export_theme_to_file: ({ json }) => {
    if (JSON.parse(json)?.tip !== "CoreXV2Fan-tema") throw "This isn't a Core X V2 Fan theme";
    console.info("[fake] export_theme_to_file", json.length, "bytes");
    window.__TAURI__.lastTheme = json;
    return true;
  },
  import_profile: ({ json }) => {
    const x = parseProfile(json);
    const exists = (a) => settings.profiller.some((q) => q.ad === a);
    if (exists(x.ad)) {
      for (let i = 2; ; i++) {
        const suffix = ` (${i})`;
        const candidate = [...x.ad].slice(0, 32 - suffix.length).join("") + suffix;
        if (!exists(candidate)) { x.ad = candidate; break; }
      }
    }
    settings.profiller.push(x);
    return x.ad;
  },
  preview_light: ({ light }) => { console.debug("[fake] preview_light", light); },
  try_again: () => { console.debug("[fake] try_again"); },
  quit_app: () => { console.debug("[fake] quit_app"); },
};

window.__TAURI__ = {
  core: {
    async invoke(name, arg = {}) {
      const k = commands[name];
      if (!k) throw `Unknown command: ${name}`;
      return k(arg);
    },
  },
  event: {
    async listen(name, f) {
      if (!listeners.has(name)) listeners.set(name, new Set());
      listeners.get(name).add(f);
      return () => listeners.get(name).delete(f);
    },
  },
  fake: true,
};

setInterval(() => {
  for (const f of listeners.get("status") ?? []) f({ event: "status", payload: status() });
}, 1000);
