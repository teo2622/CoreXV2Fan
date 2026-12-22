// Ana pencere: durum, sekmeler, seritler, isik, pervane, profil satiri.
// Tauri disinda (tarayicida) sahte_tauri.js ayni komut ve olay adlariyla sahte veri verir.

import { temaUygula } from "./temalar.js";
import { egriDuzenleyici } from "./egri_duzenleyici.js";
import { t, dilSec, sozlukYukle, metinleriUygula, ondalik, yuzdeYazi } from "./dil.js";
import {
  ayarlarKur, ayarlarCiz, ayarlarDurum, ayarlarDilDegisti, ayarlarAcik, sihirbazAc, sihirbazAcik, temaIceAktar,
  dosyaSecici, dosyaMetni, TEMA_SINIRI,
} from "./ayarlar.js";

if (!window.__TAURI__) await import("./sahte_tauri.js");

export const invoke = window.__TAURI__.core.invoke;
const listen = window.__TAURI__.event.listen;

const $ = (id) => document.getElementById(id);

/** Son okunan ayarlar (Ayarlar, cekirdek/src/ayarlar.rs). */
export let ayarlar = null;
/** Son gelen DurumOzeti (cekirdek/src/servis.rs). */
export let sonDurum = null;

// ---------------------------------------------------------------- ayarlar

let kuyruk = Promise.resolve();
/** ayarDegistir islevi bunu donerse kayit yapilmaz (degistirilecek sey artik yok). */
const VAZGEC = Symbol("vazgec");

/**
 * Ayarlari oku-degistir-yaz. Tepsi menusu de ayarlari degistirebildigi icin her seferinde
 * guncel ayarlar okunur; degisiklikler sirayla yazilir. Kaydettikten sonra kabugun
 * normallestirdigi hali yeniden okunup o cizilir (yerel kopyaya guvenilmez).
 * `f` bir deger donerse ayarDegistir'in sozu o degerle cozulur; kayit basarisizsa undefined.
 * `f` VAZGEC donerse hicbir sey yazilmaz ve soz VAZGEC ile cozulur.
 * `hataEylemi` ([etiket, islev]) verilirse hata bandinda "Kapat"in yaninda gorunur;
 * `hataBandi(bant)` acilan hata bandini cagirana verir.
 */
export function ayarDegistir(f, hataEylemi = null, hataBandi = null) {
  const is = kuyruk.then(async () => {
    const a = await invoke("ayarlar_al");
    const sonuc = f(a);
    if (sonuc !== VAZGEC) baslatmaUyarisi(await invoke("ayarlar_kaydet", { ayarlar: a }));
    ayarlar = await invoke("ayarlar_al");
    tumunuCiz();
    return sonuc;
  });
  kuyruk = is.catch((e) => {
    const m = hataCevir(e);
    // kabuk "Ayarlar kaydedilemedi: ..." ile baslayan hatayi zaten aciklar
    const b = hataGoster(m.startsWith(t("hata.kayit_onek")) ? m : t("hata.kaydedilemedi", { hata: m }), hataEylemi);
    hataBandi?.(b);
    ayarlariTazele();
  });
  return is.catch(() => undefined);
}

let baslatmaBandi = null;

/** Kabuk ayarlari kaydetti ama Windows ile baslatma kaydini yazamadiysa (`neden` dolu) uyari
 *  bandi; kayit basarilidir. Ayni uyari gorunuyorken yeniden okutulmaz, duzelince kalkar. */
function baslatmaUyarisi(neden) {
  if (!neden) {
    yerelBantKaldir(baslatmaBandi);
    baslatmaBandi = null;
    return;
  }
  const metin = t("hata.baslangic", { hata: neden });
  if (baslatmaBandi?.isConnected && baslatmaBandi.firstElementChild.textContent === metin) return;
  baslatmaBandi = yerelBant("", "status", metin);
}

async function ayarlariTazele() {
  try {
    ayarlar = await invoke("ayarlar_al");
    tumunuCiz();
  } catch (e) {
    hataGoster(t("hata.okunamadi", { hata: hataCevir(e) }));
  }
}

/** Aktif profil; tek dogruluk kaynagi ayarlardaki `aktif_profil`. */
export function aktifProfil(a = ayarlar) {
  return a?.profiller.find((p) => p.ad === a.aktif_profil) ?? a?.profiller[0] ?? null;
}

const AD_SINIRI = 32; // profil::ad_dogrula ile ayni (karakter)

/** profil::ad_dogrula ile ayni kural: kirpilmis, 1-32 karakter, kontrol karakteri yok.
 *  Gecerliyse kirpilmis ad, degilse null. */
export function adDogrula(ad) {
  const a = ad.trim();
  const n = [...a].length;
  return n >= 1 && n <= AD_SINIRI && !/\p{Cc}/u.test(a) ? a : null;
}

/** `p` profilinin kopyasi icin bos ad: ekrandaki ad + " (özel)" / " (custom)", doluysa "(özel 2)",
 *  "(özel 3)"…; 32 karakteri asarsa taban kirpilir. Olusan ad kaydedilir, dil degisince degismez. */
function ozelAd(p, a) {
  const ad = gorunenAd(p) || t("profil.grup");
  const etiket = t("profil.ozel_ek");
  const var_mi = (x) => a.profiller.some((q) => q.ad === x);
  for (let n = 1; ; n++) {
    const ek = n === 1 ? ` (${etiket})` : ` (${etiket} ${n})`;
    const taban = [...ad].slice(0, AD_SINIRI - [...ek].length).join("").trimEnd();
    const aday = taban + ek;
    if (!var_mi(aday)) return aday;
  }
}

/**
 * `a` ayarlarinin aktif profilini duzenlenebilir hale getirir ve onu doner.
 * Hazir profiller kaydedilirken yeniden uretildigi icin duzenlenemez: ilk duzenlemede
 * "<ad> (özel)" adli (ozelAd) kullanici profili kopyalanir ve aktif yapilir. Kopya olustuysa
 * `yeniAd` dolu doner (cagiran `profilKopyalandi(yeniAd)` ile bildirir).
 * Task 13 egri duzenlemelerinde de bunu kullanir.
 */
export function duzenlenebilirProfil(a) {
  const p = aktifProfil(a);
  if (!p || !p.hazir) return { profil: p, yeniAd: null };
  const kopya = JSON.parse(JSON.stringify(p));
  kopya.ad = ozelAd(p, a);
  kopya.hazir = false;
  a.profiller.push(kopya);
  a.aktif_profil = kopya.ad;
  return { profil: kopya, yeniAd: kopya.ad };
}

let kopyaBandi = null; // { bant, ad }: "hazir profiller degismez" bilgisi ve anlattigi kopya

/** Hazir profil kopyalandiginda kisa bilgi bandi. */
export function profilKopyalandi(yeniAd) {
  if (yeniAd) kopyaBandi = { bant: bilgiGoster(t("profil.kopyalandi", { ad: yeniAd })), ad: yeniAd };
}

/** Bandin anlattigi kopya silindiyse ya da adi degistiyse bilgi de gider. */
function kopyaBandiniDenetle() {
  if (!kopyaBandi || ayarlar.profiller.some((p) => p.ad === kopyaBandi.ad)) return;
  yerelBantKaldir(kopyaBandi.bant);
  kopyaBandi = null;
}

/** Aktif profilin kaynagini ya da GPU sensorunu degistirir. Bunlar hazir profilde de saklanir
 *  (Ayarlar::normallestir korur), kopya acilmaz; egriler icin `duzenlenebilirProfil`. */
export function aktifProfilDegistir(f) {
  return ayarDegistir((a) => {
    const p = aktifProfil(a);
    if (!p) return VAZGEC;
    f(p);
    return undefined;
  });
}

/** (en dusuk, en yuksek) rpm; FanTipi::sinirlar ile ayni. */
export function fanSinirlari(t = ayarlar?.fan_tipi) {
  if (t?.tip === "stok") return [1000, 2800];
  if (t?.tip === "ozel") {
    const min = Math.min(2800, Math.max(300, t.min));
    return [min, Math.min(2800, Math.max(min, t.max))];
  }
  return [400, 1800];
}

/** Ayarlar diyalogunu acma istegi (ayarlar.js dinler). Bolum: "gorunum", "fan", "sensorler", ... */
export function ayarlarAc(bolum) {
  document.dispatchEvent(new CustomEvent("ayarlar-ac", { detail: { bolum } }));
}

// ---------------------------------------------------------------- bicim

const birimF = () => !!ayarlar?.birim_f;
function sicaklik(c) {
  if (c == null) return "—";
  return birimF() ? `${Math.round(c * 9 / 5 + 32)} °F` : `${Math.round(c)} °C`;
}
const yuzde = (x, ust) => `${Math.max(0, Math.min(100, (x / ust) * 100))}%`;

function cubuk(id, oran) {
  $(id).style.width = oran ?? "0%";
}

// ---------------------------------------------------------------- seritler

// [sinif, sozluk anahtari (sabit, guvenilir HTML), eylem: [etiket anahtari, islev] | null]
const BANT = {
  SynapseBilgi: ["bilgi", "bant.synapse_bilgi", null],
  SynapseYonetiyor: ["", "bant.synapse_yonetiyor", ["genel.tekrar_dene", () => invoke("tekrar_dene").catch((e) => hataGoster(hataCevir(e)))]],
  KasaBekleniyor: ["bilgi", "bant.kasa_bekleniyor", null],
  GpuYok: ["", "bant.gpu_yok", ["ayar.sensorler", () => ayarlarAc("sensorler")]],
  KutuYok: ["hata", "bant.kutu_yok", null],
  KutuReddediyor: ["", "bant.kutu_reddediyor", null],
};

let bantAnahtari = null;

function bantOlustur(sinif, metin, dugme, duzMetin = false) {
  const b = document.createElement("div");
  b.className = "bant " + sinif;
  const s = document.createElement("span");
  if (duzMetin) s.textContent = metin; // disaridan (dosya, servis, profil adi) gelebilir
  else s.innerHTML = metin; // sadece sozlukteki sabit bant metinleri
  b.append(s);
  if (dugme) {
    const d = document.createElement("button");
    d.className = "dugme";
    d.textContent = dugme[0];
    d.addEventListener("click", dugme[1]);
    b.append(d);
  }
  return b;
}

function bantlariCiz(liste) {
  const anahtar = liste.join(",");
  if (anahtar === bantAnahtari) return; // ekran okuyucuya her saniye yeniden okutma
  bantAnahtari = anahtar;
  const k = $("bantlar");
  const ogeler = liste.filter((b) => BANT[b]).map((b) => {
    const [sinif, metin, eylem] = BANT[b];
    return bantOlustur(sinif, t(metin), eylem && [t(eylem[0]), eylem[1]]);
  });
  k.replaceChildren(...ogeler);
  k.classList.toggle("gizli", ogeler.length === 0);
}

/** Bandin yuvasi: Ayarlar acikken diyalogun icinde (arka plan kapali), degilse ana pencerede. */
const bantYuvasi = () => (ayarlarAcik() ? $("ayar-bant") : $("yerelbant"));
/** Bant kapaninca odagin gidecegi yer. */
const bantSonrasiOdak = () => (ayarlarAcik() ? $("ayar-kapat") : $("ayarac"));

/** Uygulamanin kendi kapatilabilir bandi (tek yuva: yenisi eskisinin yerine gecer).
 *  `eylem` ([etiket, islev]) verilirse "Kapat"tan once ikinci bir dugme olur. Bandi doner. */
function yerelBant(sinif, rol, metin, eylem = null) {
  const k = bantYuvasi();
  const b = bantOlustur(sinif, metin, [t("genel.kapat"), () => yerelBantKaldir(b)], true);
  b.setAttribute("role", rol);
  if (eylem) {
    const d = document.createElement("button");
    d.className = "dugme";
    d.dataset.eylem = "";
    d.textContent = eylem[0];
    d.addEventListener("click", eylem[1]);
    b.lastElementChild.before(d);
  }
  k.replaceChildren(b);
  k.classList.remove("gizli");
  return b;
}

/** `bant` hala gorunuyorsa kaldirir (ornegin hata, sonraki denemede duzeldiyse). */
function yerelBantKaldir(bant) {
  if (!bant?.isConnected) return;
  const k = bant.parentElement;
  const odakIcerde = bant.contains(document.activeElement);
  bant.remove();
  k.classList.toggle("gizli", k.childElementCount === 0);
  if (odakIcerde) bantSonrasiOdak().focus();
}

/** Bandin eylem dugmesini kaldirir, metni ve "Kapat" kalir (eylemin artik karsiligi yoksa). */
function bantEylemKaldir(bant) {
  const d = bant?.querySelector("[data-eylem]");
  if (!d) return;
  if (d === document.activeElement) d.nextElementSibling?.focus();
  d.remove();
}

/** Kapatilabilir hata bandi (ayar kaydetme, profil ice aktarma hatalari); istege bagli eylem
 *  dugmesi ([etiket, islev], ornegin "Tekrar dene"). */
export function hataGoster(metin, eylem = null) {
  console.error(metin);
  return yerelBant("hata", "alert", metin, eylem);
}

const BILGI_MS = 8000;

/** Kapatilabilir bilgi bandi; bir sure sonra kendiliginden kapanir. Okunurken (fare ya da odak
 *  ustunde) ve egri surukleniyorken bekler: kapaninca kayan sayfa noktayi imlecten kacirirdi. */
export function bilgiGoster(metin) {
  const b = yerelBant("bilgi", "status", metin);
  const kapat = () => {
    if (!b.isConnected) return;
    if (b.matches(":hover, :focus-within") || duzenleyici?.mesgul()) setTimeout(kapat, 1000);
    else yerelBantKaldir(b);
  };
  setTimeout(kapat, BILGI_MS);
  return b;
}

// ---------------------------------------------------------------- pervane
// Devir arttikca hizlanir; gercek hizi gostermez (1800 rpm = 30 tur/sn, goz bunu duruyor gibi gorur).
// 400 rpm = 2,4 sn/tur, 1800 rpm = 0,5 sn/tur, aralari dogrusal; aralik disi kirpilir.
// Fan duruyorsa (0 rpm) cizim de yavaslayip durur.

const azaltMq = matchMedia("(prefers-reduced-motion: reduce)");
const TEMEL_TUR_MS = 2400;
// Gercek fan gibi agir: hiz hedefe birden degil, bu zaman sabitleriyle (sn) yaklasir.
const HIZLANMA_SN = 0.9;
const YAVASLAMA_SN = 1.5;
// Pencere onde degilken kare hizi: ekranin tam hizinda donmek islemciyi bosa yorar.
const ARKA_KARE_SN = 30;
let pervaneAnim = null;
let pervaneOran = 0.05; // su anki playbackRate
let pervaneHedef = null;
let pervaneKare = null; // hiz degisirken calisan requestAnimationFrame
let pervaneZaman = 0;

export function turSuresi(rpm) {
  const r = Math.min(1800, Math.max(400, rpm));
  return 2.4 - ((r - 400) / 1400) * 1.9;
}

function animasyonAcik() {
  const g = ayarlar?.gorunum;
  return typeof g?.fan_animasyonu === "boolean" ? g.fan_animasyonu : !azaltMq.matches;
}

function pervaneCiz(rpm) {
  if (rpm == null || !animasyonAcik()) {
    if (pervaneKare !== null) cancelAnimationFrame(pervaneKare);
    pervaneKare = null;
    pervaneAnim?.pause();
    return;
  }
  pervaneAnim ??= $("pervane").animate(
    [{ transform: "rotate(0deg)" }, { transform: "rotate(-360deg)" }], // onden bakista saat yonunun tersi
    { duration: TEMEL_TUR_MS, iterations: Infinity },
  );
  pervaneHedef = rpm > 0 ? 2.4 / turSuresi(rpm) : 0;
  if (pervaneHedef === 0 && pervaneOran === 0) {
    pervaneAnim.pause();
    return;
  }
  pervaneAkis();
  if (pervaneAnim.playState !== "running") {
    pervaneAnim.playbackRate = pervaneOran;
    pervaneAnim.play();
  }
  // Hiz oturunca kare dongusu durur; donmeyi tarayici kendisi surdurur.
  if (pervaneOran !== pervaneHedef && pervaneKare === null) {
    pervaneZaman = 0;
    pervaneKare = requestAnimationFrame(pervaneAdim);
  }
}

// Onde akici, arkada basamakli (steps) doner; basamak sayisi hiza gore ~30 kare/sn verir.
function pervaneAkis() {
  if (!pervaneAnim || !pervaneHedef) return; // dururken basamak sayisi hesaplanamaz
  const kare = Math.round((2.4 / pervaneHedef) * ARKA_KARE_SN);
  const easing = document.hasFocus() ? "linear" : `steps(${kare})`;
  const etki = pervaneAnim.effect;
  if (etki.getTiming().easing !== easing) etki.updateTiming({ easing });
}
addEventListener("focus", pervaneAkis);
addEventListener("blur", pervaneAkis);

function pervaneAdim(simdi) {
  const dt = pervaneZaman ? Math.min(0.25, (simdi - pervaneZaman) / 1000) : 1 / 60;
  pervaneZaman = simdi;
  const fark = pervaneHedef - pervaneOran;
  pervaneOran += fark * (1 - Math.exp(-dt / (fark > 0 ? HIZLANMA_SN : YAVASLAMA_SN)));
  const oturdu = Math.abs(pervaneHedef - pervaneOran) < (pervaneHedef > 0 ? 0.004 : 0.02);
  if (oturdu) pervaneOran = pervaneHedef;
  pervaneAnim.playbackRate = pervaneOran; // aci korunur, pervane sicramaz
  if (pervaneOran === 0) pervaneAnim.pause();
  // Hareket bulanikligi: hiz arttikca kanatlarin izi belirir, yuzeydeki yivler kaybolur.
  const bulanik = Math.min(1, Math.max(0, (pervaneOran - 1.05) / 2.6));
  $("pervaneiz").setAttribute("opacity", bulanik.toFixed(3));
  $("pervaneyiv").setAttribute("opacity", (0.45 * (1 - bulanik)).toFixed(3));
  pervaneKare = oturdu ? null : requestAnimationFrame(pervaneAdim);
}
azaltMq.addEventListener("change", () => pervaneCiz(sonDurum?.fan_rpm));

// ---------------------------------------------------------------- isik

let isik = { acik: true, parlaklik: 60, efekt: "Sabit", ekran_kapaninca_sondur: true };
let onizleZaman = null;

function isikCiz() {
  const p = isik.acik ? isik.parlaklik : 0;
  const logo = $("logo");
  logo.setAttribute("opacity", Math.max(p / 100, 0.08));
  logo.classList.toggle("nefesli", isik.efekt === "Nefes" && p > 0);
  const yazi = p === 0 ? t("isik.logo_kapali")
    : t("isik.logo_durum", { yuzde: yuzdeYazi(p), efekt: t(isik.efekt === "Nefes" ? "isik.nefes_kucuk" : "isik.sabit_kucuk") });
  $("logodurum").textContent = yazi;
  $("kutudugme").setAttribute("aria-label", t("isik.ac_durum", { durum: yazi }));
  $("parlak").value = isik.parlaklik;
  $("parlak-d").textContent = yuzdeYazi(isik.parlaklik);
  for (const b of $("efekt").querySelectorAll("button")) {
    const s = b.dataset.e === isik.efekt;
    b.classList.toggle("secili", s);
    b.setAttribute("aria-checked", String(s));
  }
  $("ekran-sondur").checked = isik.ekran_kapaninca_sondur;
}

// Kullanici kaydiriciyi surukluyorken ya da onizleme beklerken kayitli ayar ekrana yazilmaz.
let surukluyor = false;
let sonUygulananIsik = null; // ekrana en son yazilan kayitli isik (JSON)

const isikMesgul = () => surukluyor || onizleZaman !== null;

/** Kayitli isik ayarini, kullanici etkilesimde degilse ve degistiyse ekrana yazar. */
function isikAyardan(kayitli) {
  if (!kayitli || isikMesgul()) return;
  const j = JSON.stringify(kayitli);
  if (j === sonUygulananIsik) return;
  sonUygulananIsik = j;
  isik = { ...kayitli };
  isikCiz();
}

function isikOnizle() {
  clearTimeout(onizleZaman);
  onizleZaman = setTimeout(() => {
    onizleZaman = null;
    invoke("isik_onizle", { isik: { ...isik } }).catch((e) => hataGoster(hataCevir(e)));
  }, 150);
}

/** Kaydeder; bekleyen onizleme iptal edilir (kayittan sonra eski bir onizleme gelmesin).
 *  Kaydetme servisin isigi uygulamasini da saglar. */
function isikKaydet() {
  clearTimeout(onizleZaman);
  onizleZaman = null;
  surukluyor = false;
  const kayit = { ...isik };
  sonUygulananIsik = JSON.stringify(kayit);
  return ayarDegistir((a) => { a.isik = kayit; });
}

$("parlak").addEventListener("input", (e) => {
  surukluyor = true;
  isik.parlaklik = Number(e.target.value);
  // Tepsiden kapatilmis isik, kaydirici %0'in ustune cekilince yeniden acilir.
  if (isik.parlaklik > 0) isik.acik = true;
  isikCiz();
  isikOnizle();
});
$("parlak").addEventListener("change", isikKaydet);
// Surukleme sirasinda pencere gizlenir/kapanirsa onizlenen deger kaydedilir
// (kutu onizlemedeki isikla, ayarlar eski degerle kalmasin).
const yarimKalaniKaydet = () => {
  if (isikMesgul()) isikKaydet();
  bekleyenEgriyiKaydet();
};
document.addEventListener("visibilitychange", () => { if (document.hidden) yarimKalaniKaydet(); });
window.addEventListener("pagehide", yarimKalaniKaydet);
for (const b of $("efekt").querySelectorAll("button")) {
  b.addEventListener("click", () => {
    isik.efekt = b.dataset.e;
    isikCiz();
    isikKaydet();
  });
}
$("ekran-sondur").addEventListener("change", (e) => {
  isik.ekran_kapaninca_sondur = e.target.checked;
  isikKaydet();
});

// ---------------------------------------------------------------- sekmeler

const sekmeler = [$("sekme-fan"), $("sekme-isik")];
function sekmeSec(i) {
  sekmeler.forEach((s, j) => {
    s.classList.toggle("secili", i === j);
    s.setAttribute("aria-selected", String(i === j));
  });
  $("v-fan").classList.toggle("gizli", i !== 0);
  $("v-isik").classList.toggle("gizli", i !== 1);
}
sekmeler.forEach((s, i) => {
  s.addEventListener("click", () => sekmeSec(i));
  s.addEventListener("keydown", (e) => {
    const yon = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!yon) return;
    e.preventDefault();
    const j = (i + yon + sekmeler.length) % sekmeler.length;
    sekmeSec(j);
    sekmeler[j].focus();
  });
});
$("kutudugme").addEventListener("click", () => {
  sekmeSec(1);
  sekmeler[1].focus();
});
$("ayarac").addEventListener("click", () => ayarlarAc("fan"));

// ---------------------------------------------------------------- profil satiri

let profilAnahtari = null;

function segmentSec(kap, kosul) {
  for (const b of kap.querySelectorAll("button")) {
    const s = kosul(b);
    b.classList.toggle("secili", s);
    b.setAttribute("aria-checked", String(s));
  }
}

const HAZIR_ADLAR = { Sessiz: "profil.ad_sessiz", Dengeli: "profil.ad_dengeli", Performans: "profil.ad_performans" };
/** Kullanici profili ama adini 1.1 vermis (1.0 ayarlarini tasirken): o da dile gore gosterilir. */
const ESKI_SURUM_ADI = "Önceki ayarım";

/** Ekranda gosterilen profil adi: hazir profiller dile gore (kayitli ad degismez). */
export function gorunenAd(p) {
  if (p?.hazir && HAZIR_ADLAR[p.ad]) return t(HAZIR_ADLAR[p.ad]);
  if (p && !p.hazir && p.ad === ESKI_SURUM_ADI) return t("profil.ad_onceki");
  return p?.ad ?? "";
}

function profilleriCiz() {
  kopyaBandiniDenetle();
  const k = $("profiller");
  const adlar = ayarlar.profiller.map((p) => [p.ad, gorunenAd(p)]);
  const anahtar = JSON.stringify(adlar);
  if (anahtar !== profilAnahtari) {
    profilAnahtari = anahtar;
    k.replaceChildren(...adlar.map(([ad, gorunen]) => {
      const b = document.createElement("button");
      b.setAttribute("role", "radio");
      b.dataset.ad = ad;
      b.textContent = gorunen;
      b.addEventListener("click", async () => {
        try {
          baslatmaUyarisi(await invoke("profil_sec", { ad }));
        } catch (e) {
          hataGoster(hataCevir(e));
        }
        await ayarlariTazele();
      });
      return b;
    }));
  }
  const aktif = aktifProfil()?.ad;
  segmentSec(k, (b) => b.dataset.ad === aktif);
  profilPaneliCiz();
}

// ---------------------------------------------------------------- yeni profil, ad, silme, ice/disa aktarma

const PROFIL_SINIRI = 256 * 1024; // profil dosyasi en fazla (bayt)

// Profil satirindaki acik is: ad formu ("yeni" | "ad") ya da silme onayi ("sil"); yoksa null.
// `ad`: adi degisecek/silinecek profil. `surecte`: kaydi bitmedi (ikinci kez baslatilmaz).
let panel = null;

/** Profil satirinin dugmeleri, ad formu ve silme onayi. "Yeniden adlandir" ve "Sil" sadece etkin
 *  profil kullanicininken gorunur. Etkin profil disaridan (tepsi) degistiyse acik is kapanir. */
function profilPaneliCiz() {
  const p = aktifProfil();
  if (panel?.ad && !panel.surecte && p?.ad !== panel.ad) {
    const odakIcerde = $("yeni-form").contains(document.activeElement) || $("sil-onay").contains(document.activeElement);
    panel = null;
    if (odakIcerde) {
      $("yeni-profil").classList.remove("gizli");
      $("yeni-profil").focus();
    }
  }
  const tur = panel?.tur ?? null;
  const odak = document.activeElement;
  $("yeni-profil").classList.toggle("gizli", tur !== null);
  for (const id of ["profil-adlandir", "profil-sil"]) {
    const gizli = tur !== null || !p || p.hazir;
    $(id).classList.toggle("gizli", gizli);
    if (gizli && tur === null && odak === $(id)) $("yeni-profil").focus();
  }
  $("yeni-form").classList.toggle("gizli", tur !== "yeni" && tur !== "ad");
  $("sil-onay").classList.toggle("gizli", tur !== "sil");
  const soru = tur === "sil" ? t("profil.sil_soru", { ad: gorunenAd({ ad: panel.ad }) }) : "";
  if ($("sil-soru").textContent !== soru) $("sil-soru").textContent = soru;
}

function adHatasi(m) {
  $("yeni-hata").textContent = m;
  if (m) $("yeni-ad").setAttribute("aria-invalid", "true");
  else $("yeni-ad").removeAttribute("aria-invalid");
}

/** Ad formu: "yeni" (etkin profilden kopya) ya da "ad" (etkin kullanici profilinin adi). */
function adFormuAc(tur) {
  const p = aktifProfil();
  if (!p || (tur === "ad" && p.hazir)) return;
  panel = { tur, ad: tur === "ad" ? p.ad : null, surecte: false };
  $("yeni-ad").value = tur === "ad" ? gorunenAd(p) : ozelAd(p, ayarlar);
  // data-dil* da degisir: dil degisince dogru metin yazilir
  const etiket = tur === "ad" ? "profil.ad_degistir" : "profil.yeni_ad";
  $("yeni-ad").dataset.dilAria = etiket;
  $("yeni-ad").setAttribute("aria-label", t(etiket));
  const dugme = tur === "ad" ? "genel.kaydet" : "profil.olustur";
  $("yeni-tamam").dataset.dil = dugme;
  $("yeni-tamam").textContent = t(dugme);
  adHatasi("");
  profilPaneliCiz();
  $("yeni-ad").focus();
  $("yeni-ad").select();
}

function silmeOnayiAc() {
  const p = aktifProfil();
  if (!p || p.hazir) return;
  panel = { tur: "sil", ad: p.ad, surecte: false };
  profilPaneliCiz();
  $("sil-vazgec").focus();
}

const PANEL_DUGMESI = { yeni: "yeni-profil", ad: "profil-adlandir", sil: "profil-sil" };

/** Acik isi kapatir; odak onu acan dugmeye doner. */
function panelKapat() {
  const tur = panel?.tur;
  if (!tur || panel.surecte) return;
  panel = null;
  adHatasi("");
  profilPaneliCiz();
  $(PANEL_DUGMESI[tur]).focus();
}

const profilDugmesi = (ad) => [...$("profiller").querySelectorAll("button")].find((x) => x.dataset.ad === ad);

/** Etkin profilin `ad` adli kopyasi; etkin profil o olur. */
function yeniProfilOlustur(ad) {
  return ayarDegistir((a) => {
    if (a.profiller.some((p) => p.ad === ad)) return "var";
    const kaynak = aktifProfil(a);
    if (!kaynak) return "yok";
    const p = JSON.parse(JSON.stringify(kaynak));
    p.ad = ad;
    p.hazir = false;
    a.profiller.push(p);
    a.aktif_profil = ad;
    return "tamam";
  });
}

/** Kullanici profilinin adini yerinde degistirir. Bekleyen egri duzenlemesi once eski adla
 *  kaydedilir; kaydedilemezse ad degismez (hata bandi gorunur). */
async function profilAdlandir(eski, ad) {
  if (!(await bekleyenEgriyiKaydet())) return undefined;
  const sonuc = await ayarDegistir((a) => {
    const p = a.profiller.find((q) => q.ad === eski && !q.hazir);
    if (!p) return VAZGEC;
    if (a.profiller.some((q) => q !== p && q.ad === ad)) return "var";
    p.ad = ad;
    if (a.aktif_profil === eski) a.aktif_profil = ad;
    adDegisimi = { eski, yeni: ad }; // kayittan sonraki ilk cizimde duzenleyiciye islenir
    return "tamam";
  });
  adDegisimi = null;
  return sonuc;
}

async function adFormuGonder() {
  const is = panel;
  if (!is || is.surecte || is.tur === "sil") return;
  const hata = (m) => {
    adHatasi(m);
    $("yeni-ad").focus();
  };
  const ad = adDogrula($("yeni-ad").value);
  if (!ad) return hata(t("hata.profil_ad"));
  // ad ayni kaldi (kayitli ya da ekranda gorunen haliyle)
  if (is.tur === "ad" && (ad === is.ad || ad === gorunenAd({ ad: is.ad }))) return panelKapat();
  if (ayarlar?.profiller.some((p) => p.ad === ad)) return hata(t("profil.ad_var"));
  is.surecte = true;
  const sonuc = await (is.tur === "ad" ? profilAdlandir(is.ad, ad) : yeniProfilOlustur(ad));
  is.surecte = false;
  if (sonuc === "var") return hata(t("profil.ad_var"));
  if (sonuc === undefined || sonuc === "yok") return profilPaneliCiz(); // hata bandi gorundu; form acik kalir
  panelKapat();
  if (is.tur === "yeni") (profilDugmesi(ad) ?? $("yeni-profil")).focus();
}

/** Onaylanan silme. Profilin bekleyen egri duzenlemesi birakilir (profil yeniden olusmasin);
 *  silme kaydedilemezse duzenleme yeniden kayda girer. */
async function profilSil() {
  const is = panel;
  if (is?.tur !== "sil" || is.surecte) return;
  is.surecte = true;
  const bekleyen = kayitZamani !== null;
  clearTimeout(kayitZamani);
  kayitZamani = null;
  const sonuc = await ayarDegistir((a) => {
    const i = a.profiller.findIndex((q) => q.ad === is.ad && !q.hazir);
    if (i < 0) return VAZGEC;
    a.profiller.splice(i, 1);
    if (a.aktif_profil === is.ad) a.aktif_profil = "Dengeli";
    return "tamam";
  });
  is.surecte = false;
  if (sonuc === undefined) {
    if (bekleyen && kayitZamani === null) kayitZamani = setTimeout(egriKaydet, 400);
    profilPaneliCiz();
    return;
  }
  if (duzenleyici?.profil.ad === is.ad || egriProfil?.ad === is.ad) {
    // silme kaydedilirken yapilmis bir duzenleme de gider; geri alma yigini yeni adla bosalir
    clearTimeout(kayitZamani);
    kayitZamani = null;
    egriDuzenlemesiniBirak();
    const p = aktifProfil();
    duzenleyici?.degistir(kopyala(p), egriSecenekleri(p));
  }
  panel = null;
  profilPaneliCiz();
  (profilDugmesi(aktifProfil()?.ad) ?? $("yeni-profil")).focus();
}

$("yeni-profil").addEventListener("click", () => adFormuAc("yeni"));
$("profil-adlandir").addEventListener("click", () => adFormuAc("ad"));
$("profil-sil").addEventListener("click", silmeOnayiAc);
$("yeni-form").addEventListener("submit", (e) => {
  e.preventDefault();
  adFormuGonder();
});
$("yeni-vazgec").addEventListener("click", panelKapat);
$("sil-vazgec").addEventListener("click", panelKapat);
$("sil-evet").addEventListener("click", profilSil);
for (const id of ["yeni-form", "sil-onay"]) {
  $(id).addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    panelKapat();
  });
}
$("yeni-ad").addEventListener("input", () => adHatasi(""));

/** Profil dosyasi metnini ice aktarir; hata bant olarak gosterilir, ayarlar degismez. */
async function profilIceAktar(metin) {
  try {
    const ad = await invoke("profil_ice", { json: metin });
    await ayarlariTazele();
    bilgiGoster(t("profil.alindi", { ad }));
  } catch (e) {
    hataGoster(t("profil.ice_hata", { hata: hataCevir(e) }));
  }
}

/** Secilen ya da birakilan .json dosyasi: tema dosyasiysa tema, degilse profil olarak. */
async function jsonDosyasi(dosya) {
  if (!/\.json$/i.test(dosya.name)) {
    hataGoster(t("profil.ice_hata", { hata: t("hata.profil_degil") }));
    return;
  }
  // tema dosyasi gomulu resim tasiyabilir; profil dosyasi kucuktur
  if (dosya.size > TEMA_SINIRI) {
    hataGoster(t("profil.ice_hata", { hata: t("profil.buyuk") }));
    return;
  }
  const metin = await dosyaMetni(dosya);
  if (metin === null) return;
  let tip = null;
  try {
    tip = JSON.parse(metin)?.tip;
  } catch {
    // gecersiz JSON: profil_ice anlasilir hatayi verir
  }
  if (tip === "CoreXV2Fan-tema") return temaIceAktar(metin);
  if (dosya.size > PROFIL_SINIRI) {
    hataGoster(t("profil.ice_hata", { hata: t("profil.buyuk") }));
    return;
  }
  return profilIceAktar(metin);
}

$("ice-aktar").addEventListener("click", () => $("profil-dosya").click());
dosyaSecici($("profil-dosya"), async (d) => {
  if (d.size > PROFIL_SINIRI) {
    hataGoster(t("profil.ice_hata", { hata: t("profil.buyuk") }));
    return;
  }
  const metin = await dosyaMetni(d);
  if (metin !== null) await profilIceAktar(metin);
});

$("disa-aktar").addEventListener("click", async () => {
  const p = aktifProfil();
  if (!p) return;
  try {
    if (await invoke("profil_disa_kaydet", { ad: p.ad })) bilgiGoster(t("profil.kaydedildi", { ad: gorunenAd(p) }));
  } catch (e) {
    hataGoster(hataCevir(e));
  }
});

// Pencereye .json birakma (Tauri'nin birakma yakalayicisi kapali: kabuk.rs).
{
  const pencere = $("pencere");
  let derinlik = 0;
  const turler = (e) => [...(e.dataTransfer?.types ?? [])];
  // sihirbaz acikken dosya alinmaz (window dinleyicisi birakmayi etkisiz kilar)
  const dosyaVar = (e) => turler(e).includes("Files") && !sihirbazAcik();
  pencere.addEventListener("dragenter", (e) => {
    if (!dosyaVar(e)) return;
    e.preventDefault();
    derinlik++;
    pencere.classList.add("surukle");
  });
  pencere.addEventListener("dragover", (e) => {
    if (!dosyaVar(e)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "copy";
  });
  pencere.addEventListener("dragleave", () => {
    derinlik = Math.max(0, derinlik - 1);
    if (derinlik === 0) pencere.classList.remove("surukle");
  });
  pencere.addEventListener("drop", (e) => {
    if (!dosyaVar(e)) return;
    e.preventDefault();
    derinlik = 0;
    pencere.classList.remove("surukle");
    const d = e.dataTransfer.files?.[0];
    if (d) jsonDosyasi(d);
  });
  // Baska hicbir sey birakilamaz: tarayicidan suruklenen bir baglanti ya da dosya pencereyi o
  // adrese goturmesin (kabuk.rs `on_navigation` ikinci engeldir). Yazi alanina duz metin serbest.
  const yaziAlani = (x) => x instanceof Element && x.matches('input[type="text"], input[type="number"], textarea') && !x.disabled;
  const duzMetin = (e) => turler(e).includes("text/plain") && !turler(e).some((x) => x === "text/uri-list" || x === "Files");
  for (const olay of ["dragover", "drop"]) {
    window.addEventListener(olay, (e) => {
      if (duzMetin(e) && yaziAlani(e.target)) return;
      e.preventDefault();
      if (olay === "dragover" && e.dataTransfer && !dosyaVar(e)) e.dataTransfer.dropEffect = "none";
    });
  }
}

for (const b of $("kaynak").querySelectorAll("button")) {
  b.addEventListener("click", () => {
    // tek kaynak secilince "Yuksek olan"a gecildiginde de o egri onde kalir
    if (b.dataset.k !== "yuksek_olan") onEgri = b.dataset.k;
    aktifProfilDegistir((p) => { p.kaynak = b.dataset.k; });
  });
}
$("gpusensor").addEventListener("change", (e) => aktifProfilDegistir((p) => { p.gpu_sensor = e.target.value; }));
for (const b of $("birim").querySelectorAll("button")) {
  b.addEventListener("click", () => ayarDegistir((a) => { a.birim_f = b.dataset.f === "1"; }));
}

function kaynakCiz() {
  const p = aktifProfil();
  if (!p) return;
  segmentSec($("kaynak"), (b) => b.dataset.k === p.kaynak);
  $("gpusensor").classList.toggle("gizli", p.kaynak === "kasa");
  // kartin vermedigi sensor secilemez (secili olan yine gorunur)
  const g = sonDurum?.gpu ?? null;
  for (const o of $("gpusensor").options) {
    const vermiyor = g !== null && g[o.value === "hotspot" ? "hotspot_c" : o.value + "_c"] == null;
    o.disabled = vermiyor && o.value !== p.gpu_sensor;
    const yazi = t("sensor." + o.value) + (vermiyor ? ` (${t("sensor.vermiyor_kucuk")})` : "");
    if (o.textContent !== yazi) o.textContent = yazi; // her saniye yazilirsa acik liste titrer
  }
  $("gpusensor").value = p.gpu_sensor;
  segmentSec($("birim"), (b) => (b.dataset.f === "1") === birimF());
}

// ---------------------------------------------------------------- egri

// "Yuksek olan"da onde duran (duzenlenen) egri; sadece bu oturumda tutulur.
let onEgri = "kasa";
let duzenleyici = null;
// Duzenleyicinin elindeki profil (onDegisti ile gelir) ve hazir profilden kopyalandiysa kaynagi.
let egriProfil = null;
let egriKaynakAd = null;
let kayitZamani = null; // 400 ms gecikmeli kayit bekliyor
let kayitSurecte = 0; // ayarDegistir kuyrugundaki egri kayitlari
// Son egri kaydi basarisiz: yerel duzenleme ekranda "kaydedilmedi" olarak kalir; "Tekrar dene"
// ya da sonraki duzenleme yeniden kaydeder. Baska profile gecilince birakilir.
let kaydedilmedi = false;
let egriHataBandi = null;
let adDegisimi = null; // kaydedilmekte olan yeniden adlandirma: { eski, yeni }

/** Kullanici egriyi duzenliyor ya da kaydi bitmedi: kayitli veri egrinin ustune yazilmaz. */
const egriMesgul = () => !!duzenleyici?.mesgul() || kayitZamani !== null || kayitSurecte > 0 || kaydedilmedi;

function kaydedilmediYap(evet) {
  kaydedilmedi = evet;
  $("egri-kayitsiz").classList.toggle("gizli", !evet);
}
const kopyala = (x) => JSON.parse(JSON.stringify(x));

function egriSecenekleri(p) {
  return {
    kaynak: p.kaynak,
    on: onEgri,
    sinir: fanSinirlari(),
    birimF: birimF(),
    eksenYuzde: ayarlar?.gorunum?.eksen_yuzde === true,
  };
}

/** Duzenleyiciden gelen her degisiklik: hazir profilse bir kez kopyalanir, kayit 400 ms ertelenir. */
function egriDegisti(profil) {
  if (profil.hazir) {
    // Hazir profiller kaydedilirken yeniden uretilir: ilk degisiklikte (surukleme basinda)
    // "<ad> (özel)" adini alir; sonraki hareketler bu kopyayi duzenler. Kopya kayitta olusur.
    const { profil: kopya } = duzenlenebilirProfil(kopyala({ ...ayarlar, aktif_profil: profil.ad }));
    egriKaynakAd = profil.ad;
    profil.ad = kopya.ad;
    profil.hazir = false;
  }
  egriProfil = profil;
  clearTimeout(kayitZamani);
  kayitZamani = null;
  // Surukleme surerken kaydedilmez (kopya bandi pencereyi kaydirip noktayi imlecin altindan
  // kacirmasin); duzenleyici surukleme bitince onDegisti'yi yeniden cagirir.
  if (!duzenleyici?.mesgul()) kayitZamani = setTimeout(egriKaydet, 400);
}

/** Hata bandindaki "Tekrar dene". Kayit surerken ikinci tiklama yok sayilir (kopya profil iki kez
 *  olusmasin); kayit yine basarisizsa yeni bant, etkin dugmesiyle gelir. */
function egriTekrarDene() {
  if (kayitSurecte > 0) return;
  // disabled degil: klavye odagi dugmede kalsin
  egriHataBandi?.querySelector("[data-eylem]")?.setAttribute("aria-disabled", "true");
  egriKaydet();
}

/** Kaydedilecek yerel duzenleme kalmadi: isaret ve eski bandin "Tekrar dene"si kalkar, metni kalir. */
function egriDuzenlemesiniBirak() {
  kaydedilmediYap(false);
  bantEylemKaldir(egriHataBandi);
  egriHataBandi = null;
  egriProfil = null;
  egriKaynakAd = null;
}

/** Kuyrukta bekleyen egri kayitlari: bu arada profilin adi degisirse kayit yeni adla yapilir. */
const suruyorEgriler = new Set();

async function egriKaydet() {
  clearTimeout(kayitZamani);
  kayitZamani = null;
  if (!egriProfil) return;
  const p = kopyala(egriProfil);
  const kaynakAd = egriKaynakAd;
  suruyorEgriler.add(p);
  kayitSurecte++;
  try {
    const sonuc = await ayarDegistir((a) => {
      let hedef = a.profiller.find((q) => q.ad === p.ad && !q.hazir);
      let yeniAd = null;
      if (!hedef) {
        // henuz kaydedilmemis kopya: hazir kaynagi Task 12 yardimcisiyla kopyalanir
        if (!kaynakAd || !a.profiller.some((q) => q.ad === kaynakAd && q.hazir)) return VAZGEC;
        const aktif = a.aktif_profil;
        a.aktif_profil = kaynakAd;
        ({ profil: hedef, yeniAd } = duzenlenebilirProfil(a));
        // bu arada baska profile gecildiyse o secim korunur (kopya yine olusur)
        if (aktif !== kaynakAd) a.aktif_profil = aktif;
      }
      hedef.kasa_egrisi = p.kasa_egrisi;
      hedef.gpu_egrisi = p.gpu_egrisi;
      return { yeniAd };
    }, [t("genel.tekrar_dene"), egriTekrarDene], (b) => { egriHataBandi = b; });
    if (sonuc === undefined) {
      // ayarDegistir hata bandini "Tekrar dene" ile gosterdi; duzenleme yerelde kalir
      kaydedilmediYap(true);
      return;
    }
    if (sonuc === VAZGEC) {
      // profil (ya da kopyalanacak hazir kaynak) artik yok: kayit hatasi degil, kayitli hale donulur
      egriDuzenlemesiniBirak();
      return;
    }
    kaydedilmediYap(false);
    yerelBantKaldir(egriHataBandi);
    egriHataBandi = null;
    const { yeniAd } = sonuc;
    if (yeniAd) {
      if (egriKaynakAd === kaynakAd) egriKaynakAd = null;
      if (egriProfil?.ad === p.ad) egriProfil.ad = yeniAd; // ad kayitta farkli cikmissa
      profilKopyalandi(yeniAd);
    }
  } finally {
    suruyorEgriler.delete(p);
    kayitSurecte--;
    if (!egriMesgul()) egriCiz();
  }
}

/** Bekleyen egri kaydi hemen yazilir (pencere gizlenir/kapanirken, profilin adi degismeden once).
 *  Kaydedilmemis duzenleme kalmadiysa true. */
async function bekleyenEgriyiKaydet() {
  if (kayitZamani !== null || (egriProfil && (duzenleyici?.mesgul() || kaydedilmedi))) await egriKaydet();
  return !kaydedilmedi;
}

/** Profilin adi degistiyse duzenleyicideki profil de yeni adi alir: suren duzenleme yeni adla
 *  kaydedilir, geri alma yigini korunur (`degistir` yigini ad degisince bosaltir). */
function egriAdiniTasi() {
  if (!adDegisimi || !ayarlar.profiller.some((p) => p.ad === adDegisimi.yeni)) return;
  for (const p of [duzenleyici?.profil, egriProfil, ...suruyorEgriler]) if (p?.ad === adDegisimi.eski) p.ad = adDegisimi.yeni;
}

function lejantCiz(p) {
  const k = $("egrisec");
  k.classList.toggle("gizli", p.kaynak !== "yuksek_olan");
  segmentSec(k, (b) => b.dataset.e === onEgri);
}

function egriSec(k) {
  onEgri = k;
  const p = aktifProfil();
  if (p) lejantCiz(p);
  duzenleyici?.ayarla({ on: k });
}

for (const b of $("egrisec").querySelectorAll("button")) b.addEventListener("click", () => egriSec(b.dataset.e));

function egriCiz() {
  const p = aktifProfil();
  if (!p) return;
  egriAdiniTasi();
  if (!duzenleyici) {
    duzenleyici = egriDuzenleyici($("egri"), {
      profil: kopyala(p), ...egriSecenekleri(p), onDegisti: egriDegisti, onEgriSecildi: egriSec,
    });
  } else if (kaydedilmedi && !duzenleyici.mesgul() && kayitZamani === null && kayitSurecte === 0
      && p.ad !== duzenleyici.profil.ad && p.ad !== egriKaynakAd) {
    // kaydedilemeyen duzenleme varken baska profile gecildi: duzenleme birakilir, hata metni kalir
    egriDuzenlemesiniBirak();
    duzenleyici.degistir(kopyala(p), egriSecenekleri(p));
  } else if (egriMesgul()) {
    // veri degil, sadece gosterim (birim, sinir, kaynak) guncellenir
    duzenleyici.ayarla(egriSecenekleri(p));
  } else {
    egriProfil = null;
    egriKaynakAd = null;
    duzenleyici.degistir(kopyala(p), egriSecenekleri(p));
  }
  lejantCiz(p);
  duzenleyici.ciz(sonDurum);
}

// ---------------------------------------------------------------- durum

/** DurumOzeti'ni ekrana cizer (her saniye "durum" olayiyla gelir). */
export function durumCiz(d) {
  // Profil pencere disinda (tepsi menusu) degistiyse ayarlari yeniden oku; aktif profilin
  // tek dogruluk kaynagi ayarlar. Sadece servisin bildirdigi ad degisince tetiklenir.
  const profilDegisti = sonDurum && d.aktif_profil !== sonDurum.aktif_profil && d.aktif_profil !== ayarlar?.aktif_profil;
  sonDurum = d;
  if (profilDegisti) ayarlariTazele();

  const dz = $("durum");
  dz.classList.toggle("kopuk", !d.bagli);
  $("durum-yazi").textContent = t(d.bekliyor ? "durum.baglaniyor" : !d.bagli ? "durum.bagli_degil" : d.synapse === "Kapali" ? "durum.synapse_kapali" : "durum.synapse_acik");

  bantlariCiz(d.bantlar ?? []);

  $("o-kasa").textContent = sicaklik(d.kasa_c);
  cubuk("c-kasa", d.kasa_c == null ? null : yuzde(d.kasa_c, 100));

  const g = d.gpu;
  const gc = g ? g.cekirdek_c ?? g.hotspot_c : null;
  $("o-gpu").textContent = sicaklik(gc);
  cubuk("c-gpu", gc == null ? null : yuzde(gc, 100));
  // GPU isininca renk + yazi (anlam sadece renkle verilmez)
  const seviye = gc == null ? null : gc >= 85 ? "sicak" : gc >= 65 ? "ilik" : null;
  $("c-gpu").className = seviye ?? "";
  const et = $("gpu-etiket");
  et.className = "etiket" + (seviye ? (seviye === "sicak" ? " sicak" : "") : " gizli");
  et.textContent = seviye ? t("olcum." + seviye) : "";

  $("o-voltaj").textContent = g?.voltaj_v != null ? `${ondalik(g.voltaj_v, 2)} V` : "—";
  cubuk("c-voltaj", g?.voltaj_v != null ? yuzde(g.voltaj_v, 1.3) : null);
  $("o-guc").textContent = g?.guc_w != null ? `${Math.round(g.guc_w)} W` : "—";
  cubuk("c-guc", g?.guc_w != null ? yuzde(g.guc_w, 350) : null);
  $("o-yuk").textContent = g?.yuk_yuzde != null ? yuzdeYazi(Math.round(g.yuk_yuzde)) : "—";
  cubuk("c-yuk", g?.yuk_yuzde != null ? yuzde(g.yuk_yuzde, 100) : null);
  $("o-saat").textContent = g?.saat_mhz != null ? `${Math.round(g.saat_mhz)} MHz` : "—";
  cubuk("c-saat", g?.saat_mhz != null ? yuzde(g.saat_mhz, 3000) : null);

  const [, max] = fanSinirlari();
  $("fanrpm").textContent = d.fan_rpm != null ? `${d.fan_rpm} rpm` : "—";
  cubuk("c-fan", d.fan_rpm != null ? yuzde(d.fan_rpm, max) : null);
  const hedefFarkli = d.fan_rpm != null && d.hedef_rpm != null && d.hedef_rpm !== d.fan_rpm;
  $("fanhedef").classList.toggle("gizli", !hedefFarkli);
  $("fanhedef").textContent = hedefFarkli ? t("olcum.hedef", { rpm: d.hedef_rpm }) : "";
  pervaneCiz(d.fan_rpm);

  if (ayarlar) {
    profilleriCiz();
    kaynakCiz();
    egriCiz();
  }
  ayarlarDurum();
}

function tumunuCiz() {
  if (!ayarlar) return;
  temaUygula(ayarlar.gorunum);
  isikAyardan(ayarlar.isik);
  profilleriCiz();
  kaynakCiz();
  if (sonDurum) durumCiz(sonDurum);
  else egriCiz();
  ayarlarCiz();
}

// ---------------------------------------------------------------- dil

// Kabugun bilinen (Turkce) hata metinleri sozluk anahtarlarina; bilinmeyenler oldugu gibi.
const HATALAR = [
  [/^Profil bulunamadı: (.*)$/s, (m) => t("hata.profil_yok", { ad: m[1] })],
  [/^Bu dosya bir Core X V2 Fan profili değil$/, () => t("hata.profil_degil")],
  [/^Bu profil dosyasının sürümü desteklenmiyor$/, () => t("hata.profil_surum")],
  [/^Profil adı 1-32 karakter olmalı$/, () => t("hata.profil_ad")],
  [/^Profil dosyasında '(.+)' eksik$/, (m) => t("hata.profil_eksik", { alan: m[1] })],
  [/^Profil dosyasında '(.+)' geçersiz$/, (m) => t("hata.profil_gecersiz", { alan: m[1] })],
  [/^Bir eğri 2-10 noktadan oluşmalı$/, () => t("hata.egri_sayi")],
  [/^Eğri noktası izin verilen aralığın dışında$/, () => t("hata.egri_aralik")],
  [/^Aynı sıcaklıkta iki nokta olamaz$/, () => t("hata.egri_ayni")],
  [/^Eğri noktası \[sıcaklık, rpm\] olmalı$/, () => t("hata.egri_bicim")],
  [/^Servis çalışmıyor$/, () => t("hata.servis")],
  [/^Ayarlar kaydedilemedi: Ayar dosyası okunamıyor$/, () => t("hata.kayit_okunamiyor")],
  [/^Ayarlar kaydedilemedi: (.*)$/s, (m) => t("hata.kaydedilemedi", { hata: m[1] })],
  [/^Ayarlar geçersiz: (.*)$/s, (m) => t("hata.ayar_gecersiz", { hata: m[1] })],
  [/^Dosya yazılamadı: (.*)$/s, (m) => t("hata.dosya_yazilamadi", { hata: m[1] })],
  [/^Bu bir Core X V2 Fan teması değil$/, () => t("gorunum.tema_degil")],
];

/** IPC hatasini kullanicinin diline cevirir. */
export function hataCevir(e) {
  const m = String(e?.message ?? e);
  for (const [d, f] of HATALAR) {
    const r = m.match(d);
    if (r) return f(r);
  }
  return m;
}

/** Arayuz dilini degistirir: sozluk yuklenir, statik ve uretilen metinler yeniden yazilir. */
export async function dilYukle(kod) {
  try {
    await sozlukYukle(kod);
  } catch (e) {
    console.error("dil yuklenemedi", e);
    return;
  }
  metinleriUygula(document);
  bantAnahtari = null;
  // eski dilde kalan yerel bant kaldirilir (kaydedilmemis egrinin "Tekrar dene" bandi kalir)
  if (!kaydedilmedi) for (const y of [$("yerelbant"), $("ayar-bant")]) yerelBantKaldir(y?.firstElementChild);
  isikCiz();
  ayarlarDilDegisti();
  if (ayarlar) tumunuCiz();
}

// ---------------------------------------------------------------- acilis

ayarlarKur({
  invoke, ayarlar: () => ayarlar, durum: () => sonDurum, ayarDegistir, aktifProfil, aktifProfilDegistir,
  fanSinirlari, hataGoster, bilgiGoster, hataCevir, dilYukle, gorunenAd, bantKaldir: yerelBantKaldir, VAZGEC,
});
// Dil: ayardaki secim, yoksa Windows'un dili. Sozluk ilk cizimden once yuklenir.
let ilkHata = null;
try {
  ayarlar = await invoke("ayarlar_al");
} catch (e) {
  ilkHata = e;
}
await dilYukle(dilSec(ayarlar?.dil));
if (ilkHata !== null) hataGoster(t("hata.okunamadi", { hata: hataCevir(ilkHata) }));
isikCiz();
tumunuCiz();
try {
  durumCiz(await invoke("durum_al"));
} catch (e) {
  hataGoster(t("hata.durum", { hata: hataCevir(e) }));
}
await listen("durum", (olay) => durumCiz(olay.payload));
// Tepsi menusu (isik ac/kapa, profil) ayarlari pencere disinda degistirebilir.
window.addEventListener("focus", ayarlariTazele);
// Ilk acilis: sihirbaz bitene (ya da Esc ile atlanana) kadar her acilista.
if (ayarlar && !ayarlar.sihirbaz_tamam) sihirbazAc();
