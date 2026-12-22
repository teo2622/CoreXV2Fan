"""tasarim/desenler.json -> tasarim/tema_onizleme.html
Hazir temalar + Ozel gorunum ayarlari icin tiklanabilir prototip (tek dosya).
Kullanim: py tasarim\\tema_onizleme_uret.py"""
import json
import os

KOK = os.path.dirname(os.path.abspath(__file__))
desenler = json.load(open(os.path.join(KOK, "desenler.json"), encoding="utf-8"))["desenler"]

HTML = r"""<!DOCTYPE html>
<html lang="tr"><head><meta charset="utf-8"><title>Core X V2 - görünüm prototipi</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link href="https://fonts.googleapis.com/css2?family=Saira:wdth,wght@87.5..112.5,400..600&display=swap" rel="stylesheet">
<style>
:root{--baslikfont:Saira,"Segoe UI Variable","Segoe UI",system-ui,sans-serif;--zemin:#232326;--yuzey:#18181a;--yuzey2:#2c2c30;--yazi:#ececec;--soluk:#9b9ba1;--vurgu:#4fd15a;--vurguyazi:#0b2a0f;--cizgi:#36363b;--uyari:#e8b339}
*{box-sizing:border-box}
body{margin:0;background:#0e0e10;color:#ddd;font:14px "Segoe UI Variable","Segoe UI",system-ui,sans-serif;display:flex;gap:20px;padding:20px;align-items:flex-start;min-width:1180px}
.sayi,.baslik{font-family:var(--baslikfont);font-variant-numeric:tabular-nums}
button{font:inherit;color:inherit;background:none;border:0;cursor:pointer;padding:0}
:focus-visible{outline:2px solid var(--vurgu);outline-offset:2px}
.panel :focus-visible{outline-color:#fff}
.dugme{border:1px solid var(--cizgi);border-radius:6px;padding:4px 10px;font-size:13px;color:var(--yazi)}
.dugme:hover{background:color-mix(in srgb,var(--yazi) 8%,transparent)}
.olcum.ana b{font-size:20px}
.olcum.ikincil b{font-size:14px;color:var(--soluk)}
.olcum.ikincil .cubuk{height:2px}
.etiket{font-style:normal;font-size:11px;padding:0 5px;border-radius:4px;background:color-mix(in srgb,var(--uyari) 30%,transparent);color:var(--yazi);margin-left:4px}
.kutudugme{display:flex;flex-direction:column;align-items:center;gap:4px;border-radius:8px;padding:4px 10px}
.kutudugme small{font-size:12px;color:var(--soluk)}
.ustsahne{display:flex;align-items:center;gap:28px}
.fankutu{width:86px;height:86px;display:grid;place-items:center}
.pervane{width:86px;height:86px;animation:don var(--donus,1.5s) linear infinite}
@keyframes don{to{transform:rotate(360deg)}}
.animsiz .pervane{animation:none}
@media (prefers-reduced-motion: reduce){.pervane{animation:none}}
.nokta{cursor:grab}.nokta:focus-visible{outline:none;stroke:var(--yazi);stroke-width:3}
/* uygulama penceresi */
.pencere{width:760px;height:600px;border-radius:10px;overflow:hidden;background:var(--zemin);color:var(--yazi);display:flex;flex-direction:column;border:1px solid #000;position:relative}
.desen{position:absolute;inset:0;pointer-events:none}
.ust{position:relative;display:flex;align-items:center;gap:14px;padding:0 16px;height:46px;background:var(--yuzey)}
.ust .ad{font-family:var(--baslikfont);font-weight:600;font-stretch:112%;letter-spacing:.02em}
.durum{font-size:12px;color:var(--soluk);display:flex;align-items:center;gap:6px}
.durum i{width:8px;height:8px;border-radius:50%;background:var(--vurgu)}
.sekmeler{display:flex;gap:4px;margin-left:auto;margin-right:auto}
.sekme{padding:6px 16px;border-radius:999px;color:var(--soluk);cursor:pointer}
.sekme.secili{background:var(--vurgu);color:var(--vurguyazi)}
.simge{width:30px;height:30px;border-radius:6px;display:grid;place-items:center;color:var(--soluk)}
.serit{position:relative;display:flex;justify-content:center;background:color-mix(in srgb,var(--yuzey) 85%,transparent);border-bottom:1px solid var(--cizgi);padding:10px 0}
.grup{display:flex;gap:18px;padding:0 18px;border-right:1px solid var(--cizgi)}.grup:last-child{border:0}
.olcum{text-align:center;min-width:56px}.olcum small{display:block;color:var(--soluk);font-size:12px}
.olcum b{font-weight:500;font-size:17px}
.olcum .cubuk{height:3px;border-radius:2px;background:var(--cizgi);margin-top:5px;overflow:hidden}.olcum .cubuk i{display:block;height:100%;background:var(--vurgu)}
.sahne{position:relative;flex:1;display:flex;flex-direction:column;align-items:center;padding:14px 16px 16px;gap:12px}
.kutu{height:120px}
.kart{width:100%;background:var(--yuzey);border-radius:10px;padding:12px 14px;border:1px solid var(--cizgi)}
.kart h3{margin:0;font-family:var(--baslikfont);font-weight:500;font-size:15px;color:var(--vurgu)}
.satir{display:flex;align-items:center;gap:10px}
.segment{display:flex;border:1px solid var(--cizgi);border-radius:999px;padding:2px;font-size:13px}
.segment button{padding:3px 12px;border-radius:999px;color:var(--soluk)}.segment .secili{background:var(--vurgu);color:var(--vurguyazi)}
/* ayar paneli */
.panel{width:380px;background:#1b1b1e;border-radius:10px;padding:16px 18px;border:1px solid #2a2a2e}
.panel h2{font-family:var(--baslikfont);font-weight:500;font-size:18px;margin:0 0 4px}
.panel h4{font-weight:500;font-size:13px;color:#aaa;margin:16px 0 8px}
.mod{display:flex;border:1px solid #333;border-radius:8px;padding:3px;margin:10px 0}
.mod button{flex:1;background:none;border:0;color:#aaa;padding:6px;border-radius:6px;font:inherit;cursor:pointer}
.mod button.secili{background:#2e2e33;color:#fff}
.hazirlar{display:grid;grid-template-columns:1fr 1fr;gap:10px}
.hazir{border:2px solid transparent;border-radius:8px;overflow:hidden;cursor:pointer;background:#111;text-align:left;padding:0;font:inherit;color:#ddd}
.hazir.secili{border-color:#fff}
.hazir .on{height:62px;position:relative}
.hazir .ad{padding:6px 8px;font-size:13px;display:flex;justify-content:space-between}
.hazir .ad small{color:#888}
.alan{display:grid;grid-template-columns:110px 1fr 44px;gap:8px;align-items:center;margin:6px 0;font-size:13px;color:#ccc}
.alan input[type=range]{width:100%}
.renkler{display:grid;grid-template-columns:repeat(5,1fr);gap:6px}
.renkler label{font-size:11px;color:#999;display:flex;flex-direction:column;gap:3px;align-items:center}
input[type=color]{width:42px;height:28px;border:1px solid #444;border-radius:6px;background:none;padding:1px;cursor:pointer}
.desenler{display:grid;grid-template-columns:repeat(5,1fr);gap:6px}
.dk{height:44px;border-radius:6px;border:2px solid transparent;cursor:pointer;background:#222}
.dk.secili{border-color:#fff}
.dk.yok{display:grid;place-items:center;color:#888;font-size:11px}
.dugmeler{display:flex;gap:8px;margin-top:14px;flex-wrap:wrap}
.dugmeler button{background:#2a2a2e;border:1px solid #3a3a3f;color:#ddd;border-radius:6px;padding:6px 10px;font:inherit;font-size:13px;cursor:pointer}
.gizli{display:none!important}
/* durum seridi */
.bant{position:relative;display:flex;align-items:center;gap:10px;padding:8px 16px;font-size:13px;background:color-mix(in srgb,var(--uyari) 16%,var(--yuzey));border-bottom:1px solid color-mix(in srgb,var(--uyari) 45%,transparent)}
.bant.bilgi{background:var(--yuzey);border-bottom-color:var(--cizgi);color:var(--soluk)}
.bant.hata{background:color-mix(in srgb,#e5484d 18%,var(--yuzey));border-bottom-color:color-mix(in srgb,#e5484d 50%,transparent)}
.bant b{font-weight:600}.bant span{flex:1}
.bant .dugme{white-space:nowrap}
.hedef{display:block;font-size:11px;color:var(--soluk);margin-top:1px}
/* isik karti */
.isikizgara{display:grid;grid-template-columns:150px 1fr 56px;gap:12px 14px;align-items:center;font-size:14px;margin-top:12px}
.isikizgara input[type=range]{width:100%;accent-color:var(--vurgu)}
.isikizgara .segment{justify-self:start}
.kucuknot{font-size:12px;color:var(--soluk);line-height:1.5;margin:14px 0 0}
.onay{display:flex;align-items:center;gap:8px}
.onay input{accent-color:var(--vurgu);width:16px;height:16px}
/* katman (ayarlar, sihirbaz) */
.katman{position:absolute;inset:0;background:rgb(0 0 0 / .55);display:grid;place-items:center;z-index:5}
.diyalog{background:var(--yuzey);border:1px solid var(--cizgi);border-radius:12px;color:var(--yazi);box-shadow:0 20px 50px rgb(0 0 0 / .5)}
.ayarlar{width:700px;height:520px;display:grid;grid-template-columns:170px 1fr;overflow:hidden}
.ayarnav{background:var(--zemin);padding:14px 8px;display:flex;flex-direction:column;gap:2px;border-right:1px solid var(--cizgi)}
.ayarnav h2{font-family:var(--baslikfont);font-weight:500;font-size:17px;margin:2px 10px 10px}
.ayarnav button{text-align:left;padding:7px 10px;border-radius:6px;color:var(--soluk);font-size:14px}
.ayarnav button[aria-current=true]{background:var(--yuzey);color:var(--yazi);box-shadow:inset 3px 0 0 var(--vurgu)}
.ayaric{padding:18px 22px;overflow:auto;position:relative}
.ayaric h3{font-family:var(--baslikfont);font-weight:500;font-size:17px;margin:0 0 4px}
.ayaric .acik{color:var(--soluk);font-size:13px;margin:0 0 14px}
.ayaric fieldset{border:0;padding:0;margin:0 0 16px}
.ayaric legend{font-size:13px;color:var(--soluk);margin-bottom:8px;padding:0}
.secenek{display:flex;gap:10px;align-items:flex-start;padding:8px 10px;border:1px solid var(--cizgi);border-radius:8px;margin-bottom:6px;cursor:pointer}
.secenek input{accent-color:var(--vurgu);margin-top:3px}
.secenek small{display:block;color:var(--soluk);font-size:12px}
.secenek:has(input:checked){border-color:var(--vurgu)}
.satiralan{display:flex;align-items:center;gap:10px;margin:8px 0;font-size:14px}
.satiralan label{min-width:150px}
.sayigir{width:84px;background:var(--zemin);border:1px solid var(--cizgi);color:var(--yazi);border-radius:6px;padding:5px 8px;font:inherit;font-variant-numeric:tabular-nums}
select.sayigir{width:auto}
.kapat{position:absolute;top:12px;right:12px;width:30px;height:30px;border-radius:6px;color:var(--soluk);font-size:18px}
.sensorler{width:100%;border-collapse:collapse;font-size:14px;margin-bottom:12px}
.sensorler td{padding:7px 4px;border-bottom:1px solid var(--cizgi)}.sensorler td:last-child{text-align:right}
/* sihirbaz */
.sihirbaz{width:460px;padding:22px 24px}
.adimlar{display:flex;gap:6px;margin-bottom:16px}.adimlar i{flex:1;height:3px;border-radius:2px;background:var(--cizgi)}.adimlar i.tamam{background:var(--vurgu)}
.sihirbaz h3{font-family:var(--baslikfont);font-weight:500;font-size:19px;margin:0 0 6px}
.sihirbaz p{color:var(--soluk);font-size:14px;line-height:1.5;margin:0 0 14px}
.sihaltbar{display:flex;justify-content:space-between;margin-top:18px}
.birincil{background:var(--vurgu);color:var(--vurguyazi);border-radius:6px;padding:7px 16px;font-weight:600;font-size:14px}
.uyarikutu{border:1px solid color-mix(in srgb,var(--uyari) 50%,transparent);background:color-mix(in srgb,var(--uyari) 12%,transparent);border-radius:8px;padding:10px 12px;font-size:13px;line-height:1.5;margin-bottom:12px}
.panel select{background:#111;color:#ddd;border:1px solid #333;border-radius:6px;padding:5px;font:inherit;font-size:13px;width:100%}
.not{font-size:12px;color:#777;margin-top:12px;line-height:1.5}
@media (prefers-reduced-motion: reduce){.nefes{animation:none!important}}
@keyframes nefes{50%{opacity:.25}}
</style></head><body>

<div class="pencere" id="pencere">
 <div class="desen" id="desen"></div>
 <div class="ust">
  <span class="ad">Core X V2</span>
  <span class="durum"><i></i>Bağlı · Synapse kapalı</span>
  <div class="sekmeler" role="tablist"><button class="sekme secili" role="tab" aria-selected="true">Fan</button><button class="sekme" role="tab" aria-selected="false">Işık</button></div>
  <button class="simge" id="ayarac" aria-label="Ayarlar">⚙</button>
 </div>
 <div class="bant gizli" id="bant" role="status"></div>
 <div class="serit">
  <div class="grup"><div class="olcum ana"><small>Kasa</small><b class="sayi">40 °C</b><div class="cubuk"><i style="width:40%"></i></div></div></div>
  <div class="grup">
   <div class="olcum ana"><small>GPU<em class="etiket">ılık</em></small><b class="sayi">51 °C</b><div class="cubuk"><i style="width:48%;background:var(--uyari)"></i></div></div>
   <div class="olcum ikincil"><small>Voltaj</small><b class="sayi">0,82 V</b><div class="cubuk"><i style="width:30%"></i></div></div>
   <div class="olcum ikincil"><small>Güç</small><b class="sayi">41 W</b><div class="cubuk"><i style="width:14%"></i></div></div>
   <div class="olcum ikincil"><small>Yük</small><b class="sayi">%6</b><div class="cubuk"><i style="width:6%"></i></div></div>
   <div class="olcum ikincil"><small>Saat</small><b class="sayi">540 MHz</b><div class="cubuk"><i style="width:18%"></i></div></div>
  </div>
  <div class="grup"><div class="olcum ana"><small>Fan</small><b class="sayi" id="fanrpm">700 rpm</b><small class="hedef gizli" id="fanhedef">hedef 1500</small><div class="cubuk"><i style="width:39%"></i></div></div></div>
 </div>
 <div class="sahne">
  <div class="ustsahne">
  <button class="kutudugme" id="kutudugme" aria-label="Işık ayarlarını aç. Logo yüzde 60, sabit">
  <svg class="kutu" viewBox="0 0 120 150" aria-hidden="true">
   <rect x="8" y="4" width="104" height="138" rx="5" fill="var(--yuzey)" stroke="var(--cizgi)" stroke-width="1.5"/>
   <rect x="24" y="142" width="72" height="4" rx="1" fill="var(--yuzey)"/>
   <g class="nefes" id="logo" opacity=".6"><circle cx="60" cy="70" r="11" fill="none" stroke="var(--vurgu)" stroke-width="3"/><circle cx="60" cy="70" r="3" fill="var(--vurgu)"/></g>
  </svg>
  <small id="logodurum">Logo %60 · sabit</small>
  </button>
  <div class="fankutu" aria-hidden="true">
   <svg class="pervane" id="pervane" viewBox="-10 -10 20 20"><circle r="9.6" fill="none" stroke="var(--cizgi)" stroke-width=".8"/><g fill="var(--soluk)">
    <path d="M0-1.8C-.6-5.5-3.6-8.4-7-7.2-4.4-5.8-2.8-3.9-1.6-.9Z"/><path d="M0-1.8C-.6-5.5-3.6-8.4-7-7.2-4.4-5.8-2.8-3.9-1.6-.9Z" transform="rotate(51.4)"/><path d="M0-1.8C-.6-5.5-3.6-8.4-7-7.2-4.4-5.8-2.8-3.9-1.6-.9Z" transform="rotate(102.8)"/><path d="M0-1.8C-.6-5.5-3.6-8.4-7-7.2-4.4-5.8-2.8-3.9-1.6-.9Z" transform="rotate(154.3)"/><path d="M0-1.8C-.6-5.5-3.6-8.4-7-7.2-4.4-5.8-2.8-3.9-1.6-.9Z" transform="rotate(205.7)"/><path d="M0-1.8C-.6-5.5-3.6-8.4-7-7.2-4.4-5.8-2.8-3.9-1.6-.9Z" transform="rotate(257.1)"/><path d="M0-1.8C-.6-5.5-3.6-8.4-7-7.2-4.4-5.8-2.8-3.9-1.6-.9Z" transform="rotate(308.5)"/><circle r="2.2" fill="var(--yuzey)" stroke="var(--soluk)" stroke-width=".6"/></g></svg>
  </div>
  </div>
  <div class="kart gizli" id="v-isik" role="tabpanel" aria-label="Işık">
   <h3>Logo ışığı</h3>
   <div class="isikizgara">
    <label for="parlak">Parlaklık</label><input type="range" id="parlak" min="0" max="100" step="5" value="60"><span class="sayi" id="parlak-d">%60</span>
    <span id="efekt-ad">Efekt</span><div class="segment" role="radiogroup" aria-labelledby="efekt-ad" id="efekt"><button role="radio" aria-checked="true" class="secili" data-e="sabit">Sabit</button><button role="radio" aria-checked="false" data-e="nefes">Nefes</button></div><span></span>
    <span>Ekran kapanınca</span><label class="onay"><input type="checkbox" checked> Işığı söndür, ekran açılınca geri yak</label><span></span>
   </div>
   <p class="kucuknot">Kutu ışığın şu anki durumunu bildirmiyor. Bu yüzden uygulama açılınca, uyanınca ve Synapse açıldıktan 10 sn sonra buradaki ayarı kutuya yeniden gönderir. Işığı kapatmak için parlaklığı %0'a çek.</p>
  </div>
  <div class="kart" id="v-fan" role="tabpanel" aria-label="Fan">
   <div class="satir" style="margin-bottom:10px"><div class="segment" role="radiogroup" aria-label="Profil"><button role="radio" aria-checked="false">Sessiz</button><button role="radio" aria-checked="true" class="secili">Dengeli</button><button role="radio" aria-checked="false">Performans</button></div>
    <button class="dugme">+ Yeni profil</button><span style="flex:1"></span><button class="dugme">İçe aktar</button><button class="dugme">Dışa aktar</button></div>
   <div class="satir" style="margin-bottom:6px"><h3>Fan eğrisi</h3><span style="flex:1"></span>
    <div class="segment" role="radiogroup" aria-label="Sıcaklık kaynağı" id="kaynak"><button role="radio" aria-checked="false" data-k="gpu">GPU</button><button role="radio" aria-checked="true" class="secili" data-k="kasa">Kasa</button><button role="radio" aria-checked="false" data-k="yuksek">Yüksek olan</button></div>
    <select class="sayigir gizli" id="gpusensor" aria-label="GPU sensörü"><option>Hot spot</option><option>Çekirdek</option><option>Bellek</option></select>
    <div class="segment" role="radiogroup" aria-label="Birim"><button role="radio" aria-checked="true" class="secili">°C</button><button role="radio" aria-checked="false">°F</button></div></div>
   <svg viewBox="0 0 700 190" width="100%" role="img" aria-label="Fan eğrisi: kasa 40 derecede 700 rpm">
    <g stroke="var(--cizgi)"><line x1="50" y1="15" x2="690" y2="15"/><line x1="50" y1="67" x2="690" y2="67"/><line x1="50" y1="118" x2="690" y2="118"/><line x1="50" y1="170" x2="690" y2="170"/>
     <line x1="210" y1="15" x2="210" y2="170"/><line x1="370" y1="15" x2="370" y2="170"/><line x1="530" y1="15" x2="530" y2="170"/></g>
    <g fill="var(--soluk)" font-size="11" class="sayi"><text x="8" y="19">1800</text><text x="8" y="71">1330</text><text x="14" y="122">870</text><text x="14" y="174">400</text>
     <text x="40" y="186">20 °C</text><text x="200" y="186">30</text><text x="360" y="186">40</text><text x="520" y="186">50</text><text x="670" y="186">60</text></g>
    <polyline id="egriCizgi" fill="none" stroke="var(--vurgu)" stroke-width="2.5"/>
    <g id="egriNoktalar" fill="var(--vurgu)"></g>
    <g stroke="var(--yazi)" stroke-opacity=".55" stroke-dasharray="5 4" stroke-width="1.3"><line x1="50" y1="137" x2="370" y2="137"/><line x1="370" y1="137" x2="370" y2="170"/></g>
    <g fill="var(--yazi)" fill-opacity=".7"><rect x="45" y="132" width="10" height="10" transform="rotate(45 50 137)"/><rect x="365" y="165" width="10" height="10" transform="rotate(45 370 170)"/></g>
    <circle cx="370" cy="137" r="4.5" fill="var(--yazi)"/>
   </svg>
  </div>
 </div>

 <div class="katman gizli" id="k-ayar">
  <div class="diyalog ayarlar" role="dialog" aria-modal="true" aria-labelledby="ayar-baslik">
   <nav class="ayarnav" aria-label="Ayar bölümleri"><h2 id="ayar-baslik">Ayarlar</h2></nav>
   <div class="ayaric">
    <button class="kapat" aria-label="Ayarları kapat">✕</button>
    <section data-b="Görünüm"><h3>Görünüm</h3><p class="acik">Tema, desen ve fan animasyonu. Bu prototipte sağdaki panel bu bölümün içeriği.</p></section>
    <section data-b="Fan"><h3>Fan</h3><p class="acik">Kutudaki fanın sınırları ve uygulamanın fanı bırakırken ne yapacağı.</p>
     <fieldset><legend>Fan tipi</legend>
      <label class="secenek"><input type="radio" name="fantip" checked><span>Noctua NF-A12x25 (400–1800 rpm)<small>Hazır profiller: Sessiz, Dengeli, Performans (bu uygulamanın)</small></span></label>
      <label class="secenek"><input type="radio" name="fantip"><span>Kutunun kendi fanı (1000–2800 rpm)<small>Hazır profiller Synapse'in varsayılan eğrileriyle aynı</small></span></label>
      <label class="secenek"><input type="radio" name="fantip"><span>Özel<small>Sınırları sen gir (300–2800 rpm). Fan hiçbir zaman durdurulmaz.</small></span></label>
     </fieldset>
     <div class="satiralan"><label for="f-min">En düşük devir</label><input class="sayigir" id="f-min" type="number" value="400" min="300" max="2800" step="50"> rpm</div>
     <div class="satiralan"><label for="f-max">En yüksek devir</label><input class="sayigir" id="f-max" type="number" value="1800" min="300" max="2800" step="50"> rpm</div>
     <fieldset style="margin-top:14px"><legend>Uygulama kapanınca</legend>
      <label class="secenek"><input type="radio" name="cikis" checked><span>Fanı kutuya bırak (Auto)<small>Kutu fanı kendi sıcaklık ölçümüne göre yönetir. Boşta ~1500 rpm'e çıkabilir.</small></span></label>
      <label class="secenek"><input type="radio" name="cikis"><span>Sabit devirde bırak <input class="sayigir" type="number" value="1000" step="50" aria-label="Sabit devir"> rpm<small>Sıcaklık artsa da değişmez.</small></span></label>
     </fieldset>
    </section>
    <section data-b="Sensörler"><h3>Sensörler</h3><p class="acik">Eğrilerin kullanabildiği sıcaklıklar. Hangi GPU sensörünün kullanılacağını her profil kendisi seçer.</p>
     <div class="satiralan"><label for="gpusec">Ekran kartı</label><select class="sayigir" id="gpusec"><option>AMD Radeon RX 9070 XT</option></select></div>
     <table class="sensorler"><tr><td>Kasa (kutunun sensörü)</td><td class="sayi">40 °C</td></tr><tr><td>GPU çekirdek</td><td class="sayi">51 °C</td></tr><tr><td>GPU hot spot</td><td class="sayi">64 °C</td></tr><tr><td>GPU bellek</td><td class="sayi">58 °C</td></tr></table>
     <p class="acik">Hot spot genelde çekirdekten 10–20 °C yüksektir. Synapse'in eğrileri çekirdek sıcaklığına göredir.</p>
    </section>
    <section data-b="Başlangıç"><h3>Başlangıç</h3><p class="acik">Uygulama tepside sessizce çalışır; pencere kapalıyken neredeyse hiç kaynak kullanmaz.</p>
     <label class="onay" style="margin-bottom:10px"><input type="checkbox" checked> Windows açılınca başlat</label>
     <label class="onay"><input type="checkbox" checked> Pencereyi açmadan, tepside başlat</label>
    </section>
    <section data-b="Bildirimler"><h3>Bildirimler</h3><p class="acik">Her bildirim en fazla 5 dakikada bir gelir.</p>
     <div class="satiralan"><label class="onay" style="min-width:200px"><input type="checkbox" checked> Kasa sıcaklığı şunu geçerse</label><input class="sayigir" type="number" value="50" aria-label="Kasa eşiği"> °C</div>
     <div class="satiralan"><label class="onay" style="min-width:200px"><input type="checkbox" checked> GPU sıcaklığı şunu geçerse</label><input class="sayigir" type="number" value="90" aria-label="GPU eşiği"> °C</div>
     <label class="onay" style="margin:10px 0"><input type="checkbox" checked> Fan dönmüyor</label>
     <label class="onay" style="margin:10px 0"><input type="checkbox" checked> Kutuyla bağlantı koptu</label>
     <label class="onay" style="margin:10px 0"><input type="checkbox" checked> Synapse fanı yönetmeye başladı</label>
    </section>
    <section data-b="Dil"><h3>Dil</h3><p class="acik">Varsayılan: Windows'un dili.</p>
     <fieldset><label class="secenek"><input type="radio" name="dil" checked><span>Türkçe</span></label><label class="secenek"><input type="radio" name="dil"><span>English</span></label></fieldset>
    </section>
    <section data-b="Hakkında"><h3>Hakkında</h3>
     <p class="acik">Core X V2 Fan 2.0.0 · MIT lisansı · github.com/…/corexv2fan</p>
     <div class="uyarikutu" style="border-color:var(--cizgi);background:none">Razer ile ilgisi olmayan, resmi olmayan bir araçtır. Razer ve Synapse, Razer Inc.'in markalarıdır.</div>
     <p class="acik">Uygulama internete bağlanmaz, veri göndermez. Ayarlar sadece bu bilgisayarda: %APPDATA%\CoreXV2Fan</p>
     <p class="acik">Üçüncü taraf: Pattern Monster desenleri (MIT), Saira yazı tipi (OFL).</p>
    </section>
   </div>
  </div>
 </div>

 <div class="katman gizli" id="k-sihir">
  <div class="diyalog sihirbaz" role="dialog" aria-modal="true" aria-labelledby="sih-baslik">
   <div class="adimlar" aria-hidden="true"><i></i><i></i><i></i></div>
   <div data-adim="1">
    <h3 id="sih-baslik">Kutu bulundu</h3>
    <p>Core X V2 bağlı. Fan şu an 1100 rpm'de, kasa sıcaklığı 40 °C.</p>
    <div class="uyarikutu" id="sih-synapse">Synapse açık. Synapse'i başka cihazların için kullanıyorsan, Synapse'te Core X V2 &gt; Fan Control &gt; <b>Auto (Default)</b> seç. Yoksa ikisi aynı fanı yönetmeye çalışır.</div>
   </div>
   <div data-adim="2" class="gizli">
    <h3>Kutuda hangi fan var?</h3>
    <p>Fanın çıkabileceği en yüksek devri belirler. Sonra Ayarlar &gt; Fan'dan değiştirebilirsin.</p>
    <label class="secenek"><input type="radio" name="sfan" checked><span>Noctua NF-A12x25 (en fazla 1800 rpm)</span></label>
    <label class="secenek"><input type="radio" name="sfan"><span>Kutunun kendi fanı (en fazla 2800 rpm)</span></label>
    <label class="secenek"><input type="radio" name="sfan"><span>Başka bir fan (sınırları kendim gireceğim)</span></label>
   </div>
   <div data-adim="3" class="gizli">
    <h3>Windows açılınca başlasın mı?</h3>
    <p>Başlarsa fanı Windows açılır açılmaz yönetir. Pencere açılmaz, simgesi tepside durur.</p>
    <label class="secenek"><input type="radio" name="sbas" checked><span>Evet, tepside başlat</span></label>
    <label class="secenek"><input type="radio" name="sbas"><span>Hayır, ben açarım</span></label>
   </div>
   <div class="sihaltbar"><button class="dugme" id="sih-geri">Geri</button><button class="birincil" id="sih-ileri">Devam</button></div>
  </div>
 </div>
</div>

<div class="panel">
 <h2>Prototip durumları</h2>
 <div class="alan" style="grid-template-columns:110px 1fr"><span>Durum şeridi</span><select id="p-bant">
  <option value="">Yok (her şey yolunda)</option><option value="synbilgi">Synapse açık, karışmıyor</option><option value="cakisma">Synapse fanı yönetiyor</option>
  <option value="kasa">Kasa sıcaklığı bekleniyor</option><option value="gpu">GPU okunamıyor</option><option value="yok">Kutu bağlı değil</option></select></div>
 <label class="alan" style="grid-template-columns:110px 1fr"><span>Fan hedefe gidiyor</span><input type="checkbox" id="p-rampa"></label>
 <div class="dugmeler" style="margin-top:6px"><button id="p-sihir">İlk açılış sihirbazını aç</button><button id="p-ayar">Ayarları aç</button></div>
 <h2 style="margin-top:22px">Görünüm</h2>
 <div class="mod"><button id="m-hazir" class="secili">Hazır</button><button id="m-ozel">Özel</button></div>

 <div id="b-hazir">
  <div class="hazirlar" id="hazirlar"></div>
  <p class="not">Hazır bir temayı seçip "Özel"e geçersen ayarları oradan değiştirmeye devam edebilirsin.</p>
 </div>

 <div id="b-ozel" class="gizli">
  <h4>Renkler</h4>
  <div class="renkler" id="renkler"></div>
  <h4>Arka plan</h4>
  <div class="desenler" id="desenler"></div>
  <div class="alan"><span>Desen rengi</span><input type="color" id="d-renk"><span></span></div>
  <div class="alan"><span>Belirginlik</span><input type="range" id="d-opak" min="0" max="40" step="1"><span id="d-opak-d" class="sayi"></span></div>
  <div class="alan"><span>Boyut</span><input type="range" id="d-olcek" min="0.5" max="4" step="0.25"><span id="d-olcek-d" class="sayi"></span></div>
  <div class="alan"><span>Açı</span><input type="range" id="d-aci" min="0" max="180" step="15"><span id="d-aci-d" class="sayi"></span></div>
  <h4>Hareket</h4>
  <label class="alan" style="grid-template-columns:110px 1fr"><span>Fan animasyonu</span><input type="checkbox" id="anim" checked></label>
  <div class="alan"><span>Deneme devri</span><input type="range" id="d-rpm" min="400" max="1800" step="50" value="700"><span id="d-rpm-d" class="sayi">700</span></div>
  <div class="dugmeler"><button>Kendi deseni ya da resmini yükle</button><button>Temayı dışa aktar</button><button>İçe aktar</button></div>
  <p class="not">Kendi desenin için pattern.monster'dan "Download as SVG" ile indirdiğin dosyayı ya da bir PNG/JPG resmi seçebilirsin.</p>
 </div>
</div>

<script>
const DESENLER = __DESENLER__;
const HAZIR = [
 {ad:"Klasik", en:"Classic", desen:"circles-4", desenRenk:"#ffffff", opak:8, olcek:1, aci:0,
  r:{zemin:"#232326",yuzey:"#18181a",yazi:"#ececec",soluk:"#9b9ba1",vurgu:"#4fd15a",vurguyazi:"#0b2a0f",cizgi:"#36363b"}},
 {ad:"Buz", en:"Frost", desen:"geometric-9", desenRenk:"#8fb3d9", opak:7, olcek:1.5, aci:0,
  r:{zemin:"#10151b",yuzey:"#151c24",yazi:"#e4ebf3",soluk:"#8593a3",vurgu:"#6cc3ff",vurguyazi:"#06243a",cizgi:"#243040"}},
 {ad:"Ametist", en:"Amethyst", desen:"new-3", desenRenk:"#b69cff", opak:7, olcek:1.5, aci:45,
  r:{zemin:"#141219",yuzey:"#1b1922",yazi:"#ece9f4",soluk:"#8e88a0",vurgu:"#b69cff",vurguyazi:"#21183d",cizgi:"#2c2938"}},
 {ad:"Kağıt", en:"Paper", desen:"cubes-4", desenRenk:"#1d2124", opak:4, olcek:1.5, aci:0,
  r:{zemin:"#e9e8e3",yuzey:"#ffffff",yazi:"#1d2124",soluk:"#61676b",vurgu:"#0f766e",vurguyazi:"#ffffff",cizgi:"#d6d4cd"}},
];
const ADLAR = {zemin:"Zemin",yuzey:"Kart",yazi:"Yazı",soluk:"İkincil",vurgu:"Vurgu"};
let durum = JSON.parse(JSON.stringify(HAZIR[0])); let secHazir = 0;

function svgUrl(slug, renk, opak, olcek, aci, zemin){
 if(!slug) return "none";
 const d = DESENLER.find(x=>x.slug===slug);
 const stroke = d.mode.startsWith("stroke");
 const ek = stroke ? `fill="none" stroke="${renk}" stroke-width="1"` : `fill="${renk}"`;
 const ic = d.path.split("~").map(p=>p.replace(/<path /g,`<path ${ek} `)).join("");
 const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%"><defs><pattern id="a" patternUnits="userSpaceOnUse" width="${d.width}" height="${d.height}" patternTransform="scale(${olcek}) rotate(${aci})">${zemin?`<rect width="100%" height="100%" fill="${zemin}"/>`:""}<g opacity="${opak/100}">${ic}</g></pattern></defs><rect width="800%" height="800%" fill="url(#a)"/></svg>`;
 return `url("data:image/svg+xml;utf8,${encodeURIComponent(svg).replace(/'/g,"%27").replace(/\(/g,"%28").replace(/\)/g,"%29")}")`;
}
function uygula(){
 const s = document.documentElement.style;
 for(const [k,v] of Object.entries(durum.r)) s.setProperty("--"+k, v);
 document.getElementById("desen").style.backgroundImage = svgUrl(durum.desen, durum.desenRenk, durum.opak, durum.olcek, durum.aci);
}
function hazirlariCiz(){
 const k = document.getElementById("hazirlar"); k.innerHTML="";
 HAZIR.forEach((h,i)=>{
  const b = document.createElement("button"); b.className="hazir"+(i===secHazir?" secili":"");
  b.innerHTML = `<div class="on" style="background:${h.r.zemin};background-image:${svgUrl(h.desen,h.desenRenk,Math.max(h.opak*3,22),h.olcek,h.aci,h.r.zemin)}"><span style="position:absolute;left:8px;bottom:8px;width:34px;height:8px;border-radius:4px;background:${h.r.vurgu}"></span><span style="position:absolute;left:8px;top:8px;width:60px;height:22px;border-radius:5px;background:${h.r.yuzey};border:1px solid ${h.r.cizgi}"></span></div><div class="ad">${h.ad}<small>${h.en}</small></div>`;
  b.onclick=()=>{secHazir=i; durum=JSON.parse(JSON.stringify(h)); uygula(); hazirlariCiz(); ozelCiz();};
  k.appendChild(b);
 });
}
function ozelCiz(){
 const r = document.getElementById("renkler"); r.innerHTML="";
 for(const k of Object.keys(ADLAR)){
  const l = document.createElement("label"); l.innerHTML = `<input type="color" value="${durum.r[k]}">${ADLAR[k]}`;
  l.querySelector("input").oninput = e=>{durum.r[k]=e.target.value; if(k==="vurgu") durum.r.vurguyazi = koyuMu(e.target.value)?"#ffffff":"#111111"; uygula();};
  r.appendChild(l);
 }
 const dz = document.getElementById("desenler"); dz.innerHTML="";
 const yok = document.createElement("button"); yok.className="dk yok"+(durum.desen?"":" secili"); yok.textContent="Yok";
 yok.setAttribute("aria-pressed", String(!durum.desen));
 yok.onclick=()=>{durum.desen=null; uygula(); ozelCiz(); dz.querySelector(".dk").focus();}; dz.appendChild(yok);
 DESENLER.forEach((d,i)=>{
  const e = document.createElement("button"); e.className="dk"+(durum.desen===d.slug?" secili":""); e.title=d.title;
  e.setAttribute("aria-label", "Desen: "+d.title); e.setAttribute("aria-pressed", String(durum.desen===d.slug));
  e.style.backgroundImage = svgUrl(d.slug, "#cfcfcf", 45, 0.8, 0, "#222");
  e.onclick=()=>{durum.desen=d.slug; uygula(); ozelCiz(); dz.querySelectorAll(".dk")[i+1].focus();}; dz.appendChild(e);
 });
 const bag=(id,anahtar,bicim)=>{const el=document.getElementById(id); el.value=durum[anahtar]; document.getElementById(id+"-d").textContent=bicim(durum[anahtar]);
  el.oninput=()=>{durum[anahtar]=+el.value; document.getElementById(id+"-d").textContent=bicim(+el.value); uygula();};};
 document.getElementById("d-renk").value=durum.desenRenk; document.getElementById("d-renk").oninput=e=>{durum.desenRenk=e.target.value; uygula();};
 bag("d-opak","opak",v=>"%"+v); bag("d-olcek","olcek",v=>v+"x"); bag("d-aci","aci",v=>v+"°");
}
function koyuMu(h){const n=parseInt(h.slice(1),16);return ((n>>16)*299+((n>>8)&255)*587+(n&255)*114)/1000<140;}
document.getElementById("m-hazir").onclick=()=>{mod("hazir")}; document.getElementById("m-ozel").onclick=()=>{mod("ozel")};
function mod(m){for(const x of ["hazir","ozel"]){document.getElementById("m-"+x).classList.toggle("secili",x===m);document.getElementById("b-"+x).classList.toggle("gizli",x!==m);}}
document.querySelectorAll(".sekme").forEach((s,i)=>s.onclick=()=>{document.querySelectorAll(".sekme").forEach(x=>{x.classList.remove("secili");x.setAttribute("aria-selected","false");});
 s.classList.add("secili"); s.setAttribute("aria-selected","true");
 document.getElementById("v-fan").classList.toggle("gizli", i!==0);
 document.getElementById("v-isik").classList.toggle("gizli", i!==1);});
document.getElementById("kutudugme").onclick=()=>document.querySelectorAll(".sekme")[1].click();
document.querySelectorAll(".segment").forEach(g=>g.querySelectorAll("button").forEach(b=>b.onclick=()=>{
 g.querySelectorAll("button").forEach(x=>{x.classList.remove("secili");x.setAttribute("aria-checked","false");});
 b.classList.add("secili"); b.setAttribute("aria-checked","true");}));
// Eğri: noktalar klavyeyle de taşınır (ok tuşları 1 °C / 50 rpm, Shift ile 5 °C / 250 rpm)
const NOKTA = [[30,550],[38,700],[42,1000],[46,1360],[50,1740],[52,1800]];
const px = c => 50 + (c-20)*16, py = r => 170 - (r-400)*155/1400;
function egriCiz(odak){
 const g = document.getElementById("egriNoktalar"); g.innerHTML = "";
 const tum = [[20,NOKTA[0][1]], ...NOKTA, [60,NOKTA.at(-1)[1]]];
 document.getElementById("egriCizgi").setAttribute("points", tum.map(([c,r])=>px(c)+","+py(r)).join(" "));
 NOKTA.forEach(([c,r],i)=>{
  const n = document.createElementNS("http://www.w3.org/2000/svg","circle");
  n.setAttribute("cx",px(c)); n.setAttribute("cy",py(r)); n.setAttribute("r",6);
  n.setAttribute("tabindex","0"); n.setAttribute("role","button"); n.setAttribute("class","nokta");
  n.setAttribute("aria-label",`Nokta ${i+1}: ${c} °C, ${r} rpm. Ok tuşlarıyla taşı.`);
  n.onkeydown = e=>{
   const adim = e.shiftKey?5:1, k = {ArrowLeft:[-adim,0],ArrowRight:[adim,0],ArrowUp:[0,50*adim],ArrowDown:[0,-50*adim]}[e.key];
   if(!k) return; e.preventDefault();
   const alt = i? NOKTA[i-1][0]+1 : 20, ust = i<NOKTA.length-1? NOKTA[i+1][0]-1 : 60;
   NOKTA[i] = [Math.min(ust,Math.max(alt,c+k[0])), Math.min(1800,Math.max(400,r+k[1]))];
   egriCiz(i);
  };
  g.appendChild(n);
 });
 if(odak!==undefined) g.children[odak].focus();
}
egriCiz();
// Pervane: devir arttıkça hızlanır. Gerçek hızı göstermez (1800 rpm = 30 tur/sn,
// göz bunu duran ya da titreyen bir şekil olarak görür); 400 rpm = 2,4 sn/tur, 1800 rpm = 0,5 sn/tur.
function pervane(r){
 const sn = 2.4 - (r-400)/1400*1.9;
 document.getElementById("pervane").style.setProperty("--donus", sn.toFixed(2)+"s");
 document.getElementById("fanrpm").textContent = r+" rpm";
 document.getElementById("d-rpm-d").textContent = r;
}
document.getElementById("d-rpm").oninput = e=>pervane(+e.target.value);
document.getElementById("anim").onchange = e=>document.getElementById("pencere").classList.toggle("animsiz", !e.target.checked);
pervane(700);

// Isik: parlaklik ve efekt kutu cizimine canli yansir
const isik = {p:60, e:"sabit"};
function isikCiz(){
 const logo = document.getElementById("logo");
 logo.setAttribute("opacity", Math.max(isik.p/100, .08));
 logo.style.animation = isik.e==="nefes" && isik.p>0 ? "nefes 3s ease-in-out infinite" : "";
 const yazi = isik.p===0 ? "Logo kapalı" : `Logo %${isik.p} · ${isik.e}`;
 document.getElementById("logodurum").textContent = yazi;
 document.getElementById("parlak-d").textContent = "%"+isik.p;
 document.getElementById("kutudugme").setAttribute("aria-label", "Işık ayarlarını aç. "+yazi);
}
document.getElementById("parlak").oninput = e=>{isik.p=+e.target.value; isikCiz();};
document.querySelectorAll("#efekt button").forEach(b=>b.addEventListener("click",()=>{isik.e=b.dataset.e; isikCiz();}));
isikCiz();

// GPU ya da "Yuksek olan" secilince GPU sensoru secimi gorunur
document.querySelectorAll("#kaynak button").forEach(b=>b.addEventListener("click",()=>
 document.getElementById("gpusensor").classList.toggle("gizli", b.dataset.k==="kasa")));

// Durum seritleri
const BANT = {
 synbilgi:["bilgi","<b>Synapse açık.</b> Fana karışmıyor; Core X V2'yi Synapse'te Auto (Default) bırakman yeterli.",""],
 cakisma:["","<b>Synapse fanı yönetiyor.</b> Uygulama fana yazmayı bıraktı. Synapse'te Core X V2 &gt; Fan Control &gt; Auto (Default) seç ya da Synapse'i kapat.","Tekrar dene"],
 kasa:["bilgi","<b>Kasa sıcaklığı bekleniyor.</b> Kutu sıcaklığı sadece değişince bildiriyor; o zamana kadar fan GPU eğrisine göre dönüyor.",""],
 gpu:["","<b>GPU sıcaklığı okunamıyor.</b> Ekran kartı sürücüsü yanıt vermiyor; fan sadece kasa eğrisine göre dönüyor.","Sensörler"],
 yok:["hata","<b>Kutu bağlı değil.</b> Thunderbolt kablosunu ve kutunun güç düğmesini kontrol et. Bağlanınca kendiliğinden devam eder.",""],
};
document.getElementById("p-bant").onchange = e=>{
 const b = document.getElementById("bant"), v = BANT[e.target.value];
 b.classList.toggle("gizli", !v); if(!v) return;
 b.className = "bant " + v[0];
 b.innerHTML = `<span>${v[1]}</span>` + (v[2] ? `<button class="dugme">${v[2]}</button>` : "");
 document.querySelector(".durum").lastChild.textContent = e.target.value==="yok" ? "Bağlı değil" : (e.target.value.startsWith("syn")||e.target.value==="cakisma" ? "Bağlı · Synapse açık" : "Bağlı · Synapse kapalı");
 document.querySelector(".durum i").style.background = e.target.value==="yok" ? "#e5484d" : "";
};
document.getElementById("p-rampa").onchange = e=>{
 document.getElementById("fanhedef").classList.toggle("gizli", !e.target.checked);
 document.getElementById("fanrpm").textContent = e.target.checked ? "1140 rpm" : document.getElementById("d-rpm").value+" rpm";
};

// Diyaloglar: odak icerde kalir, Esc kapatir, kapaninca odak acan dugmeye doner
let acan = null;
function diyalogAc(id, ilk){ acan = document.activeElement; const k=document.getElementById(id); k.classList.remove("gizli"); (ilk||k.querySelector("button,input,select")).focus(); }
function diyalogKapat(id){ document.getElementById(id).classList.add("gizli"); if(acan) acan.focus(); }
document.querySelectorAll(".katman").forEach(k=>k.addEventListener("keydown",e=>{
 if(e.key==="Escape"){ diyalogKapat(k.id); return; }
 if(e.key!=="Tab") return;
 const o=[...k.querySelectorAll("button,input,select")].filter(x=>x.offsetParent);
 if(e.shiftKey && document.activeElement===o[0]){e.preventDefault(); o.at(-1).focus();}
 else if(!e.shiftKey && document.activeElement===o.at(-1)){e.preventDefault(); o[0].focus();}
}));

// Ayarlar: sol menu bolumleri
const nav = document.querySelector(".ayarnav"), bolumler=[...document.querySelectorAll(".ayaric section")];
bolumler.forEach((s,i)=>{
 const b=document.createElement("button"); b.textContent=s.dataset.b; nav.appendChild(b);
 b.onclick=()=>{ bolumler.forEach((x,j)=>x.classList.toggle("gizli",j!==i)); nav.querySelectorAll("button").forEach(x=>x.removeAttribute("aria-current")); b.setAttribute("aria-current","true"); };
});
function ayarAc(bolum){ diyalogAc("k-ayar"); const b=[...nav.querySelectorAll("button")].find(x=>x.textContent===bolum)||nav.querySelector("button"); b.click(); b.focus(); }
document.getElementById("ayarac").onclick=()=>ayarAc("Fan");
document.getElementById("p-ayar").onclick=()=>ayarAc("Fan");
document.querySelector("#k-ayar .kapat").onclick=()=>diyalogKapat("k-ayar");
document.getElementById("bant").addEventListener("click",e=>{ if(e.target.textContent==="Sensörler") ayarAc("Sensörler"); });

// Sihirbaz
let adim=1;
function sihirCiz(){
 document.querySelectorAll("[data-adim]").forEach(d=>d.classList.toggle("gizli", +d.dataset.adim!==adim));
 document.querySelectorAll(".adimlar i").forEach((x,i)=>x.classList.toggle("tamam", i<adim));
 document.getElementById("sih-geri").style.visibility = adim===1?"hidden":"visible";
 document.getElementById("sih-ileri").textContent = adim===3?"Bitir":"Devam";
 document.getElementById("sih-baslik").removeAttribute("id");
 document.querySelector(`[data-adim="${adim}"] h3`).id="sih-baslik";
}
document.getElementById("p-sihir").onclick=()=>{ adim=1;
 document.getElementById("sih-synapse").classList.toggle("gizli", !document.querySelector(".durum").textContent.includes("Synapse açık")); sihirCiz(); diyalogAc("k-sihir", document.getElementById("sih-ileri")); };
document.getElementById("sih-ileri").onclick=()=>{ if(adim===3){diyalogKapat("k-sihir");return;} adim++; sihirCiz(); };
document.getElementById("sih-geri").onclick=()=>{ adim--; sihirCiz(); };

uygula(); hazirlariCiz(); ozelCiz();
</script></body></html>"""

with open(os.path.join(KOK, "tema_onizleme.html"), "w", encoding="utf-8") as f:
    f.write(HTML.replace("__DESENLER__", json.dumps(desenler, ensure_ascii=False)))
print("tasarim/tema_onizleme.html yazildi")

