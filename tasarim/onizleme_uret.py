"""tasarim/desenler.json -> tasarim/desen_onizleme.html (tek dosya, desen verisi gomulu).
Kullanim: py tasarim\\onizleme_uret.py"""
import json
import os

KOK = os.path.dirname(os.path.abspath(__file__))
veri = json.load(open(os.path.join(KOK, "desenler.json"), encoding="utf-8"))

SABLON = r"""<!DOCTYPE html>
<html lang="tr"><head><meta charset="utf-8"><title>Desen önizleme</title>
<style>
body{margin:0;background:#1a1a1c;color:#ddd;font:14px system-ui,sans-serif;padding:20px}
h1{font-size:18px;font-weight:500;margin:0 0 6px}
.ust{display:flex;gap:18px;align-items:center;margin:0 0 18px;flex-wrap:wrap;color:#aaa}
table{border-collapse:separate;border-spacing:10px}
th{font-weight:400;color:#999;font-size:12px;text-align:left}
td{width:210px;height:130px;border-radius:10px;position:relative;overflow:hidden}
td .kart{position:absolute;left:14px;top:14px;padding:8px 12px;border-radius:6px;font:13px ui-monospace,monospace}
.ad{color:#bbb;font-size:12px;white-space:nowrap}
.not{color:#888;font-size:12px;margin-top:14px}
</style></head><body>
<h1>Desen önizleme</h1>
<div class="ust">
 <label>Belirginlik <input id="opak" type="range" min="3" max="60" value="14"> <span id="opakd">%14</span></label>
 <label>Boyut <input id="olcek" type="range" min="1" max="4" step="0.5" value="2"> <span id="olcekd">2x</span></label>
</div>
<table id="t"></table>
<div class="not">Desenler: Pattern Monster (https://pattern.monster), MIT lisansı. Renkler temalardan geliyor; belirginlik deseni zemin rengine karıştırır.</div>
<script>
const VERI = __VERI__;
const TEMALAR = [
 {ad:"Klasik yeşil", zemin:"#2a2a2c", kart:"#1e1e20", yazi:"#e8e8e8", renkler:["#4fd15a","#9a9a9a","#4fd15a","#9a9a9a"]},
 {ad:"A · Grafit / buz mavisi", zemin:"#0f1216", kart:"#161a20", yazi:"#e6ebf2", renkler:["#6cc3ff","#c9d4e3","#6cc3ff","#7f8a99"]},
 {ad:"B · Kömür / lavanta", zemin:"#121117", kart:"#19181f", yazi:"#ebe8f3", renkler:["#a78bfa","#f0abfc","#a78bfa","#8a859a"]},
 {ad:"C · Açık / petrol", zemin:"#f3f2ee", kart:"#ffffff", yazi:"#1f2326", renkler:["#0f766e","#d97706","#0f766e","#6b7072"]},
 {ad:"D · Siyah / mercan", zemin:"#0b0b0c", kart:"#141416", yazi:"#f1f1f1", renkler:["#ff6b5b","#ffd6a5","#ff6b5b","#8b8b90"]},
];
function karistir(on, arka, oran){
 const h=s=>[1,3,5].map(i=>parseInt(s.slice(i,i+2),16));
 const a=h(on), b=h(arka);
 return "#"+a.map((v,i)=>Math.round(v*oran+b[i]*(1-oran)).toString(16).padStart(2,"0")).join("");
}
function svg(d, tema, oran, olcek){
 const katmanlar = d.path.split("~");
 const stroke = d.mode.startsWith("stroke");
 let ic = "";
 katmanlar.forEach((p,i)=>{
  const renk = karistir(tema.renkler[i % tema.renkler.length], tema.zemin, oran);
  const ek = stroke ? `fill="none" stroke="${renk}" stroke-width="1" stroke-linecap="square"` : `fill="${renk}" stroke="none"`;
  ic += p.replace(/<path /g, `<path ${ek} `);
 });
 return `<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%"><defs><pattern id="a" patternUnits="userSpaceOnUse" width="${d.width}" height="${d.height}" patternTransform="scale(${olcek})"><rect width="100%" height="100%" fill="${tema.zemin}"/>${ic}</pattern></defs><rect width="800%" height="800%" fill="url(#a)"/></svg>`;
}
function ciz(){
 const oran = +opak.value/100, olcek = +olcek_.value;
 opakd.textContent = "%"+opak.value; olcekd.textContent = olcek+"x";
 let h = "<tr><th></th>"+TEMALAR.map(t=>`<th>${t.ad}</th>`).join("")+"</tr>";
 for (const d of VERI.desenler){
  h += `<tr><td class="ad" style="width:auto;height:auto">${d.title}</td>`;
  for (const t of TEMALAR){
   const url = "data:image/svg+xml;utf8," + encodeURIComponent(svg(d, t, oran, olcek)).replace(/'/g,"%27").replace(/\(/g,"%28").replace(/\)/g,"%29");
   h += `<td style="background-image:url('${url}')"><div class="kart" style="background:${t.kart};color:${t.yazi}">700 rpm</div></td>`;
  }
  h += "</tr>";
 }
 document.getElementById("t").innerHTML = h;
}
const opak = document.getElementById("opak"), olcek_ = document.getElementById("olcek");
opak.oninput = olcek_.oninput = ciz;
ciz();
</script></body></html>"""

html = SABLON.replace("__VERI__", json.dumps(veri, ensure_ascii=False))
with open(os.path.join(KOK, "desen_onizleme.html"), "w", encoding="utf-8") as f:
    f.write(html)
print("tasarim/desen_onizleme.html yazildi,", len(html), "bayt")
