// Hazir temalar, ozel tema ve arka plan deseni uretimi.
//
// `Ayarlar.gorunum` bicimi (alanlarin hepsi istege bagli; bos nesne = Klasik):
//   mod:            "hazir" | "ozel"                (varsayilan "hazir")
//   hazir:          "klasik" | "buz" | "ametist" | "kagit"
//                   (ozel modda renkleri eksik kalan alanlarin geldigi taban tema)
//   renkler:        { zemin, yuzey, yazi, soluk, vurgu, cizgi? }   (ozel)
//   desen:          desen slug'i | null (Yok) | "resim"           (ozel)
//   desen_resmi:    "data:image/...;base64,..."  (desen == "resim" iken)
//   desen_renk:     "#rrggbb", opak: 0-40 (%), olcek: 0.5-4, aci: 0-180 (derece)
//   fan_animasyonu: true | false  (yoksa: Windows animasyonlari kapaliysa kapali)
//   eksen_yuzde:    true | false  (fan egrisinin devir ekseni %; saklama hep rpm)

let desenListesi = [];
try {
  const yanit = await fetch("desenler.json");
  desenListesi = (await yanit.json()).desenler ?? [];
} catch {
  desenListesi = []; // desensiz devam: tema renkleri yine uygulanir
}
export const DESENLER = desenListesi;

export const HAZIR_TEMALAR = [
  { id: "klasik", ad: "Klasik", en: "Classic", desen: "circles-4", desenRenk: "#ffffff", opak: 8, olcek: 1, aci: 0,
    r: { zemin: "#232326", yuzey: "#18181a", yazi: "#ececec", soluk: "#9b9ba1", vurgu: "#4fd15a", vurguyazi: "#0b2a0f", cizgi: "#36363b" } },
  { id: "buz", ad: "Buz", en: "Frost", desen: "geometric-9", desenRenk: "#8fb3d9", opak: 7, olcek: 1.5, aci: 0,
    r: { zemin: "#10151b", yuzey: "#151c24", yazi: "#e4ebf3", soluk: "#8593a3", vurgu: "#6cc3ff", vurguyazi: "#06243a", cizgi: "#243040" } },
  { id: "ametist", ad: "Ametist", en: "Amethyst", desen: "new-3", desenRenk: "#b69cff", opak: 7, olcek: 1.5, aci: 45,
    r: { zemin: "#141219", yuzey: "#1b1922", yazi: "#ece9f4", soluk: "#8e88a0", vurgu: "#b69cff", vurguyazi: "#21183d", cizgi: "#2c2938" } },
  { id: "kagit", ad: "Kağıt", en: "Paper", desen: "cubes-4", desenRenk: "#1d2124", opak: 4, olcek: 1.5, aci: 0,
    r: { zemin: "#e9e8e3", yuzey: "#ffffff", yazi: "#1d2124", soluk: "#61676b", vurgu: "#0f766e", vurguyazi: "#ffffff", cizgi: "#d6d4cd" } },
];

const RENK = /^#[0-9a-f]{6}$/i;

/** Koyu renk mi (vurgu ustundeki yazi rengini secmek icin). */
export function koyuMu(h) {
  const n = parseInt(h.slice(1), 16);
  return ((n >> 16) * 299 + ((n >> 8) & 255) * 587 + (n & 255) * 114) / 1000 < 140;
}

/** Desenin CSS `background-image` degeri; desen yoksa "none". */
export function desenUrl(slug, renk, opak, olcek, aci) {
  const d = slug && DESENLER.find((x) => x.slug === slug);
  if (!d) return "none";
  const stroke = d.mode.startsWith("stroke");
  const ek = stroke ? `fill="none" stroke="${renk}" stroke-width="1"` : `fill="${renk}"`;
  const ic = d.path.split("~").map((p) => p.replace(/<path /g, `<path ${ek} `)).join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%"><defs><pattern id="a" patternUnits="userSpaceOnUse" width="${d.width}" height="${d.height}" patternTransform="scale(${olcek}) rotate(${aci})"><g opacity="${opak / 100}">${ic}</g></pattern></defs><rect width="800%" height="800%" fill="url(#a)"/></svg>`;
  return `url("data:image/svg+xml;utf8,${encodeURIComponent(svg).replace(/'/g, "%27").replace(/\(/g, "%28").replace(/\)/g, "%29")}")`;
}

function sayi(v, alt, ust, varsayilan) {
  const n = Number(v);
  return Number.isFinite(n) ? Math.min(ust, Math.max(alt, n)) : varsayilan;
}

/** `gorunum`u tam bir tema tanimina cevirir (eksik/bozuk alanlar taban temadan). */
export function temaCoz(gorunum) {
  const g = gorunum && typeof gorunum === "object" ? gorunum : {};
  const taban = HAZIR_TEMALAR.find((t) => t.id === g.hazir) ?? HAZIR_TEMALAR[0];
  if (g.mod !== "ozel") return { ...taban, r: { ...taban.r }, resim: null };
  const r = { ...taban.r };
  for (const k of ["zemin", "yuzey", "yazi", "soluk", "vurgu", "cizgi"]) {
    if (RENK.test(g.renkler?.[k] ?? "")) r[k] = g.renkler[k];
  }
  r.vurguyazi = koyuMu(r.vurgu) ? "#ffffff" : "#111111";
  const resim = g.desen === "resim" && typeof g.desen_resmi === "string" && g.desen_resmi.startsWith("data:image/")
    ? g.desen_resmi : null;
  return {
    id: "ozel", ad: "Özel", en: "Custom",
    desen: g.desen === undefined ? taban.desen : g.desen,
    desenRenk: RENK.test(g.desen_renk ?? "") ? g.desen_renk : taban.desenRenk,
    opak: sayi(g.opak, 0, 40, taban.opak),
    olcek: sayi(g.olcek, 0.5, 4, taban.olcek),
    aci: sayi(g.aci, 0, 180, taban.aci),
    r, resim,
  };
}

// Son kodlanan resim: birkac MB olabilir, ayni resim her cizimde yeniden kodlanmasin.
let sonUrl = { veri: null, css: "" };

/** Veri URL'sinden CSS `url("...")`: tirnak, parantez, ters egik cizgi ve bosluklar %-kodlanir
 *  (url() icinden kacamasin). SVG resim boylece sadece arka plan olarak cizilir, betik calismaz. */
export function cssUrl(veri) {
  if (veri !== sonUrl.veri) {
    const guvenli = veri.replace(/[\s"'()\\]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase().padStart(2, "0"));
    sonUrl = { veri, css: `url("${guvenli}")` };
  }
  return sonUrl.css;
}

let sonTema = null; // belgeye en son uygulanan tema

const ayniTema = (a, b) => ["id", "resim", "desen", "desenRenk", "opak", "olcek", "aci"].every((k) => a[k] === b[k])
  && Object.keys(a.r).every((k) => a.r[k] === b.r[k]);

/** Temayi belgeye uygular: renk degiskenleri, kaydirma cubugu/form denetimlerinin acik-koyu hali
 *  ve `#desen` katmani. Zaten uygulanmis temada bir sey yapmaz. */
export function temaUygula(gorunum) {
  const t = temaCoz(gorunum);
  if (sonTema && ayniTema(t, sonTema)) return t;
  sonTema = t;
  const s = document.documentElement.style;
  s.colorScheme = koyuMu(t.r.zemin) ? "dark" : "light";
  for (const [k, v] of Object.entries(t.r)) s.setProperty("--" + k, v);
  document.documentElement.dataset.tema = t.id;
  const desen = document.getElementById("desen");
  if (!desen) return t;
  if (t.resim) {
    desen.style.backgroundImage = cssUrl(t.resim);
    desen.style.backgroundSize = `${Math.round(t.olcek * 200)}px auto`;
    desen.style.opacity = String(t.opak / 100);
  } else {
    desen.style.backgroundImage = desenUrl(t.desen, t.desenRenk, t.opak, t.olcek, t.aci);
    desen.style.backgroundSize = "";
    desen.style.opacity = "";
  }
  return t;
}
