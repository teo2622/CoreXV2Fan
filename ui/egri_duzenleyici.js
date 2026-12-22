// SVG fan egrisi duzenleyicisi. Noktalar fareyle (Pointer Events) surukleniyor ve klavyeyle
// (ok 1 °C / 50 rpm, Shift ile 5 °C / 250 rpm) tasiniyor; komsu noktayi gecemez. Ctrl+Z geri alir.
// Saklanan degerler hep °C ve rpm; °F ve % sadece gosterim.
//
// Egri kurallari cekirdek/src/egri.rs ile ayni: nokta sayisi degismez (2-10), sicaklik 0-110 °C
// arasinda tam sayi ve komsulardan en az 1 °C uzak (sirali, tekrarsiz), devir fan sinirlari icinde.

import { yapistir, komsuSinir, cToF, rpmYuzde, GeriAl, adimla, eksenAraligi, ayrilma, C_ALT, C_UST } from "./egri_mat.js";
import { t as metin, dilKodu, ondalik, yuzdeYazi as yuzdeBicim } from "./dil.js";

const SVG = "http://www.w3.org/2000/svg";

// viewBox 0 0 700 190 (onayli prototiple ayni yerlesim). Fanin en dusuk devri YMIN'de;
// YMIN ile YALT arasi "en dusuk devrin alti" (tarali).
const X0 = 50, X1 = 690, YUST = 15, YMIN = 150, YALT = 170;
const TABAN = { kasa: [20, 60], gpu: [30, 100] }; // eksenin en az gosterdigi aralik (°C)
const TUS_BIRLESTIR_MS = 1000; // ayni noktada art arda tuslar tek geri alma adimi
const ESIK = 3; // surukleme bu kadar (viewBox birimi) hareketten sonra baslar; tiklama nokta oynatmaz
const ANAHTAR = { kasa: "kasa_egrisi", gpu: "gpu_egrisi" };

const sinirla = (x, a, b) => Math.min(b, Math.max(a, x));

function el(ad, oz = {}, ...cocuk) {
  const e = document.createElementNS(SVG, ad);
  for (const [k, v] of Object.entries(oz)) e.setAttribute(k, v);
  e.append(...cocuk);
  return e;
}

/** Profilin GPU sensorune gore GPU sicakligi (cekirdek/src/kontrol.rs gpu_sicakligi ile ayni sira). */
export function gpuSicakligi(g, sensor) {
  if (!g) return null;
  const s = (x) => (Number.isFinite(x) ? x : null);
  const [ck, hs, bl] = [s(g.cekirdek_c), s(g.hotspot_c), s(g.bellek_c)];
  if (sensor === "cekirdek") return ck ?? hs;
  if (sensor === "bellek") return bl ?? ck ?? hs;
  return hs ?? ck;
}

/**
 * @param {SVGSVGElement} svg  viewBox="0 0 700 190"
 * @param {object} o
 *   profil      Ayarlar.profiller[] ogesi (duzenleyici bu nesneyi yerinde degistirir)
 *   kaynak      "kasa" | "gpu" | "yuksek_olan" (gosterilen sicaklik kaynagi)
 *   on          "kasa" | "gpu": "yuksek_olan"da onde olan ve duzenlenen egri (varsayilan kasa)
 *   sinir       [en dusuk, en yuksek] rpm (FanTipi::sinirlar)
 *   birimF      eksen ve etiketler °F
 *   eksenYuzde  devir ekseni % (en dusuk devir %0, en yuksek %100)
 *   onDegisti(profil)       her degisiklikte (geri alma dahil); surukleme bitince bir kez daha
 *   onEgriSecildi(on)       arkadaki egriye tiklanip one alininca
 * @returns {{ ciz(durum), degistir(profil, secenekler?), ayarla(secenekler), mesgul(), profil }}
 */
export function egriDuzenleyici(svg, { profil, kaynak, on = "kasa", sinir, birimF = false, eksenYuzde = false, onDegisti, onEgriSecildi }) {
  const s = { profil, kaynak, on, sinir, birimF, eksenYuzde };
  const geriAl = new GeriAl();
  let surukle = null; // { i, id, k, onceki, degisti, x, y, ox, oy, ayrildi }
  let bekleyenSecenek = null; // surukleme sirasinda gelen gosterim secenekleri; bitince uygulanir
  let sonTus = null; // { i, k, t }: art arda klavye adimlarini birlestirmek icin
  let sonDurum = null;
  let yapiAnahtari = null;
  let o = null; // olcek + oge referanslari (kur() doldurur)

  svg.setAttribute("role", "group");
  svg.classList.add("egri");

  // ------------------------------------------------------------ yardimcilar

  const onEgri = () => (s.kaynak === "yuksek_olan" ? s.on : s.kaynak === "gpu" ? "gpu" : "kasa");
  const arkaEgri = () => (s.kaynak === "yuksek_olan" ? (onEgri() === "kasa" ? "gpu" : "kasa") : null);
  const noktalar = (k = onEgri()) => s.profil[ANAHTAR[k]];

  function sayi(x) {
    return Number.isInteger(x) ? String(x) : ondalik(x, 1);
  }
  function sicaklikYazi(c) {
    return s.birimF ? `${Math.round(cToF(c))} °F` : `${sayi(c)} °C`;
  }
  // Yuzde, fan sinirlari disinda kalan kayitli devirde (sinirlar daraltilmis) %0-100'e kirpilir;
  // fana da kirpilmis devir gider. Parantezdeki rpm kayitli deger.
  const yuzdeYazi = (r) => yuzdeBicim(Math.round(sinirla(rpmYuzde(r, s.sinir[0], s.sinir[1]), 0, 100)));
  function devirYazi(r) {
    return s.eksenYuzde ? `${yuzdeYazi(r)} (${r} rpm)` : `${r} rpm`;
  }

  /** Eksen: taban aralik + tum noktalar + ~10 °C pay (egri_mat eksenAraligi). Duzenleme eksenle
   *  degil 0-110 °C ile sinirli; eksen etkilesimler arasinda (surukleme ortasinda degil) buyur. */
  function xAraligi() {
    const k = [onEgri(), arkaEgri()].filter(Boolean);
    return eksenAraligi(k.map((x) => TABAN[x]), k.map((x) => noktalar(x)));
  }

  /** Eksen cizgileri icin "guzel" aralik: en fazla 7 bolme. Birim gosterilen birim. */
  function xIsaretleri(x0, x1) {
    const d = (c) => (s.birimF ? cToF(c) : c);
    const [a, b] = [d(x0), d(x1)];
    const adim = [5, 10, 20, 25, 50].find((st) => (b - a) / st <= 7) ?? 50;
    const sonuc = [];
    for (let v = Math.ceil(a / adim) * adim; v <= b + 1e-9; v += adim) sonuc.push(v);
    return { sonuc, cDen: (v) => (s.birimF ? ((v - 32) * 5) / 9 : v) };
  }

  // ------------------------------------------------------------ cizim

  /** Yerlesim degistiyse (eksen, birim, egri sayisi...) her seyi yeniden kurar; yoksa sadece konumlar.
   *  Surukleme sirasinda asla yeniden kurmaz: eksen sabit kalir, isaretci yakalamasi dusmez. */
  function ciz() {
    if (surukle) return konumla();
    const [x0, x1] = xAraligi();
    const anahtar = JSON.stringify([dilKodu(), x0, x1, s.sinir, s.birimF, s.eksenYuzde, s.kaynak, onEgri(),
      noktalar("kasa").length, noktalar("gpu").length]);
    if (anahtar !== yapiAnahtari) kur(x0, x1, anahtar);
    konumla();
  }

  function kur(x0, x1, anahtar) {
    const odak = o?.on.noktalar.findIndex((g) => g === document.activeElement) ?? -1;
    yapiAnahtari = anahtar;
    const [min, max] = s.sinir;
    const px = (c) => X0 + ((sinirla(c, x0, x1) - x0) * (X1 - X0)) / (x1 - x0 || 1);
    const py = (r) => YMIN - ((sinirla(r, min, max) - min) * (YMIN - YUST)) / (max - min || 1);
    const cDen = (x) => x0 + ((x - X0) * (x1 - x0)) / (X1 - X0);
    const rDen = (y) => min + ((YMIN - y) * (max - min)) / (YMIN - YUST);
    o = { x0, x1, px, py, cDen, rDen };
    const ogeler = [];

    // en dusuk devrin alti: tarali bant
    ogeler.push(el("defs", {}, el("pattern", { id: "egri-tarama", patternUnits: "userSpaceOnUse", width: 6, height: 6, patternTransform: "rotate(45)" },
      el("line", { x1: 0, y1: 0, x2: 0, y2: 6, stroke: "var(--cizgi)", "stroke-width": 2 }))));
    ogeler.push(el("rect", { x: X0, y: YMIN, width: X1 - X0, height: YALT - YMIN, fill: "url(#egri-tarama)", "pointer-events": "none" },
      el("title", {}, metin("egri.alt_bolge", { rpm: min }))));

    // izgara ve eksen yazilari
    const yler = [0, 1, 2, 3].map((i) => YUST + ((YMIN - YUST) * i) / 3);
    const izgara = el("g", { stroke: "var(--cizgi)", "pointer-events": "none" });
    for (const y of [...yler, YALT]) izgara.append(el("line", { x1: X0, y1: y, x2: X1, y2: y }));
    const { sonuc: isaretler, cDen: isaretC } = xIsaretleri(x0, x1);
    const xler = isaretler.map((v) => px(isaretC(v)));
    for (const x of xler) if (x > X0 + 1 && x < X1 - 1) izgara.append(el("line", { x1: x, y1: YUST, x2: x, y2: YALT }));
    ogeler.push(izgara);

    const yazi = el("g", { fill: "var(--soluk)", "font-size": 11, class: "sayi", "pointer-events": "none", "aria-hidden": "true" });
    yler.forEach((y, i) => {
      const r = max - ((max - min) * i) / 3;
      const t = s.eksenYuzde ? yuzdeBicim(Math.round(rpmYuzde(r, min, max))) : String(Math.round(r / 10) * 10);
      yazi.append(el("text", { x: X0 - 6, y: y + 4, "text-anchor": "end" }, t));
    });
    const birim = s.birimF ? " °F" : " °C";
    isaretler.forEach((v, i) => {
      const x = xler[i];
      const yer = x <= X0 + 12 ? "start" : x >= X1 - 12 ? "end" : "middle";
      yazi.append(el("text", { x, y: YALT + 16, "text-anchor": yer }, Math.round(v) + (i === 0 ? birim : "")));
    });
    ogeler.push(yazi);

    // arkadaki egri (yuksek olan): soluk, tiklayinca one gelir
    const arka = arkaEgri();
    o.arka = null;
    if (arka) {
      const cizgi = el("polyline", { fill: "none", stroke: "var(--soluk)", "stroke-width": 2, "stroke-opacity": ".7", "stroke-dasharray": "6 4" });
      const tutamak = el("polyline", { fill: "none", stroke: "transparent", "stroke-width": 14, class: "arkaegri" },
        el("title", {}, metin(arka === "gpu" ? "egri.one_al_gpu" : "egri.one_al_kasa")));
      tutamak.addEventListener("click", () => egriSec(arka));
      const ng = el("g", { fill: "var(--soluk)", "pointer-events": "none" });
      const daireler = noktalar(arka).map(() => ng.appendChild(el("circle", { r: 3.5 })));
      ogeler.push(el("g", { "aria-hidden": "true" }, cizgi, tutamak, ng));
      o.arka = { k: arka, cizgi, tutamak, daireler };
    }

    // ondeki egri: duzenlenebilir
    const onK = onEgri();
    const cizgi = el("polyline", { fill: "none", stroke: "var(--vurgu)", "stroke-width": 2.5, "pointer-events": "none" });
    const ng = el("g", {});
    const n = noktalar(onK).length;
    const noktaG = noktalar(onK).map((_, i) => {
      const g = el("g", {
        class: "nokta", tabindex: 0, role: "slider",
        "aria-label": metin("egri.nokta", { egri: metin(onK === "gpu" ? "egri.gpu" : "egri.kasa"), i: i + 1, n }),
        "aria-valuemin": min, "aria-valuemax": max,
      },
      el("circle", { r: 13, fill: "transparent" }),
      el("circle", { r: 6, fill: "var(--vurgu)", class: "gor" }));
      noktaOlaylari(g, i);
      return ng.appendChild(g);
    });
    ogeler.push(cizgi, ng);
    o.on = { k: onK, cizgi, noktalar: noktaG };

    // canli isaret ve ipucu en ustte, tiklamayi engellemez. Ogeler bir kez kurulur,
    // isaretCiz sadece niteliklerini gunceller.
    const isaretHat = [el("line", { x1: X0 }), el("line", { y2: YALT })];
    const isaretElmas = [el("rect", { x: X0 - 5, width: 10, height: 10 }), el("rect", { y: YALT - 5, width: 10, height: 10 })];
    const isaretNokta = el("circle", { r: 4.5, fill: "var(--yazi)" });
    o.isaret = el("g", { "pointer-events": "none", visibility: "hidden" },
      el("g", { stroke: "var(--yazi)", "stroke-opacity": ".55", "stroke-dasharray": "5 4", "stroke-width": 1.3 }, ...isaretHat),
      el("g", { fill: "var(--yazi)", "fill-opacity": ".7" }, ...isaretElmas),
      isaretNokta);
    o.isaretOge = { hat: isaretHat, elmas: isaretElmas, nokta: isaretNokta };
    o.ipucu = el("text", { class: "sayi ipucu", "font-size": 12, fill: "var(--yazi)", stroke: "var(--yuzey)", "stroke-width": 4,
      "paint-order": "stroke", "text-anchor": "middle", "pointer-events": "none", visibility: "hidden", "aria-hidden": "true" });
    ogeler.push(o.isaret, o.ipucu);

    svg.replaceChildren(...ogeler);
    if (odak >= 0 && noktaG[odak]) noktaG[odak].focus({ preventScroll: true });
  }

  const cizgiNoktalari = (n) =>
    [[o.x0, n[0][1]], ...n, [o.x1, n.at(-1)[1]]].map(([c, r]) => `${o.px(c)},${o.py(r)}`).join(" ");

  function konumla() {
    const n = noktalar(o.on.k);
    o.on.cizgi.setAttribute("points", cizgiNoktalari(n));
    o.on.noktalar.forEach((g, i) => {
      const [c, r] = n[i];
      g.setAttribute("transform", `translate(${o.px(c)} ${o.py(r)})`);
      g.setAttribute("aria-valuenow", sinirla(r, s.sinir[0], s.sinir[1]));
      g.setAttribute("aria-valuetext", `${sicaklikYazi(c)}, ${devirYazi(r)}`);
    });
    if (o.arka) {
      const a = noktalar(o.arka.k);
      const p = cizgiNoktalari(a);
      o.arka.cizgi.setAttribute("points", p);
      o.arka.tutamak.setAttribute("points", p);
      o.arka.daireler.forEach((d, i) => {
        d.setAttribute("cx", o.px(a[i][0]));
        d.setAttribute("cy", o.py(a[i][1]));
      });
    }
    ipucuCiz();
    isaretCiz();
  }

  let ipucuNokta = null; // ipucunun gosterdigi nokta (hover/odak/surukleme)

  function ipucuCiz() {
    const i = surukle?.i ?? ipucuNokta;
    if (i == null || !noktalar(o.on.k)[i]) {
      o.ipucu.setAttribute("visibility", "hidden");
      return;
    }
    const [c, r] = noktalar(o.on.k)[i];
    const x = sinirla(o.px(c), X0 + 45, X1 - 45);
    const y = o.py(r) - 14 < 12 ? o.py(r) + 24 : o.py(r) - 14;
    o.ipucu.setAttribute("x", x);
    o.ipucu.setAttribute("y", y);
    o.ipucu.textContent = `${sicaklikYazi(c)} · ${s.eksenYuzde ? yuzdeYazi(r) : `${r} rpm`}`;
    o.ipucu.setAttribute("visibility", "visible");
  }

  // canli isaret: iki eksene kesik cizgi + eksende elmas (prototip)
  function isaretCiz() {
    const d = sonDurum;
    const k = o.on.k;
    const t = k === "gpu" ? gpuSicakligi(d?.gpu, s.profil.gpu_sensor) : d?.kasa_c;
    let etiket = metin("egri.etiket", { ad: metin(k === "gpu" ? "egri.ad_gpu" : "egri.ad_kasa") });
    if (t == null || d?.fan_rpm == null) {
      o.isaret.setAttribute("visibility", "hidden");
    } else {
      const x = o.px(t), y = o.py(d.fan_rpm);
      const { hat: [yatay, dikey], elmas: [solE, altE], nokta } = o.isaretOge;
      const oz = (e, v) => { for (const [k, d] of Object.entries(v)) e.setAttribute(k, d); };
      oz(yatay, { y1: y, x2: x, y2: y });
      oz(dikey, { x1: x, y1: y, x2: x });
      oz(solE, { y: y - 5, transform: `rotate(45 ${X0} ${y})` });
      oz(altE, { x: x - 5, transform: `rotate(45 ${x} ${YALT})` });
      oz(nokta, { cx: x, cy: y });
      o.isaret.setAttribute("visibility", "visible");
      etiket = metin("egri.etiket_canli", { ad: metin(k === "gpu" ? "egri.ad_gpu" : "egri.ad_kasa"), c: sicaklikYazi(Math.round(t)), rpm: d.fan_rpm });
    }
    if (svg.getAttribute("aria-label") !== etiket) svg.setAttribute("aria-label", etiket);
  }

  // ------------------------------------------------------------ duzenleme

  const kopya = (n) => n.map(([c, r]) => [c, r]);

  /**
   * `i`. noktayi (c, r)'ye tasir; degisen eksen sinirlanir: sicaklik komsulara ±1 °C ve 0-110 °C
   * (egri.rs; gorunen eksen degil), devir fan sinirlari. Degismeyen eksen oldugu gibi kalir
   * (sinirlar daralinca kayitli devirler korunur). Sinir disindaki kayitli devir sadece sinira
   * dogru (tek adimda sinira) gider, ters yone gitmez. Bir sey degistiyse true.
   */
  function tasi(i, c, r) {
    const n = noktalar(o.on.k);
    const [c0, r0] = n[i];
    const [min, max] = s.sinir;
    if (c !== c0) {
      const [alt, ust] = komsuSinir(n, i);
      const a = Math.ceil(Math.max(alt, C_ALT));
      const b = Math.floor(Math.min(ust, C_UST));
      c = a <= b ? sinirla(c, a, b) : c0;
    }
    if (r !== r0) {
      if (r0 > max) r = r < r0 ? max : r0;
      else if (r0 < min) r = r > r0 ? min : r0;
      else r = sinirla(r, min, max);
    }
    if (c === c0 && r === r0) return false;
    n[i] = [c, r];
    ciz(); // surukleme disinda eksen yeni noktayi kapsayacak sekilde buyuyebilir
    return true;
  }

  function degisti() {
    onDegisti?.(s.profil);
  }

  function noktaOlaylari(g, i) {
    g.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || surukle) return;
      e.preventDefault();
      g.focus({ preventScroll: true });
      g.setPointerCapture(e.pointerId);
      const m = svg.getScreenCTM();
      const p = m ? new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse()) : { x: 0, y: 0 };
      const [c0, r0] = noktalar(o.on.k)[i];
      // imlec ile nokta merkezi arasindaki fark korunur: nokta imlecin altina sicramaz
      surukle = { i, id: e.pointerId, k: o.on.k, onceki: kopya(noktalar(o.on.k)), degisti: false,
        x: p.x, y: p.y, ox: p.x - o.px(c0), oy: p.y - o.py(r0), ayrildi: { x: false, y: false } };
      ipucuCiz();
    });
    g.addEventListener("pointermove", (e) => {
      if (!surukle || e.pointerId !== surukle.id) return;
      const m = svg.getScreenCTM();
      if (!m) return;
      const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
      // imlec bir eksende esigi hic asmadiysa o eksen (kesirli/sinir disi kayitli deger) korunur
      const ayrildi = surukle.ayrildi = ayrilma(surukle.ayrildi, p.x - surukle.x, p.y - surukle.y, ESIK);
      const [c0, r0] = noktalar(o.on.k)[i];
      const [yc, yr] = yapistir(o.cDen(p.x - surukle.ox), o.rDen(p.y - surukle.oy));
      const c = ayrildi.x ? yc : c0;
      const r = ayrildi.y ? yr : r0;
      if (!tasi(i, c, r)) return;
      sonTus = null;
      surukle.degisti = true;
      degisti();
    });
    const bitir = (e) => {
      if (!surukle || e.pointerId !== surukle.id) return;
      const { degisti: oldu, k, onceki } = surukle;
      // bir surukleme = bir geri alma adimi; baslangica donduyse geri alinacak bir sey yok
      if (oldu && JSON.stringify(onceki) !== JSON.stringify(noktalar(k))) geriAl.ekle({ anahtar: ANAHTAR[k], noktalar: onceki });
      surukle = null;
      if (bekleyenSecenek) Object.assign(s, bekleyenSecenek);
      bekleyenSecenek = null;
      if (g.hasPointerCapture(e.pointerId)) g.releasePointerCapture(e.pointerId);
      ciz(); // eksen artik noktalari kapsayacak sekilde buyuyebilir
      if (oldu) degisti(); // surukleme bitti: mesgul() artik false, cagiran kaydedebilir
    };
    g.addEventListener("pointerup", bitir);
    g.addEventListener("pointercancel", bitir);
    g.addEventListener("lostpointercapture", bitir);
    g.addEventListener("pointerenter", () => { ipucuNokta = i; ipucuCiz(); });
    g.addEventListener("pointerleave", () => { if (ipucuNokta === i && document.activeElement !== g) { ipucuNokta = null; ipucuCiz(); } });
    g.addEventListener("focus", () => { ipucuNokta = i; ipucuCiz(); });
    g.addEventListener("blur", () => { if (ipucuNokta === i) { ipucuNokta = null; ipucuCiz(); } });
    g.addEventListener("keydown", (e) => {
      const kat = e.shiftKey ? 5 : 1;
      const yon = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
      if (!yon || e.ctrlKey || e.altKey || e.metaKey || surukle) return;
      e.preventDefault();
      const [c0, r0] = noktalar(o.on.k)[i];
      // sadece degisen eksen adimlanir; kesirli deger once yon tarafindaki ilk tam adima gider
      const c = yon[0] ? adimla(c0, yon[0], 1, kat) : c0;
      const r = yon[1] ? adimla(r0, yon[1], 50, kat) : r0;
      const k = o.on.k;
      const onceki = kopya(noktalar(k));
      if (!tasi(i, c, r)) return;
      const simdi = performance.now();
      const birlestir = sonTus && sonTus.i === i && sonTus.k === k && simdi - sonTus.t < TUS_BIRLESTIR_MS;
      if (!birlestir) geriAl.ekle({ anahtar: ANAHTAR[k], noktalar: onceki });
      sonTus = { i, k, t: simdi };
      degisti();
    });
  }

  function geriAlUygula() {
    const d = geriAl.geri();
    if (!d) return false;
    sonTus = null;
    s.profil[d.anahtar] = d.noktalar;
    // arkadaki egride yapilmis bir degisiklik geri aliniyorsa o egri one gelir (gorunsun)
    const k = d.anahtar === ANAHTAR.gpu ? "gpu" : "kasa";
    const oneAl = s.kaynak === "yuksek_olan" && k !== onEgri();
    if (oneAl) s.on = k;
    ciz();
    if (oneAl) onEgriSecildi?.(k);
    degisti();
    return true;
  }

  function egriSec(k) {
    if (s.kaynak !== "yuksek_olan" || s.on === k) return;
    s.on = k;
    ciz();
    onEgriSecildi?.(k);
  }

  // Ctrl+Z: egri gorunurken ve odak bir metin alaninda degilken (oradaki yerel geri almayi bozmaz)
  document.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== "z") return;
    const hedef = e.target;
    if (hedef instanceof HTMLElement && (hedef.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(hedef.tagName))) return;
    if (!svg.isConnected || svg.getClientRects().length === 0 || svg.closest("[inert]") || surukle) return;
    if (geriAlUygula()) e.preventDefault();
  });

  ciz();

  return {
    /** Canli isareti (DurumOzeti) gunceller. */
    ciz(durum) {
      sonDurum = durum ?? null;
      isaretCiz();
    },
    /** Yeni profil verisi (kayittan sonra yeniden okunan ya da baska profil). Baska bir
     *  profile gecilince geri alma yigini bosaltilir. */
    degistir(yeni, secenekler = {}) {
      if (yeni?.ad !== s.profil?.ad) {
        geriAl.temizle();
        sonTus = null;
      }
      surukle = null; // veri disaridan degisti: suren surukleme (cagiran mesgul() ile onler) birakilir
      s.profil = yeni;
      Object.assign(s, bekleyenSecenek, secenekler);
      bekleyenSecenek = null;
      ciz();
    },
    /** Sadece gosterim secenekleri (kaynak, on, sinir, birimF, eksenYuzde); surukleme
     *  sirasinda bekletilir. */
    ayarla(secenekler) {
      if (surukle) {
        bekleyenSecenek = { ...bekleyenSecenek, ...secenekler };
        return;
      }
      Object.assign(s, secenekler);
      ciz();
    },
    /** Surukleme suruyor mu (bu sirada disaridan veri yazilmamali). */
    mesgul: () => surukle !== null,
    get profil() {
      return s.profil;
    },
  };
}
