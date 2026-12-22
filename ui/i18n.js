// UI language: dictionary ui/lang/<code>.json (flat object, "section.key": "text").
// Static texts in index.html are filled through the attributes data-i18n (textContent), data-i18n-html
// (fixed, trusted dictionary HTML), data-i18n-aria (aria-label) and data-i18n-title (title).

let dictionary = {};
let code = "tr";

/** Current language code ("tr" | "en"). */
export const langCode = () => code;

/** Code from the setting or the Windows language: Turkish if it starts with "tr", otherwise English. */
export function chooseLang(setting) {
  if (setting === "tr" || setting === "en") return setting;
  return (navigator.language ?? "").toLowerCase().startsWith("tr") ? "tr" : "en";
}

/** Loads the dictionary; if it can't be read the previous one stays (throws). */
export async function loadDictionary(newCode) {
  const k = newCode === "en" ? "en" : "tr";
  const response = await fetch(`lang/${k}.json`);
  if (!response.ok) throw new Error(`lang/${k}.json: ${response.status}`);
  dictionary = await response.json();
  code = k;
  document.documentElement.lang = k;
}

/** Text from the dictionary; `{name}` placeholders are filled from `p`. The key itself if there is none. */
export function t(key, p = null) {
  let m = dictionary[key];
  if (typeof m !== "string") return key;
  if (p) m = m.replace(/\{(\w+)\}/g, (x, a) => (a in p ? String(p[a]) : x));
  return m;
}

/** Fills the data-i18n* attributes under `root` from the dictionary. */
export function applyTexts(root = document) {
  for (const e of root.querySelectorAll("[data-i18n]")) e.textContent = t(e.dataset.i18n);
  for (const e of root.querySelectorAll("[data-i18n-html]")) e.innerHTML = t(e.dataset.i18nHtml);
  for (const e of root.querySelectorAll("[data-i18n-aria]")) e.setAttribute("aria-label", t(e.dataset.i18nAria));
  for (const e of root.querySelectorAll("[data-i18n-title]")) e.title = t(e.dataset.i18nTitle);
}

/** Decimal number with the separator of the language (tr: comma). */
export function decimal(x, n) {
  const s = x.toFixed(n);
  return code === "tr" ? s.replace(".", ",") : s;
}

/** Percentage text: tr "%60", en "60%". */
export const percentText = (n) => (code === "tr" ? `%${n}` : `${n}%`);
