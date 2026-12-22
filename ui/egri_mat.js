// Saf egri yardimcilari: yapistirma, komsu sinirlari, birim donusumleri, geri al yigini.
// DOM'a dokunmaz; test/arayuz/egri_mat_test.html ile tarayicida test edilir.

/** Egri sicaklik sinirlari (cekirdek/src/egri.rs Egri::yeni ile ayni). */
export const C_ALT = 0;
export const C_UST = 110;

/** Noktayi 1 °C ve 50 rpm'e yapistirir. */
export function yapistir(c, rpm) {
  return [Math.round(c), Math.round(rpm / 50) * 50];
}

/**
 * `i`. noktanin sicaklikta gidebilecegi [alt, ust] aralik: komsulara en fazla 1 °C
 * yaklasir (ayni sicaklikta iki nokta olamaz). Uctaki noktalar egri sinirlarina (0-110) gider.
 */
export function komsuSinir(noktalar, i) {
  const alt = i > 0 ? noktalar[i - 1][0] + 1 : C_ALT;
  const ust = i < noktalar.length - 1 ? noktalar[i + 1][0] - 1 : C_UST;
  return [alt, ust];
}

/**
 * Klavye adimi: `deger` `adim`in katindaysa `kat` adim gider; degilse (ice aktarilmis 41,5 °C,
 * 1123 rpm) once yon tarafindaki ilk kata gider, kalan `kat - 1` adimi oradan sayar.
 * Ornek: adimla(41.5, +1, 1, 1) = 42, adimla(41.5, -1, 1, 1) = 41, adimla(41, +1, 1, 5) = 46.
 */
export function adimla(deger, yon, adim, kat = 1) {
  const x = deger / adim;
  const hizali = Math.abs(x - Math.round(x)) < 1e-9;
  const ilk = hizali ? Math.round(x) + yon : yon > 0 ? Math.ceil(x) : Math.floor(x);
  return (ilk + yon * (kat - 1)) * adim;
}

/**
 * Surukleme esigi, eksen basina: eksen imlec baslangictan `esik` kadar uzaklasana dek kilitlidir
 * (tiklama ya da tek yonde surukleme oteki degeri yapistirmaz). Bir kez ayrilan eksen o surukleme
 * boyunca ayrik kalir; nokta baslangic degerine geri suruklenebilir.
 */
export function ayrilma(once, dx, dy, esik) {
  return { x: once.x || Math.abs(dx) >= esik, y: once.y || Math.abs(dy) >= esik };
}

/**
 * Eksen araligi (°C): taban araliklarini ve tum noktalari kapsar, uclarda en az 5 °C pay
 * birakip 10'a yuvarlar (yaklasik 10 °C bosluk), 0-110 ile sinirlar.
 * `tabanlar`: [[alt, ust], ...], `egriler`: [[[c, rpm], ...], ...]
 */
export function eksenAraligi(tabanlar, egriler) {
  let lo = Math.min(...tabanlar.map((t) => t[0]));
  let hi = Math.max(...tabanlar.map((t) => t[1]));
  for (const e of egriler) {
    for (const [c] of e) {
      lo = Math.min(lo, Math.floor((c - 5) / 10) * 10);
      hi = Math.max(hi, Math.ceil((c + 5) / 10) * 10);
    }
  }
  return [Math.max(C_ALT, lo), Math.min(C_UST, hi)];
}

export function cToF(c) {
  return (c * 9) / 5 + 32;
}

export function fToC(f) {
  return ((f - 32) * 5) / 9;
}

/** Devrin fan araligindaki yeri: en dusuk devir %0, en yuksek %100. */
export function rpmYuzde(rpm, min, max) {
  if (max <= min) return 0;
  return ((rpm - min) / (max - min)) * 100;
}

/** Geri al yigini: en fazla 50 adim; dolunca en eskisi atilir. */
export class GeriAl {
  static SINIR = 50;

  #yigin = [];

  ekle(durum) {
    this.#yigin.push(durum);
    if (this.#yigin.length > GeriAl.SINIR) this.#yigin.shift();
  }

  /** Son eklenen durum; yigin bossa null. */
  geri() {
    return this.#yigin.pop() ?? null;
  }

  temizle() {
    this.#yigin = [];
  }

  get bos() {
    return this.#yigin.length === 0;
  }
}
