// egri_mat.js testleri. Sayfa sonunda "N/N TAMAM" (hepsi gecerse) yazar.

const liste = document.getElementById("liste");
const sonuc = document.getElementById("sonuc");
let gecen = 0;
let toplam = 0;

function yaz(ad, ok, ayrinti = "") {
  const li = document.createElement("li");
  li.className = ok ? "tamam" : "hata";
  li.textContent = `${ok ? "TAMAM" : "HATA"}  ${ad}${ayrinti ? "  " + ayrinti : ""}`;
  liste.append(li);
}

function esit(ad, gercek, beklenen) {
  toplam++;
  const ok = JSON.stringify(gercek) === JSON.stringify(beklenen);
  if (ok) gecen++;
  yaz(ad, ok, ok ? "" : `beklenen ${JSON.stringify(beklenen)}, gelen ${JSON.stringify(gercek)}`);
}

let m;
try {
  m = await import("../../ui/egri_mat.js");
} catch (e) {
  sonuc.className = "hata";
  sonuc.textContent = `HATA: egri_mat.js yüklenemedi (${e.message})`;
  throw e;
}
const { yapistir, komsuSinir, cToF, fToC, rpmYuzde, GeriAl, adimla, eksenAraligi, ayrilma } = m;

esit("yapistir(41.4, 1123)", yapistir(41.4, 1123), [41, 1100]);
esit("komsuSinir orta nokta", komsuSinir([[30, 550], [38, 700], [42, 1000]], 1), [31, 41]);
esit("cToF(40)", cToF(40), 104);
esit("fToC(104)", fToC(104), 40);
esit("rpmYuzde(1100, 400, 1800)", rpmYuzde(1100, 400, 1800), 50);
{
  const g = new GeriAl();
  for (let i = 0; i < 51; i++) g.ekle(i);
  const geri = [];
  for (let i = 0; i < 50; i++) geri.push(g.geri());
  const beklenen = Array.from({ length: 50 }, (_, i) => 50 - i); // en eski (0) atildi
  esit("GeriAl: 51 ekleme sonrasi 50 geri, sonra null", [geri, g.geri()], [beklenen, null]);
}
// ek durumlar
esit("yapistir yarimlari yukari yuvarlar (41.5, 1125)", yapistir(41.5, 1125), [42, 1150]);
esit("komsuSinir uclar: ilk noktada alt 0, sonda ust 110", [komsuSinir([[30, 550], [38, 700]], 0), komsuSinir([[30, 550], [38, 700]], 1)], [[0, 37], [31, 110]]);
esit("rpmYuzde sinirlari ve esit aralik", [rpmYuzde(400, 400, 1800), rpmYuzde(1800, 400, 1800), rpmYuzde(500, 500, 500)], [0, 100, 0]);

esit("adimla: kesirli °C yon tarafindaki tam sayiya gider", [adimla(41.5, 1, 1), adimla(41.5, -1, 1), adimla(41, 1, 1), adimla(41, -1, 1, 5)], [42, 41, 42, 36]);
esit("adimla: rpm 50'nin katina, Shift 5 kat", [adimla(1123, 1, 50), adimla(1123, -1, 50), adimla(1100, 1, 50, 5), adimla(1123, -1, 50, 5)], [1150, 1100, 1350, 900]);
esit("eksenAraligi: taban yeterse degismez", eksenAraligi([[20, 60]], [[[40, 600], [52, 1800]]]), [20, 60]);
esit("eksenAraligi: 60 °C'deki nokta icin pay, 0-110 siniri", [eksenAraligi([[20, 60]], [[[40, 600], [60, 1800]]]), eksenAraligi([[30, 100]], [[[3, 600], [108, 1800]]])], [[20, 70], [0, 110]]);

{
  let a = ayrilma({ x: false, y: false }, 2, -2, 3);
  const adimlar = [a];
  for (const [dx, dy] of [[1, -3], [0, 0], [-4, 1], [0, 0]]) adimlar.push((a = ayrilma(a, dx, dy, 3)));
  esit("ayrilma: esik altinda kilitli, ayrilan eksen baslangica donunce kilitlenmez", adimlar.map((d) => [d.x, d.y]),
    [[false, false], [false, true], [false, true], [true, true], [true, true]]);
}

sonuc.className = gecen === toplam ? "tamam" : "hata";
sonuc.textContent = `${gecen}/${toplam} ${gecen === toplam ? "TAMAM" : "HATA"}`;
