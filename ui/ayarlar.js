// Ayarlar diyalogu (7 bolum), ilk acilis sihirbazi (3 adim), Gorunum (hazir/ozel tema,
// desen, kendi resmi, tema ice/disa aktarma). Onayli prototipten (tasarim/tema_onizleme.html).
//
// uygulama.js'e bagimli degildir (dongusel ice aktarma yok): gereken islevler
// `ayarlarKur(baglam)` ile verilir.

import { t, dilKodu, ondalik, yuzdeYazi } from "./dil.js";
import { HAZIR_TEMALAR, DESENLER, temaCoz, temaUygula, desenUrl, cssUrl } from "./temalar.js";

const $ = (id) => document.getElementById(id);

/** @type {{invoke: Function, ayarlar: () => any, durum: () => any, ayarDegistir: Function,
 *   aktifProfil: Function, aktifProfilDegistir: Function, fanSinirlari: Function,
 *   hataGoster: Function, bilgiGoster: Function, bantKaldir: Function, hataCevir: Function,
 *   dilYukle: Function, gorunenAd: Function}} */
let u = null;

export const RESIM_SINIRI = 2 * 1024 * 1024; // kendi desen resmi
export const TEMA_SINIRI = 3 * 1024 * 1024; // tema dosyasi (gomulu resimle)
const TEMA_TIPI = "CoreXV2Fan-tema";
const TEMA_ALANLARI = ["hazir", "renkler", "desen", "desen_resmi", "desen_renk", "opak", "olcek", "aci"];
const RENK = /^#[0-9a-f]{6}$/i;
const RENK_ADLARI = ["zemin", "yuzey", "yazi", "soluk", "vurgu"];

const sinirla = (x, a, b) => Math.min(b, Math.max(a, x));
const nesne = (x) => (x && typeof x === "object" && !Array.isArray(x) ? x : {});

// ---------------------------------------------------------------- diyaloglar
// Odak icerde kalir (Tab dongusu), Esc kapatir, kapaninca odak acan dugmeye doner.

let acan = null;

function odaklanabilir(k) {
  const o = [...k.querySelectorAll("button, input, select, textarea, [tabindex]")]
    .filter((x) => !x.disabled && x.tabIndex >= 0 && x.offsetParent !== null && !x.closest("[inert]")
      && getComputedStyle(x).visibility !== "hidden");
  // Tab, secili dugmesi olan bir radyo grubunda sadece ona ugrar
  const secili = new Set(o.filter((x) => x.type === "radio" && x.checked).map((x) => x.name));
  return o.filter((x) => x.type !== "radio" || x.checked || !secili.has(x.name));
}

function arkaPlan(kapali) {
  for (const c of $("pencere").children) if (!c.classList.contains("katman")) c.inert = kapali;
}

function diyalogAc(k, ilk = null) {
  if (k.classList.contains("gizli")) acan = document.activeElement;
  k.classList.remove("gizli");
  arkaPlan(true);
  (ilk ?? odaklanabilir(k)[0])?.focus();
}

function diyalogKapat(k) {
  k.classList.add("gizli");
  if (taslak) {
    // kaydedilmeden birakilan onizleme (renk secici vazgecildi)
    taslak = null;
    temaUygula(gorunum());
  }
  if (document.querySelector(".katman:not(.gizli)")) return;
  arkaPlan(false);
  // diyalog icindeki bant (hata/bilgi) ana penceredeki yuvaya tasinir
  const ic = $("ayar-bant");
  if (ic?.childElementCount) {
    $("yerelbant").replaceChildren(...ic.children);
    $("yerelbant").classList.remove("gizli");
  }
  if (acan?.isConnected) acan.focus();
  acan = null;
}

function tuzak(k, esc) {
  k.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      e.preventDefault();
      esc();
      return;
    }
    if (e.key !== "Tab") return;
    const o = odaklanabilir(k);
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

/** Ayarlar diyalogu acik mi (bant nereye yazilir). */
export const ayarlarAcik = () => !$("k-ayar").classList.contains("gizli");
/** Ilk acilis sihirbazi acik mi (o sirada birakilan dosyalar alinmaz). */
export const sihirbazAcik = () => !$("k-sihir").classList.contains("gizli");

// ---------------------------------------------------------------- ayarlar diyalogu

let bolum = "fan";

function bolumSec(b) {
  bolum = b;
  for (const s of $("ayaric").querySelectorAll("section")) s.classList.toggle("gizli", s.dataset.b !== b);
  for (const n of $("ayarnav").querySelectorAll("button")) {
    if (n.dataset.b === b) n.setAttribute("aria-current", "true");
    else n.removeAttribute("aria-current");
  }
  $("ayaric").scrollTop = 0;
  ayarlarCiz();
}

/** Ayarlari `b` bolumunde acar ("gorunum", "fan", "sensorler", ...). */
export function ayarlarAc(b = "fan") {
  const gecerli = [...$("ayarnav").querySelectorAll("button")].find((n) => n.dataset.b === b);
  diyalogAc($("k-ayar"));
  bolumSec(gecerli ? b : "fan");
  $("ayarnav").querySelector(`button[data-b="${bolum}"]`).focus();
}

const yazilmiyor = (el) => document.activeElement !== el; // kullanici bu alana yaziyorsa dokunma

function deger(el, v) {
  if (yazilmiyor(el)) el.value = v;
}

/** Acik diyalogu guncel ayarlarla cizer (her kayittan ve dil degisiminden sonra). */
export function ayarlarCiz() {
  const a = u?.ayarlar();
  if (!a) return;
  if (sihirbazAcik()) sihirCiz();
  if (!ayarlarAcik()) return;
  ({ gorunum: gorunumCiz, fan: fanCiz, sensorler: sensorCiz, baslangic: baslangicCiz,
    bildirimler: bildirimCiz, dil: dilCiz }[bolum])?.(a);
}

// ---------------------------------------------------------------- gorunum

const gorunum = () => nesne(u.ayarlar()?.gorunum);
let taslak = null; // onizlenen (henuz kaydedilmemis) gorunum

function onizle(degisiklik) {
  taslak = { ...(taslak ?? gorunum()), ...degisiklik };
  temaUygula(taslak);
  karsitlikCiz(temaCoz(taslak));
}

/** Gorunumun sadece verilen alanlarini kaydeder (undefined alan silinir). Kaydedilirse true.
 *  Kayitli degere bagli degisiklik icin islev verilir: kuyruk sirasi gelince guncel gorunumle
 *  cagrilir (art arda gelen kayitlar birbirini ezmesin). */
async function gorunumKaydet(degisiklik) {
  taslak = null;
  const tamam = await u.ayarDegistir((a) => {
    const g = nesne(a.gorunum);
    a.gorunum = { ...g, ...(typeof degisiklik === "function" ? degisiklik(g) : degisiklik) };
    return true;
  });
  return tamam === true;
}

/** Hazir tema secilince ozel alanlar temizlenir: "Ozel"e gecince o temadan devam edilir.
 *  Yuklenen resim saklanir (desen listesinde secilebilir kalir). */
function hazirSec(id) {
  const temiz = Object.fromEntries(TEMA_ALANLARI.filter((k) => k !== "desen_resmi").map((k) => [k, undefined]));
  gorunumKaydet({ ...temiz, mod: "hazir", hazir: id });
}

function hazirlarCiz(g) {
  const k = $("hazirlar");
  const secili = HAZIR_TEMALAR.some((h) => h.id === g.hazir) ? g.hazir : "klasik";
  if (k.childElementCount !== HAZIR_TEMALAR.length || k.dataset.dil !== dilKodu()) {
    k.dataset.dil = dilKodu();
    k.replaceChildren(...HAZIR_TEMALAR.map((h) => {
      const b = document.createElement("button");
      b.className = "hazir";
      b.setAttribute("role", "radio");
      b.dataset.id = h.id;
      const on = document.createElement("div");
      on.className = "on";
      on.style.backgroundColor = h.r.zemin;
      on.style.backgroundImage = desenUrl(h.desen, h.desenRenk, Math.max(h.opak * 3, 22), h.olcek, h.aci);
      const kart = document.createElement("span");
      Object.assign(kart.style, { top: "8px", width: "60px", height: "22px", borderRadius: "5px", background: h.r.yuzey, border: `1px solid ${h.r.cizgi}` });
      const vurgu = document.createElement("span");
      Object.assign(vurgu.style, { bottom: "8px", width: "34px", height: "8px", borderRadius: "4px", background: h.r.vurgu });
      on.append(kart, vurgu);
      const ad = document.createElement("div");
      ad.className = "ad";
      const tr = dilKodu() === "tr";
      const birinci = tr ? h.ad : h.en;
      const kucuk = document.createElement("small");
      kucuk.textContent = tr ? h.en : ""; // Ingilizcede Turkce ikinci ad gosterilmez
      ad.append(birinci, kucuk);
      b.append(on, ad);
      b.setAttribute("aria-label", birinci);
      b.addEventListener("click", () => hazirSec(h.id));
      return b;
    }));
  }
  for (const b of k.children) {
    const s = b.dataset.id === secili;
    b.classList.toggle("secili", s);
    b.setAttribute("aria-checked", String(s));
  }
}

/** WCAG goreli parlaklik ve karsitlik orani. */
function parlaklik(h) {
  const n = parseInt(h.slice(1), 16);
  const k = [n >> 16, (n >> 8) & 255, n & 255].map((c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * k[0] + 0.7152 * k[1] + 0.0722 * k[2];
}
export function karsitlik(a, b) {
  const [x, y] = [parlaklik(a), parlaklik(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

/** 4,5:1'in altina dusen yazi/zemin ciftleri. */
function karsitlikCiz(tema) {
  const r = tema.r;
  const ciftler = [["yazi", "zemin"], ["yazi", "yuzey"], ["soluk", "zemin"], ["soluk", "yuzey"], ["vurgu", "yuzey"], ["vurguyazi", "vurgu"]];
  const dusuk = ciftler
    .map(([on, arka]) => [on, arka, karsitlik(r[on], r[arka])])
    .filter(([, , k]) => k < 4.5)
    .map(([on, arka, k]) => `${t("renk." + on)} / ${t("renk." + arka)} ${ondalik(k, 1)}:1`);
  const kutu = $("karsitlik");
  const goster = tema.id === "ozel" && dusuk.length > 0;
  kutu.classList.toggle("gizli", !goster);
  kutu.textContent = goster ? t("gorunum.karsitlik", { liste: dusuk.join(", ") }) : "";
}

let desenAnahtari = null;

/** Yuklenen resmi ayarlardan siler; arka planda o varsa desen "Yok" olur. */
async function resmiKaldir() {
  await gorunumKaydet((g) => ({ desen_resmi: undefined, ...(g.desen === "resim" ? { desen: null } : {}) }));
  if ($("desen-kaldir").classList.contains("gizli")) $("desen-yukle").focus();
}

function desenlerCiz(g, tema) {
  const k = $("desenler");
  const resim = typeof g.desen_resmi === "string" && g.desen_resmi.startsWith("data:image/") ? g.desen_resmi : null;
  $("desen-kaldir").classList.toggle("gizli", !resim);
  const anahtar = `${dilKodu()}|${DESENLER.length}|${resim ? resim.length + resim.slice(-32) : ""}`;
  if (anahtar !== desenAnahtari) {
    desenAnahtari = anahtar;
    const tus = (deger, sinif, etiket) => {
      const b = document.createElement("button");
      b.className = "dk " + sinif;
      b.dataset.desen = deger;
      b.setAttribute("aria-label", etiket);
      b.title = etiket;
      b.addEventListener("click", () => gorunumKaydet({ mod: "ozel", desen: deger === "" ? null : deger }));
      return b;
    };
    const yok = tus("", "yok", t("gorunum.desen_yok"));
    yok.textContent = t("gorunum.desen_yok");
    const ogeler = [yok, ...DESENLER.map((d) => {
      const b = tus(d.slug, "", t("gorunum.desen_ad", { ad: d.title }));
      b.style.backgroundImage = desenUrl(d.slug, "#cfcfcf", 45, 0.8, 0);
      return b;
    })];
    if (resim) {
      const b = tus("resim", "resim", t("gorunum.desen_resim"));
      b.style.backgroundImage = cssUrl(resim);
      ogeler.push(b);
    }
    k.replaceChildren(...ogeler);
  }
  const secili = tema.resim ? "resim" : tema.desen ?? "";
  for (const b of k.children) {
    const s = b.dataset.desen === secili;
    b.classList.toggle("secili", s);
    b.setAttribute("aria-pressed", String(s));
  }
}

function sayiYazi(v) {
  const s = String(Math.round(v * 100) / 100);
  return dilKodu() === "tr" ? s.replace(".", ",") : s;
}

const DESEN_AYAR = [
  ["d-opak", "opak", (v) => yuzdeYazi(v)],
  ["d-olcek", "olcek", (v) => `${sayiYazi(v)}x`],
  ["d-aci", "aci", (v) => `${v}°`],
];

function gorunumCiz() {
  const g = taslak ?? gorunum();
  const ozel = g.mod === "ozel";
  for (const [id, s] of [["m-hazir", !ozel], ["m-ozel", ozel]]) {
    $(id).classList.toggle("secili", s);
    $(id).setAttribute("aria-checked", String(s));
  }
  $("b-hazir").classList.toggle("gizli", ozel);
  $("b-ozel").classList.toggle("gizli", !ozel);
  hazirlarCiz(g);
  const tema = temaCoz({ ...g, mod: "ozel" });
  // renkler
  const rk = $("renkler");
  if (rk.childElementCount !== RENK_ADLARI.length || rk.dataset.dil !== dilKodu()) {
    rk.dataset.dil = dilKodu();
    rk.replaceChildren(...RENK_ADLARI.map((k) => {
      const l = document.createElement("label");
      const i = document.createElement("input");
      i.type = "color";
      i.dataset.renk = k;
      i.addEventListener("input", () => onizle({ renkler: { ...nesne((taslak ?? gorunum()).renkler), [k]: i.value } }));
      i.addEventListener("change", () => {
        const renk = i.value;
        gorunumKaydet((g) => ({ mod: "ozel", renkler: { ...nesne(g.renkler), [k]: renk } }));
      });
      l.append(i, t("renk." + k));
      return l;
    }));
  }
  for (const i of rk.querySelectorAll("input")) deger(i, tema.r[i.dataset.renk]);
  karsitlikCiz(ozel ? tema : temaCoz(g));
  desenlerCiz(g, tema);
  deger($("d-renk"), tema.desenRenk);
  for (const [id, alan, bicim] of DESEN_AYAR) {
    deger($(id), tema[alan]);
    $(id + "-d").textContent = bicim(Number($(id).value));
  }
  // desen yokken ayarlar, resimde renk ve aci gecersiz
  const desenYok = !tema.resim && !tema.desen;
  for (const id of ["d-renk", "d-aci"]) $(id).disabled = desenYok || !!tema.resim;
  for (const id of ["d-opak", "d-olcek"]) $(id).disabled = desenYok;
  // hareket ve eksen
  $("anim").checked = typeof g.fan_animasyonu === "boolean" ? g.fan_animasyonu : !matchMedia("(prefers-reduced-motion: reduce)").matches;
  for (const b of $("eksen").querySelectorAll("button")) {
    const s = (b.dataset.y === "1") === (g.eksen_yuzde === true);
    b.classList.toggle("secili", s);
    b.setAttribute("aria-checked", String(s));
  }
}

// ---------------------------------------------------------------- kendi resmi ve tema dosyasi

function base64(bayt) {
  let s = "";
  for (let i = 0; i < bayt.length; i += 0x8000) s += String.fromCharCode(...bayt.subarray(i, i + 0x8000));
  return btoa(s);
}

/** SVG metni sadece arka plan olarak cizilir; yine de betik ve olay oznitelikleri reddedilir. */
function svgGuvenli(metin) {
  return !/<script/i.test(metin) && !/[\s"'/]on[a-z]+\s*=/i.test(metin) && !/javascript:/i.test(metin);
}

function imzaUyar(bayt, tur) {
  if (tur === "svg") return /<svg[\s>]/i.test(new TextDecoder().decode(bayt));
  if (tur === "png") return [0x89, 0x50, 0x4e, 0x47].every((b, i) => bayt[i] === b);
  if (tur === "jpeg") return bayt[0] === 0xff && bayt[1] === 0xd8 && bayt[2] === 0xff;
  return true;
}

/** Secilen resim dosyasini dogrular ve veri URL'si olarak doner (hata: Error, metni sozlukten). */
export async function resimOku(dosya) {
  if (dosya.size > RESIM_SINIRI) throw new Error(t("gorunum.resim_buyuk"));
  const ad = dosya.name.toLowerCase();
  const tur = /\.svg$/.test(ad) ? "svg" : /\.png$/.test(ad) ? "png" : /\.jpe?g$/.test(ad) ? "jpeg" : null;
  if (!tur) throw new Error(t("gorunum.resim_tur"));
  const bayt = new Uint8Array(await dosya.arrayBuffer().catch((e) => {
    console.error("dosya okunamadi", e);
    throw new Error(t("hata.dosya_okunamadi"));
  }));
  if (!imzaUyar(bayt, tur)) throw new Error(t("gorunum.resim_tur"));
  if (tur === "svg" && !svgGuvenli(new TextDecoder().decode(bayt))) throw new Error(t("gorunum.svg_guvensiz"));
  return `data:image/${tur === "svg" ? "svg+xml" : tur};base64,${base64(bayt)}`;
}

/** Tema dosyasindaki veri URL'si: tur, boyut ve (SVG ise) icerik denetimi. */
function resimDogrula(v) {
  const m = typeof v === "string" && v.match(/^data:image\/(png|jpeg|svg\+xml);base64,([A-Za-z0-9+/=]+)$/);
  if (!m || m[2].length > Math.ceil(RESIM_SINIRI / 3) * 4) return null;
  let bayt;
  try {
    bayt = Uint8Array.from(atob(m[2]), (c) => c.charCodeAt(0));
  } catch {
    return null;
  }
  const svg = m[1] === "svg+xml";
  if (!imzaUyar(bayt, svg ? "svg" : m[1])) return null;
  return svg && !svgGuvenli(new TextDecoder().decode(bayt)) ? null : v;
}

/** Tema dosyasi metnini dogrular; gecerli gorunum alanlarini doner, degilse Error firlatir. */
export function temaDosyasiCoz(metin) {
  let v;
  try {
    v = JSON.parse(metin);
  } catch {
    throw new Error(t("gorunum.tema_degil"));
  }
  if (nesne(v).tip !== TEMA_TIPI || typeof v.gorunum !== "object") throw new Error(t("gorunum.tema_degil"));
  const g = nesne(v.gorunum);
  const sonuc = Object.fromEntries(TEMA_ALANLARI.map((k) => [k, undefined]));
  sonuc.mod = "ozel";
  sonuc.hazir = HAZIR_TEMALAR.some((h) => h.id === g.hazir) ? g.hazir : "klasik";
  const renkler = {};
  for (const k of [...RENK_ADLARI, "cizgi"]) if (RENK.test(nesne(g.renkler)[k] ?? "")) renkler[k] = g.renkler[k];
  if (Object.keys(renkler).length) sonuc.renkler = renkler;
  if (g.desen === null || DESENLER.some((d) => d.slug === g.desen)) sonuc.desen = g.desen;
  if (g.desen === "resim") {
    const r = resimDogrula(g.desen_resmi);
    if (!r) throw new Error(t("gorunum.tema_resim"));
    sonuc.desen = "resim";
    sonuc.desen_resmi = r;
  }
  if (RENK.test(g.desen_renk ?? "")) sonuc.desen_renk = g.desen_renk;
  for (const [k, a, b] of [["opak", 0, 40], ["olcek", 0.5, 4], ["aci", 0, 180]]) {
    if (Number.isFinite(g[k])) sonuc[k] = sinirla(g[k], a, b);
  }
  return sonuc;
}

/** Tema dosyasi metnini ice aktarir (dugme ya da surukle-birak). */
export async function temaIceAktar(metin) {
  let g;
  try {
    if (metin.length > TEMA_SINIRI) throw new Error(t("gorunum.tema_buyuk"));
    g = temaDosyasiCoz(metin);
  } catch (e) {
    u.hataGoster(e.message);
    return;
  }
  if (await gorunumKaydet(g)) u.bilgiGoster(t("gorunum.tema_alindi"));
}

function temaJson() {
  const g = gorunum();
  const tema = {};
  for (const k of TEMA_ALANLARI) if (g[k] !== undefined) tema[k] = g[k];
  if (tema.desen !== "resim") delete tema.desen_resmi;
  tema.hazir ??= "klasik";
  return JSON.stringify({ tip: TEMA_TIPI, surum: 1, gorunum: tema }, null, 2);
}

async function temaDisaAktar() {
  try {
    if (await u.invoke("tema_disa_kaydet", { json: temaJson() })) u.bilgiGoster(t("gorunum.tema_kaydedildi"));
  } catch (e) {
    u.hataGoster(u.hataCevir(e));
  }
}

/** Dosyanin metni; okunamazsa (tasinmis, silinmis, kilitli) hata bandi gosterir ve null doner. */
export async function dosyaMetni(dosya) {
  try {
    return await dosya.text();
  } catch (e) {
    console.error("dosya okunamadi", e);
    u.hataGoster(t("hata.dosya_okunamadi"));
    return null;
  }
}

/** Dosya secici: secilen dosyayi `f`e verir, sonra secimi sifirlar (ayni dosya yeniden secilebilsin). */
export function dosyaSecici(girdi, f) {
  girdi.addEventListener("change", async () => {
    const d = girdi.files?.[0];
    girdi.value = "";
    if (d) await f(d);
  });
}

// ---------------------------------------------------------------- fan

const tamSayi = (el) => {
  const n = Number(el.value);
  return el.value.trim() !== "" && Number.isFinite(n) ? Math.round(n) : null;
};

function fanCiz(a) {
  const tip = a.fan_tipi?.tip ?? "noctua";
  for (const r of document.querySelectorAll('input[name="fantip"]')) r.checked = r.value === tip;
  const [min, max] = u.fanSinirlari(a.fan_tipi);
  deger($("f-min"), min);
  deger($("f-max"), max);
  // alanlar kayitli (gecerli) degerlere donduyse eski hata kalmasin
  if (sinirOku()) $("f-hata").textContent = "";
  $("f-min").disabled = $("f-max").disabled = tip !== "ozel";
  for (const id of ["f-yedek", "f-cikis"]) {
    $(id).min = min;
    $(id).max = max;
  }
  deger($("f-yedek"), a.yedek_rpm);
  const tur = a.cikis?.tur ?? "kutuya_birak";
  for (const r of document.querySelectorAll('input[name="cikis"]')) r.checked = r.value === tur;
  deger($("f-cikis"), sinirla(a.cikis?.rpm ?? 1000, min, max));
}

/** Alanlardaki sinirlar: gecerliyse [min, max], degilse null. */
function sinirOku() {
  const min = tamSayi($("f-min"));
  const max = tamSayi($("f-max"));
  return min !== null && max !== null && min >= 300 && max <= 2800 && min < max ? [min, max] : null;
}

function sinirKaydet() {
  const s = sinirOku();
  $("f-hata").textContent = s ? "" : t("fan.sinir_hata");
  if (s) u.ayarDegistir((a) => { a.fan_tipi = { tip: "ozel", min: s[0], max: s[1] }; });
}

function cikisKaydet(tur) {
  const [min, max] = u.fanSinirlari();
  const rpm = sinirla(tamSayi($("f-cikis")) ?? 1000, min, max);
  $("f-cikis").value = rpm;
  u.ayarDegistir((a) => { a.cikis = tur === "sabit" ? { tur, rpm } : { tur }; });
}

// ---------------------------------------------------------------- sensorler

const SENSORLER = [["cekirdek", "cekirdek_c"], ["hotspot", "hotspot_c"], ["bellek", "bellek_c"]];

function sicaklik(c, a) {
  if (c == null) return "—";
  return a?.birim_f ? `${Math.round(c * 9 / 5 + 32)} °F` : `${Math.round(c)} °C`;
}

let gpuAnahtari = null;

function sensorCiz(a) {
  const d = u.durum();
  // ekran karti secimi: Otomatik + servisin bildirdigi adlar (+ kayitli ama su an olmayan ad)
  const adlar = [...(d?.gpu_adlari ?? [])];
  if (a.gpu_adi && !adlar.includes(a.gpu_adi)) adlar.push(a.gpu_adi);
  const sec = $("gpusec");
  const anahtar = JSON.stringify([dilKodu(), adlar, d?.gpu_adlari ?? []]);
  if (anahtar !== gpuAnahtari) {
    gpuAnahtari = anahtar;
    const oto = new Option(t("sensor.otomatik"), "");
    sec.replaceChildren(oto, ...adlar.map((ad) => new Option(
      (d?.gpu_adlari ?? []).includes(ad) ? ad : t("sensor.yok_kart", { ad }), ad)));
  }
  if (yazilmiyor(sec)) sec.value = a.gpu_adi ?? "";
  // canli degerler
  const g = d?.gpu ?? null;
  $("s-kasa").textContent = sicaklik(d?.kasa_c, a);
  for (const [s, alan] of SENSORLER) {
    const td = $("s-" + s);
    const vermiyor = g !== null && g[alan] == null;
    td.classList.toggle("yok", vermiyor);
    td.textContent = vermiyor ? t("sensor.vermiyor") : sicaklik(g?.[alan], a);
  }
  // etkin profilin GPU sensoru
  const p = u.aktifProfil(a);
  $("s-profil-baslik").textContent = t("sensor.profil", { ad: u.gorunenAd(p) });
  for (const r of document.querySelectorAll('input[name="psensor"]')) {
    const alan = SENSORLER.find(([s]) => s === r.value)[1];
    const vermiyor = g !== null && g[alan] == null;
    r.checked = p?.gpu_sensor === r.value;
    r.disabled = vermiyor && !r.checked;
    r.closest("label").querySelector(".vermiyor").classList.toggle("gizli", !vermiyor);
  }
}

// ---------------------------------------------------------------- baslangic, bildirimler, dil

function baslangicCiz(a) {
  $("b-windows").checked = !!a.windows_ile_baslat;
  $("b-tepsi").checked = !!a.tepside_baslat;
}

const ESIKLER = [["kasa", "kasa_esik", 30, 80, 50], ["gpu", "gpu_esik", 50, 110, 95]];

function bildirimCiz(a) {
  const b = nesne(a.bildirimler);
  for (const [k, alan, , , vars] of ESIKLER) {
    const acik = b[alan] != null;
    $("n-" + k).checked = acik;
    $(`n-${k}-c`).disabled = !acik;
    deger($(`n-${k}-c`), b[alan] ?? vars);
  }
  $("n-fan").checked = b.fan_durdu !== false;
  $("n-baglanti").checked = b.baglanti !== false;
  $("n-synapse").checked = b.synapse !== false;
}

function esikKaydet(k) {
  const [, alan, alt, ust, vars] = ESIKLER.find((e) => e[0] === k);
  const acik = $("n-" + k).checked;
  const v = sinirla(tamSayi($(`n-${k}-c`)) ?? vars, alt, ust);
  $(`n-${k}-c`).value = v;
  u.ayarDegistir((a) => {
    a.bildirimler = { ...nesne(a.bildirimler), [alan]: acik ? v : null };
  });
}

function dilCiz() {
  for (const r of document.querySelectorAll('input[name="dil"]')) r.checked = r.value === dilKodu();
}

// ---------------------------------------------------------------- sihirbaz

let adim = 1;

function sihirCiz() {
  const k = $("k-sihir");
  for (const d of k.querySelectorAll("[data-adim]")) d.classList.toggle("gizli", Number(d.dataset.adim) !== adim);
  k.querySelectorAll(".adimlar i").forEach((x, i) => x.classList.toggle("tamam", i < adim));
  $("sih-geri").style.visibility = adim === 1 ? "hidden" : "visible";
  $("sih-ileri").textContent = t(adim === 3 ? "sihirbaz.bitir" : "sihirbaz.devam");
  k.querySelector("#sih-baslik")?.removeAttribute("id");
  k.querySelector(`[data-adim="${adim}"] h3`).id = "sih-baslik";
  // 1. adim: kutu durumu (canli)
  const d = u.durum();
  const h = k.querySelector('[data-adim="1"] h3');
  if (d?.bagli) {
    h.textContent = t("sihirbaz.bulundu");
    $("sih-kutu").textContent = d.kasa_c == null
      ? t("sihirbaz.bulundu_kasasiz", { rpm: d.fan_rpm ?? "—" })
      : t("sihirbaz.bulundu_acik", { rpm: d.fan_rpm ?? "—", kasa: sicaklik(d.kasa_c, u.ayarlar()) });
  } else {
    h.textContent = t("sihirbaz.bulunamadi");
    $("sih-kutu").textContent = t("sihirbaz.bulunamadi_acik");
  }
  $("sih-synapse").classList.toggle("gizli", !d || d.synapse === "Kapali");
}

export function sihirbazAc() {
  adim = 1;
  sihirCiz();
  diyalogAc($("k-sihir"), $("sih-ileri"));
}

/** `uygula` false: Esc (atla) — secimler uygulanmaz, sihirbaz bir daha acilmaz. Hangi fanin
 *  takili oldugu bilinmedigi icin kutunun kendi fani kaydedilir (1.1'den tasinanlar haric). Windows ile
 *  baslatma da oldugu gibi kalir: sihirbaz bitmeden kabuk o ayari Run kaydindan verir. */
async function sihirbazBitir(uygula) {
  diyalogKapat($("k-sihir"));
  const fan = document.querySelector('input[name="sfan"]:checked')?.value ?? "noctua";
  const baslat = document.querySelector('input[name="sbas"]:checked')?.value !== "0";
  await u.ayarDegistir((a) => {
    // Ayar dosyasi acilista okunamadiysa sihirbaz bosuna acilmis olabilir: gercek ayarlar korunur.
    if (a.sihirbaz_tamam) return u.VAZGEC;
    a.sihirbaz_tamam = true;
    if (!uygula) {
      if (!a.tasindi) a.fan_tipi = { tip: "stok" };
      return undefined;
    }
    a.fan_tipi = fan === "ozel" ? { tip: "ozel", min: 400, max: 1800 } : { tip: fan };
    a.windows_ile_baslat = baslat;
    if (baslat) a.tepside_baslat = true;
    return undefined;
  });
  if (uygula && fan === "ozel") ayarlarAc("fan");
}

// ---------------------------------------------------------------- kurulum

/** Baglami alir ve olaylari baglar; bir kez cagrilir. */
export function ayarlarKur(baglam) {
  u = baglam;
  const kAyar = $("k-ayar");
  const kSihir = $("k-sihir");
  tuzak(kAyar, () => diyalogKapat(kAyar));
  tuzak(kSihir, () => sihirbazBitir(false));
  // Diyalog ici bant yuvasi (hata/bilgi diyalog acikken burada gorunur)
  const bant = document.createElement("div");
  bant.id = "ayar-bant";
  bant.className = "ayarbant";
  $("ayaric").prepend(bant);

  for (const n of $("ayarnav").querySelectorAll("button")) n.addEventListener("click", () => bolumSec(n.dataset.b));
  $("ayar-kapat").addEventListener("click", () => diyalogKapat(kAyar));
  document.addEventListener("ayarlar-ac", (e) => ayarlarAc(e.detail?.bolum));

  // gorunum
  $("m-hazir").addEventListener("click", () => gorunumKaydet({ mod: "hazir" }));
  $("m-ozel").addEventListener("click", () => gorunumKaydet({ mod: "ozel" }));
  $("d-renk").addEventListener("input", () => onizle({ desen_renk: $("d-renk").value }));
  $("d-renk").addEventListener("change", () => gorunumKaydet({ mod: "ozel", desen_renk: $("d-renk").value }));
  for (const [id, alan, bicim] of DESEN_AYAR) {
    $(id).addEventListener("input", () => {
      $(id + "-d").textContent = bicim(Number($(id).value));
      onizle({ [alan]: Number($(id).value) });
    });
    $(id).addEventListener("change", () => gorunumKaydet({ mod: "ozel", [alan]: Number($(id).value) }));
  }
  $("anim").addEventListener("change", () => gorunumKaydet({ fan_animasyonu: $("anim").checked }));
  for (const b of $("eksen").querySelectorAll("button")) {
    b.addEventListener("click", () => gorunumKaydet({ eksen_yuzde: b.dataset.y === "1" }));
  }
  $("desen-yukle").addEventListener("click", () => $("desen-dosya").click());
  $("desen-kaldir").addEventListener("click", resmiKaldir);
  let resimHatasi = null;
  dosyaSecici($("desen-dosya"), async (d) => {
    try {
      const veri = await resimOku(d);
      u.bantKaldir(resimHatasi);
      await gorunumKaydet({ mod: "ozel", desen: "resim", desen_resmi: veri });
    } catch (e) {
      resimHatasi = u.hataGoster(e.message ?? String(e));
    }
  });
  $("tema-disa").addEventListener("click", temaDisaAktar);
  $("tema-ice").addEventListener("click", () => $("tema-dosya").click());
  dosyaSecici($("tema-dosya"), async (d) => {
    if (d.size > TEMA_SINIRI) {
      u.hataGoster(t("gorunum.tema_buyuk"));
      return;
    }
    const metin = await dosyaMetni(d);
    if (metin !== null) await temaIceAktar(metin);
  });

  // fan
  for (const r of document.querySelectorAll('input[name="fantip"]')) {
    r.addEventListener("change", () => {
      $("f-hata").textContent = "";
      if (r.value !== "ozel") {
        u.ayarDegistir((a) => { a.fan_tipi = { tip: r.value }; });
        return;
      }
      const [min, max] = u.fanSinirlari();
      u.ayarDegistir((a) => { a.fan_tipi = { tip: "ozel", min, max }; });
    });
  }
  $("f-min").addEventListener("change", sinirKaydet);
  $("f-max").addEventListener("change", sinirKaydet);
  $("f-yedek").addEventListener("change", () => {
    const [min, max] = u.fanSinirlari();
    const v = sinirla(tamSayi($("f-yedek")) ?? 1000, min, max);
    $("f-yedek").value = v;
    u.ayarDegistir((a) => { a.yedek_rpm = v; });
  });
  for (const r of document.querySelectorAll('input[name="cikis"]')) r.addEventListener("change", () => cikisKaydet(r.value));
  $("f-cikis").addEventListener("change", () => cikisKaydet("sabit"));

  // sensorler
  $("gpusec").addEventListener("change", () => {
    const v = $("gpusec").value;
    u.ayarDegistir((a) => { a.gpu_adi = v || null; });
  });
  for (const r of document.querySelectorAll('input[name="psensor"]')) {
    r.addEventListener("change", () => u.aktifProfilDegistir((p) => { p.gpu_sensor = r.value; }));
  }

  // baslangic, bildirimler, dil
  $("b-windows").addEventListener("change", (e) => u.ayarDegistir((a) => { a.windows_ile_baslat = e.target.checked; }));
  $("b-tepsi").addEventListener("change", (e) => u.ayarDegistir((a) => { a.tepside_baslat = e.target.checked; }));
  for (const [k] of ESIKLER) {
    $("n-" + k).addEventListener("change", () => esikKaydet(k));
    $(`n-${k}-c`).addEventListener("change", () => esikKaydet(k));
  }
  for (const [id, alan] of [["n-fan", "fan_durdu"], ["n-baglanti", "baglanti"], ["n-synapse", "synapse"]]) {
    $(id).addEventListener("change", (e) => u.ayarDegistir((a) => {
      a.bildirimler = { ...nesne(a.bildirimler), [alan]: e.target.checked };
    }));
  }
  for (const r of document.querySelectorAll('input[name="dil"]')) {
    r.addEventListener("change", async () => {
      await u.dilYukle(r.value);
      u.ayarDegistir((a) => { a.dil = r.value; });
    });
  }

  // sihirbaz
  $("sih-ileri").addEventListener("click", () => {
    if (adim === 3) {
      sihirbazBitir(true);
      return;
    }
    adim++;
    sihirCiz();
    $("sih-ileri").focus();
  });
  $("sih-geri").addEventListener("click", () => {
    adim = Math.max(1, adim - 1);
    sihirCiz();
    (adim === 1 ? $("sih-ileri") : $("sih-geri")).focus();
  });
}

/** Dil degisince dinamik parcalar yeniden kurulur. */
export function ayarlarDilDegisti() {
  desenAnahtari = null;
  gpuAnahtari = null;
  ayarlarCiz();
}

/** Her saniye gelen durum: acik bolum canli degerleri gosteriyorsa gunceller. */
export function ayarlarDurum() {
  if (sihirbazAcik()) sihirCiz();
  if (ayarlarAcik() && bolum === "sensorler") sensorCiz(u.ayarlar());
}
