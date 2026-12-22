// Arayuz dili: ui/dil/<kod>.json sozlugu (duz nesne, "bolum.anahtar": "metin").
// Statik metinler index.html'de data-dil (textContent), data-dil-html (sabit, guvenilir
// sozluk HTML'i), data-dil-aria (aria-label) ve data-dil-title (title) oznitelikleriyle.

let sozluk = {};
let kod = "tr";

/** Gecerli dil kodu ("tr" | "en"). */
export const dilKodu = () => kod;

/** Ayar ya da Windows dilinden kod: "tr" ile baslarsa Turkce, degilse Ingilizce. */
export function dilSec(ayar) {
  if (ayar === "tr" || ayar === "en") return ayar;
  return (navigator.language ?? "").toLowerCase().startsWith("tr") ? "tr" : "en";
}

/** Sozlugu yukler; okunamazsa onceki sozluk kalir (hata firlatir). */
export async function sozlukYukle(yeniKod) {
  const k = yeniKod === "en" ? "en" : "tr";
  const yanit = await fetch(`dil/${k}.json`);
  if (!yanit.ok) throw new Error(`dil/${k}.json: ${yanit.status}`);
  sozluk = await yanit.json();
  kod = k;
  document.documentElement.lang = k;
}

/** Sozlukten metin; `{ad}` yer tutuculari `p`'den doldurulur. Anahtar yoksa anahtarin kendisi. */
export function t(anahtar, p = null) {
  let m = sozluk[anahtar];
  if (typeof m !== "string") return anahtar;
  if (p) m = m.replace(/\{(\w+)\}/g, (x, a) => (a in p ? String(p[a]) : x));
  return m;
}

/** `kok` altindaki data-dil* ozniteliklerini sozlukle doldurur. */
export function metinleriUygula(kok = document) {
  for (const e of kok.querySelectorAll("[data-dil]")) e.textContent = t(e.dataset.dil);
  for (const e of kok.querySelectorAll("[data-dil-html]")) e.innerHTML = t(e.dataset.dilHtml);
  for (const e of kok.querySelectorAll("[data-dil-aria]")) e.setAttribute("aria-label", t(e.dataset.dilAria));
  for (const e of kok.querySelectorAll("[data-dil-title]")) e.title = t(e.dataset.dilTitle);
}

/** Ondalik sayi, dile gore ayirici (tr: virgul). */
export function ondalik(x, n) {
  const s = x.toFixed(n);
  return kod === "tr" ? s.replace(".", ",") : s;
}

/** Yuzde yazisi: tr "%60", en "60%". */
export const yuzdeYazi = (n) => (kod === "tr" ? `%${n}` : `${n}%`);
