// Tauri disinda (tarayicida) acilinca sahte veri. `window.__TAURI__` yoksa uygulama.js yukler.
// Komut ve olay adlari src-tauri/src/komutlar.rs ve kabuk.rs ile ayni.
//
// URL parametreleri:
//   ?bant=KutuYok|KasaBekleniyor|GpuYok|SynapseBilgi|SynapseYonetiyor|KutuReddediyor  (virgulle birden fazla)
//   ?rpm=<n>        anlik fan devri (varsayilan 700)
//   ?bekliyor=1     uykudan yeni uyanildi, kutu henuz acilmadi
//   ?hedef=<n>      hedef devir (verilmezse rpm ile ayni; farkliysa "hedef N" gorunur)
//   ?tema=klasik|buz|ametist|kagit   hazir tema
//   ?anim=0|1       gorunum.fan_animasyonu
//   ?yuzde=1        gorunum.eksen_yuzde (egri devir ekseni %)
//   ?fan=stok|ozel-<min>-<max>   fan tipi (sinirlar; hazir profiller yine Noctua'nin)
//   ?kaynak=gpu|kasa|yuksek_olan hazir profillerin kaynagi (varsayilan yuksek_olan)
//   ?dil=tr|en      ayarlar.dil (verilmezse tarayicinin dili)
//   ?sihirbaz=1     ilk acilis sihirbazi (sihirbaz_tamam = false; Windows ile baslatma kaydi yok)
//   ?tasindi=1      sihirbazla: ayarlar 1.1'den tasindi
//   ?baslat=1       sihirbazla: 1.1'den kalan Windows ile baslatma kaydi var
//   ?gpu=nvidia     hot spot vermeyen kart (NVIDIA tuketici karti gibi)
// Disa aktarma kayit penceresi yerine konsola yazar ve true doner.
// Konsoldan: window.__TAURI__.sahteKayitHatasi = true  -> ayarlar_kaydet hata verir
//           window.__TAURI__.sahteBaslatmaHatasi = true  -> kaydeder ama baslatma kaydi yazilamaz (uyari doner)

const p = new URLSearchParams(location.search);
const BANTLAR = ["SynapseBilgi", "SynapseYonetiyor", "KasaBekleniyor", "GpuYok", "KutuYok", "KutuReddediyor"];
const bantlar = (p.get("bant") ?? "").split(",").filter((b) => BANTLAR.includes(b));
const rpm = Number(p.get("rpm") ?? 700);
const hedef = Number(p.get("hedef")) || rpm;

const egri = (v) => v.map(([c, r]) => [c, r]);
const profil = (ad, kasa, gpu) => ({
  ad, kaynak: ["gpu", "kasa"].includes(p.get("kaynak")) ? p.get("kaynak") : "yuksek_olan", gpu_sensor: "hotspot",
  kasa_egrisi: egri(kasa), gpu_egrisi: egri(gpu), bellek_egrisi: [[70, 400], [90, 1800]], hazir: true,
});

let ayarlar = {
  surum: 2,
  fan_tipi: { tip: "noctua" },
  yedek_rpm: 1000,
  gpu_adi: null,
  aktif_profil: "Dengeli",
  profiller: [
    profil("Sessiz", [[42, 500], [45, 700], [48, 1000], [51, 1400], [53, 1800]], [[60, 450], [70, 650], [78, 1000], [85, 1400], [92, 1800]]),
    profil("Dengeli", [[40, 600], [43, 800], [46, 1100], [49, 1450], [52, 1800]], [[55, 550], [65, 750], [72, 1100], [80, 1500], [88, 1800]]),
    profil("Performans", [[38, 800], [41, 1000], [44, 1300], [47, 1600], [50, 1800]], [[50, 700], [60, 1000], [68, 1300], [75, 1600], [82, 1800]]),
  ],
  isik: { acik: true, parlaklik: 60, efekt: "Sabit", ekran_kapaninca_sondur: true },
  cikis: { tur: "kutuya_birak" },
  windows_ile_baslat: p.get("sihirbaz") !== "1" || p.get("baslat") === "1",
  tepside_baslat: true,
  bildirimler: { kasa_esik: 50, gpu_esik: 95, fan_durdu: true, baglanti: true, synapse: true },
  dil: ["tr", "en"].includes(p.get("dil")) ? p.get("dil") : null,
  birim_f: false,
  gorunum: {},
  sihirbaz_tamam: p.get("sihirbaz") !== "1",
  tasindi: p.get("tasindi") === "1",
};
if (p.get("tema")) ayarlar.gorunum.hazir = p.get("tema");
if (p.get("anim") !== null) ayarlar.gorunum.fan_animasyonu = p.get("anim") === "1";
if (p.get("yuzde") === "1") ayarlar.gorunum.eksen_yuzde = true;
{
  const f = (p.get("fan") ?? "").match(/^(stok)$|^ozel-(\d+)-(\d+)$/);
  if (f?.[1]) ayarlar.fan_tipi = { tip: "stok" };
  else if (f) ayarlar.fan_tipi = { tip: "ozel", min: Number(f[2]), max: Number(f[3]) };
}

const kopya = (x) => JSON.parse(JSON.stringify(x));
const HAZIRLAR = kopya(ayarlar.profiller);
let adim = 0;

const nvidia = p.get("gpu") === "nvidia";
const GPU_ADI = nvidia ? "NVIDIA GeForce RTX 4070" : "AMD Radeon RX 9070 XT";

// cekirdek/src/egri.rs + profil.rs ile ayni dogrulama ve hata metinleri
function egriAl(o, anahtar) {
  const v = o[anahtar];
  if (v === undefined) throw `Profil dosyasında '${anahtar}' eksik`;
  if (!Array.isArray(v) || v.length < 2 || v.length > 10) throw "Bir eğri 2-10 noktadan oluşmalı";
  const n = v.map((x) => {
    if (!Array.isArray(x) || x.length !== 2 || typeof x[0] !== "number" || typeof x[1] !== "number") throw "Eğri noktası [sıcaklık, rpm] olmalı";
    if (x[0] < 0 || x[0] > 110 || x[1] < 0 || x[1] > 3000) throw "Eğri noktası izin verilen aralığın dışında";
    return [Math.round(x[0] * 10) / 10, Math.round(x[1])];
  }).sort((a, b) => a[0] - b[0]);
  if (n.some((x, i) => i > 0 && x[0] === n[i - 1][0])) throw "Aynı sıcaklıkta iki nokta olamaz";
  return n;
}
function adDogrula(ad) {
  const a = String(ad ?? "").trim();
  if ([...a].length < 1 || [...a].length > 32 || /\p{Cc}/u.test(a)) throw "Profil adı 1-32 karakter olmalı";
  return a;
}
function profilIce(json) {
  const degil = "Bu dosya bir Core X V2 Fan profili değil";
  let o;
  try { o = JSON.parse(json); } catch { throw degil; }
  if (!o || typeof o !== "object" || Array.isArray(o) || o.tip !== "CoreXV2Fan-profil") throw degil;
  if (o.surum !== 1 && o.surum !== 2) throw "Bu profil dosyasının sürümü desteklenmiyor";
  const ad = adDogrula(o.ad);
  const kasa = egriAl(o, "kasa_egrisi");
  const gpu = egriAl(o, "gpu_egrisi");
  if (o.surum === 1) return { ad, kaynak: "yuksek_olan", gpu_sensor: "hotspot", kasa_egrisi: kasa, gpu_egrisi: gpu, bellek_egrisi: [[70, 400], [90, 1800]], hazir: false };
  if (!["gpu", "kasa", "yuksek_olan"].includes(o.kaynak)) throw "Profil dosyasında 'kaynak' geçersiz";
  if (!["cekirdek", "hotspot", "bellek"].includes(o.gpu_sensor)) throw "Profil dosyasında 'gpu_sensor' geçersiz";
  return { ad, kaynak: o.kaynak, gpu_sensor: o.gpu_sensor, kasa_egrisi: kasa, gpu_egrisi: gpu, bellek_egrisi: egriAl(o, "bellek_egrisi"), hazir: false };
}

function durum() {
  adim++;
  const bekliyor = p.get("bekliyor") === "1";
  const bagli = !bekliyor && !bantlar.includes("KutuYok");
  const oyna = (x, d) => x + Math.round(Math.sin(adim / 3) * d * 10) / 10;
  return {
    bagli,
    bekliyor,
    synapse: bantlar.includes("SynapseYonetiyor") ? "Yonetiyor" : bantlar.includes("SynapseBilgi") ? "AcikKarismiyor" : "Kapali",
    kasa_c: bagli && !bantlar.includes("KasaBekleniyor") ? 40 : null,
    gpu: bantlar.includes("GpuYok") ? null : {
      ad: GPU_ADI,
      cekirdek_c: oyna(51, 0.6), hotspot_c: nvidia ? null : oyna(64, 0.8), bellek_c: nvidia ? null : 58,
      guc_w: oyna(41, 3), voltaj_v: 0.82, saat_mhz: 540, yuk_yuzde: 6,
    },
    gpu_adlari: [GPU_ADI, "AMD Radeon(TM) 880M Graphics"],
    fan_rpm: bagli ? rpm : null,
    hedef_rpm: bagli && !bantlar.includes("KutuReddediyor") ? hedef : null,
    aktif_profil: ayarlar.aktif_profil,
    bantlar: [...bantlar],
  };
}

const dinleyiciler = new Map();
// kabuk::degistir gibi: Ok(None) ya da baslatma kaydi yazilamadiysa Ok(Some(neden))
const baslatmaSonucu = () => (window.__TAURI__.sahteBaslatmaHatasi ? "Erişim engellendi. (os error 5)" : null);

const komutlar = {
  durum_al: () => durum(),
  ayarlar_al: () => kopya(ayarlar),
  // Kabuk gibi normallestirir: hazir profillerin egrileri yeniden uretilir, kaynak ve sensor kalir.
  ayarlar_kaydet: ({ ayarlar: yeni }) => {
    if (window.__TAURI__.sahteKayitHatasi) throw "Ayarlar kaydedilemedi: Sahte kayıt hatası (disk dolu)";
    for (const x of yeni.profiller) if (!x.hazir) adDogrula(x.ad);
    if (yeni.fan_tipi?.tip === "ozel" && !(yeni.fan_tipi.min < yeni.fan_tipi.max)) throw "Ayarlar geçersiz: ozel fan min >= max";
    ayarlar = kopya(yeni);
    ayarlar.profiller = ayarlar.profiller.map((x) =>
      (x.hazir ? { ...kopya(HAZIRLAR.find((h) => h.ad === x.ad) ?? x), kaynak: x.kaynak, gpu_sensor: x.gpu_sensor } : x));
    return baslatmaSonucu();
  },
  profil_sec: ({ ad }) => {
    if (!ayarlar.profiller.some((x) => x.ad === ad)) throw `Profil bulunamadı: ${ad}`;
    ayarlar.aktif_profil = ad;
    return baslatmaSonucu();
  },
  profil_disa: ({ ad }) => {
    const x = ayarlar.profiller.find((q) => q.ad === ad);
    if (!x) throw `Profil bulunamadı: ${ad}`;
    return JSON.stringify({ tip: "CoreXV2Fan-profil", surum: 2, ad: x.ad, kaynak: x.kaynak, gpu_sensor: x.gpu_sensor,
      kasa_egrisi: x.kasa_egrisi, gpu_egrisi: x.gpu_egrisi, bellek_egrisi: x.bellek_egrisi }, null, 2);
  },
  profil_disa_kaydet: ({ ad }) => {
    console.info("[sahte] profil_disa_kaydet", `${ad}.corexv2fan.json`, komutlar.profil_disa({ ad }));
    return true;
  },
  tema_disa_kaydet: ({ json }) => {
    if (JSON.parse(json)?.tip !== "CoreXV2Fan-tema") throw "Bu bir Core X V2 Fan teması değil";
    console.info("[sahte] tema_disa_kaydet", json.length, "bayt");
    window.__TAURI__.sonTema = json;
    return true;
  },
  profil_ice: ({ json }) => {
    const x = profilIce(json);
    const var_mi = (a) => ayarlar.profiller.some((q) => q.ad === a);
    if (var_mi(x.ad)) {
      for (let i = 2; ; i++) {
        const ek = ` (${i})`;
        const aday = [...x.ad].slice(0, 32 - ek.length).join("") + ek;
        if (!var_mi(aday)) { x.ad = aday; break; }
      }
    }
    ayarlar.profiller.push(x);
    return x.ad;
  },
  isik_onizle: ({ isik }) => { console.debug("[sahte] isik_onizle", isik); },
  tekrar_dene: () => { console.debug("[sahte] tekrar_dene"); },
  uygulamayi_kapat: () => { console.debug("[sahte] uygulamayi_kapat"); },
};

window.__TAURI__ = {
  core: {
    async invoke(ad, arg = {}) {
      const k = komutlar[ad];
      if (!k) throw `Bilinmeyen komut: ${ad}`;
      return k(arg);
    },
  },
  event: {
    async listen(ad, f) {
      if (!dinleyiciler.has(ad)) dinleyiciler.set(ad, new Set());
      dinleyiciler.get(ad).add(f);
      return () => dinleyiciler.get(ad).delete(f);
    },
  },
  sahte: true,
};

setInterval(() => {
  for (const f of dinleyiciler.get("durum") ?? []) f({ event: "durum", payload: durum() });
}, 1000);
