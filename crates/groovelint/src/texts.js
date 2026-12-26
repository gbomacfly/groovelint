// The texts of the other scripts in the language of the page.
// the path under which groovelint runs, often empty
const base = ""/*base*/;
const texts = {}/*texts*/;
const _ = (key, ...values) => {
  let text = texts[key] ?? key;
  if (text.includes("|")) text = text.split("|")[String(values[0]) === "1" ? 0 : 1];
  let next = 0;
  return text.replace(/\{(\d*)\}/g, (_all, n) => values[n ? n - 1 : next++] ?? "");
};
