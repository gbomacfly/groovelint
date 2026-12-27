// Smart playlists: shows what fits while the rules are being changed.
"use strict";
(() => {
  const form = document.getElementById("smart");
  const rules = document.getElementById("rules");
  const found = document.getElementById("found");
  if (!form) return;
  const value = (row) => row.querySelector("[name=value]");
  const missing = (row) => row.querySelector("[name=is]").value === "missing";
  const empty = (row) => !value(row).value.trim() && !missing(row);
  let model = rules.lastElementChild.cloneNode(true);

  // always exactly one empty line at the end
  const tidy = () => {
    for (const row of rules.children) {
      value(row).disabled = missing(row);
      const kind = row.querySelector("[name=field]").value;
      const pick = row.querySelector(".pick");
      const listed = ["genre", "artist", "album_artist", "album", "year", "folder", "file_type", "key"].includes(kind);
      pick.hidden = !listed || !["equal", "not_equal"].includes(row.querySelector("[name=is]").value);
      pick.onclick = () => (kind === "folder" ? chooseFolder(value(row)) : chooseValues(value(row), kind));
      if (!row.querySelector(".less")) {
        const b = Object.assign(document.createElement("button"), { type: "button", textContent: "×", className: "less", title: _("Remove this rule") });
        b.setAttribute("aria-label", b.title);
        b.addEventListener("click", () => {
          row.remove();
          tidy();
          update();
        });
        row.append(b);
      }
    }
    const last = [...rules.children].slice(-2);
    if (last.length === 2 && last.every(empty) && !last[1].contains(document.activeElement)) {
      last[1].remove();
    } else if (!last.length || !empty(last.at(-1))) {
      rules.append(model.cloneNode(true));
      tidy();
    }
    for (const row of rules.children) row.querySelector(".less").hidden = row === rules.lastElementChild;
  };

  let timer;
  let request;
  const update = () => {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      request?.abort();
      request = new AbortController();
      const q = new URLSearchParams(new FormData(form));
      // a field that is switched off is not sent, but every rule needs three
      q.delete("field");
      q.delete("is");
      q.delete("value");
      for (const row of rules.children) for (const e of row.querySelectorAll("[name]")) q.append(e.name, e.value);
      q.set("part", "1");
      found.classList.add("busy");
      try {
        const answer = await fetch(base + "/playlists/smart?" + q, { signal: request.signal });
        if (answer.redirected || !answer.ok) throw new Error("no answer");
        found.innerHTML = await answer.text();
      } catch (e) {
        if (e.name === "AbortError") return;
        found.textContent = _("groovelint does not answer. Reload the page.");
      }
      found.classList.remove("busy");
    }, 300);
  };
  form.addEventListener("input", (e) => {
    if (e.target.name === "name") return;
    tidy();
    update();
  });
  form.addEventListener("submit", () => {
    for (const row of rules.children) value(row).disabled = false;
  });
  document.getElementById("preview").hidden = true;
  tidy();
})();
