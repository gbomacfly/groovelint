// Live progress of a scan. The page reloads once it is finished.
const status = document.getElementById("scan");
let edited = false;
document.addEventListener("input", () => (edited = true));
// a run of changes that is not finished yet
const progress = document.getElementById("progress");
// in the menu: how many jobs run or wait
const jobs = document.getElementById("jobs");
// copies for another drive
const exporting = document.getElementById("export-running");
let running = status?.dataset.running === "true" || !!document.getElementById("backup-running") || !!exporting;

// pages that show files: after a change, also one made in another tab, they show it
const live = document.querySelector("main[data-live]");
function outdated(s) {
  if (!live || s.generation === status.dataset.generation) return;
  const typing = document.activeElement?.matches("input, textarea, select") || edited;
  if (!typing && !document.querySelector(".play.on")) location.reload();
}
if (live) {
  const look = () => fetch(base + "/status").then((r) => r.json()).then((s) => s.running || outdated(s)).catch(() => {});
  // the way back in the browser shows a page as it was
  addEventListener("pageshow", (e) => (e.persisted || performance.getEntriesByType("navigation")[0]?.type === "back_forward") && look());
  document.addEventListener("visibilitychange", () => document.hidden || look());
}

async function poll() {
  try {
    const answer = await fetch(base + "/status");
    if (answer.status === 401) return location.reload();
    const s = await answer.json();
    if (document.getElementById("backup-running") && !s.backup) return location.reload();
    if (exporting) {
      if (!s.export) return location.reload();
      exporting.textContent = s.export;
    }
    status.textContent = s.text;
    if (jobs) {
      jobs.textContent = s.jobs;
      jobs.hidden = !s.jobs;
    }
    if (progress) {
      const run = Number(progress.dataset.run);
      if (!s.pending.includes(run)) return location.reload();
      if (s.run === run) progress.textContent = s.text;
    }
    if (running && !s.running && !document.getElementById("activity")) {
      // never throw away something typed or ticked
      const typing = document.activeElement?.matches("input, textarea, select") || edited;
      // the file browser keeps its selection
      if (!typing && !document.getElementById("browser")) return location.reload();
    }
    running = s.running || s.backup || !!s.export;
    if (!s.running) outdated(s);
  } catch {
    status.textContent = _("Server not reachable");
  }
  setTimeout(poll, running ? 1000 : 15000);
}
if (status) setTimeout(poll, running ? 500 : 15000);

// tick or untick all tracks at once
for (const box of document.querySelectorAll("input[data-all]")) {
  box.closest("label").hidden = false;
  box.addEventListener("change", () => {
    for (const b of document.querySelectorAll(`input[name="${box.dataset.all}"]:not(:disabled)`)) b.checked = box.checked;
  });
}
// a chosen file is meant to be used
document.querySelector('input[type="file"]')?.addEventListener("change", (e) => {
  const choice = document.querySelector('input[name="source"][value="upload"]');
  if (choice && e.target.files.length) choice.checked = true;
  // the server would cut the connection in the middle of the upload
  const large = [...e.target.files].some((f) => f.size > Number(e.target.dataset.max));
  e.target.setCustomValidity(large ? _("This picture is too large.") : "");
  e.target.reportValidity();
});

// a missing cover should not leave a broken image
for (const img of document.querySelectorAll("img.cover")) {
  const hide = () => img.remove();
  if (img.complete && !img.naturalWidth) hide();
  img.addEventListener("error", hide);
}

// what the internet knows comes later; the own library is there at once
const online = document.querySelector("#online[data-src]");
if (online && !online.querySelector("form")) {
  // servers such as MusicBrainz often decline: it goes on by itself where it stopped
  const pauses = [15, 30, 60, 120, 300];
  const later = () => {
    const seconds = pauses.shift();
    if (!seconds) return;
    const text = document.createElement("p");
    text.textContent = _("groovelint tries again by itself.");
    (online.querySelector("[data-again]") ?? online).append(text);
    const again = () => (online.matches(":focus-within") ? setTimeout(again, 2000) : load());
    setTimeout(again, seconds * 1000);
  };
  const load = () =>
    fetch(online.dataset.src)
      .then((r) => {
        if (r.status === 401) location.reload();
        // a reverse proxy that did not want to wait
        if (r.status >= 502 && r.status <= 504) throw new Error(r.status);
        return r.text();
      })
      .then((text) => {
        if (!text) return online.replaceChildren();
        const page = new DOMParser().parseFromString(text, "text/html");
        online.replaceChildren(...page.body.childNodes);
        for (const img of online.querySelectorAll("img.cover")) img.addEventListener("error", () => img.closest("a").remove());
        if (online.querySelector("[data-again]")) later();
      })
      .catch(() => {
        // what is there already stays
        if (!online.querySelector(".facts")) online.textContent = _("The server is not reachable.");
        later();
      });
  load();
}

// covers from the internet join the ones that are there already
const found = document.querySelector("#found[data-src]");
if (found) {
  const place = document.getElementById("found-here");
  let chosen = false;
  place.parentElement.addEventListener("change", () => (chosen = true));
  found.textContent = _("Looking for covers online …");
  fetch(found.dataset.src)
    .then((r) => {
      if (r.status === 401) location.reload();
      if (!r.ok) throw new Error(r.status);
      return r.text();
    })
    .then((text) => {
      const page = new DOMParser().parseFromString(text, "text/html");
      found.replaceChildren(...(page.getElementById("found")?.childNodes ?? []));
      for (const cover of page.querySelectorAll(".sources [data-online]")) {
        // what the user has chosen in the meantime stays
        if (chosen) cover.querySelector("input").removeAttribute("checked");
        place.before(cover);
      }
    })
    .catch(() => (found.textContent = _("The server is not reachable.")));
}

// artists are being looked up in the background
const lookup = document.getElementById("lookup");
if (lookup) {
  // somebody has opened a list, which a new page would close again
  let reading = false;
  document.querySelector("main").addEventListener("click", (e) => e.target.closest("summary") && (reading = true));
  const look = async () => {
    // never throw away something typed or chosen
    const keep = edited || reading || document.querySelector(".play.on") || document.activeElement?.matches("select, textarea");
    if (!keep) return location.reload();
    try {
      const answer = await fetch(location.href);
      if (!answer.ok) throw new Error(answer.status);
      const now = new DOMParser().parseFromString(await answer.text(), "text/html").getElementById("lookup");
      if (!now) {
        const show = document.createElement("button");
        show.type = "button";
        show.textContent = _("Show the result");
        show.addEventListener("click", () => location.reload());
        const text = document.createElement("span");
        text.textContent = _("Finished.");
        lookup.replaceChildren(text, show);
        return;
      }
      // a button must not vanish under the finger, and the keyboard keeps its place
      if (!lookup.querySelector(":active, :focus")) lookup.replaceChildren(...now.childNodes);
    } catch {
      // the line at the top says that the server is gone
    }
    setTimeout(look, 5000);
  };
  setTimeout(look, 5000);
}

// what runs in the background, always as it is now
const activity = document.getElementById("activity");
if (activity) {
  setInterval(async () => {
    // a button must not vanish under the finger, and the keyboard keeps its place
    if (document.hidden || activity.querySelector(":active, :focus")) return;
    try {
      const answer = await fetch(base + "/activity?part=1");
      if (answer.status === 401) return location.reload();
      const page = new DOMParser().parseFromString(await answer.text(), "text/html");
      activity.replaceChildren(...page.body.childNodes);
    } catch {
      // the line at the top says that the server is gone
    }
  }, 2000);
}

// how long ago something was is not enough to find it again
for (const time of document.querySelectorAll("time[data-at]")) {
  const at = new Date(time.dataset.at * 1000);
  const today = at.toDateString() === new Date().toDateString();
  const day = today ? {} : { day: "2-digit", month: "2-digit", year: "numeric" };
  time.dateTime = at.toISOString();
  time.textContent = at.toLocaleString(document.documentElement.lang, { ...day, hour: "2-digit", minute: "2-digit" });
}
// the server may live in another time zone
const from = document.querySelector('.since input[name="from"]');
from?.form.addEventListener("submit", () => {
  from.form.elements.at.value = Math.floor(new Date(from.value).getTime() / 1000);
});
// genres that are probably the same
for (const pick of document.querySelectorAll("[data-pick]")) {
  pick.hidden = false;
  pick.addEventListener("click", () => {
    const own = new Set(pick.closest("li").querySelectorAll("input"));
    for (const box of pick.form.querySelectorAll('input[name="genre"]')) box.checked = own.has(box);
    pick.form.elements.target.value = pick.dataset.pick;
    pick.form.querySelector("button.primary").focus();
    edited = true;
  });
}

// several values in one field: a line for each, or with a sign between them
const splitOf = (field) => field.dataset.split ?? (field.matches("textarea") ? "\n" : "");
const valuesOf = (field) => {
  const split = splitOf(field);
  return (split ? field.value.split(split) : [field.value]).map((v) => v.trim()).filter(Boolean);
};
function setValues(field, all) {
  const split = splitOf(field);
  field.value = all.join(split === "\n" ? split : split + " ");
  field.dispatchEvent(new Event("input", { bubbles: true }));
}
const make = (tag, props, ...inner) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...inner);
  return e;
};
let chooser;
function openChooser(field, title, many, ...inner) {
  chooser?.remove();
  const close = make("button", { type: "button", textContent: many ? _("Done") : _("Cancel") });
  close.onclick = () => chooser.close();
  chooser = make("dialog", { className: "chooser" }, make("h2", { textContent: title }), ...inner, make("div", { className: "actions" }, close));
  const from = document.activeElement;
  chooser.addEventListener("close", () => (field.hidden ? from : field)?.focus());
  document.body.append(chooser);
  chooser.showModal();
}

// ticking what is in the library instead of typing it
async function chooseValues(field, kind) {
  const SHOWN = 300;
  const split = splitOf(field);
  const search = make("input", { type: "search", placeholder: _("Search"), autocomplete: "off" });
  search.setAttribute("aria-label", _("Search"));
  const list = make("ul", { className: "values" }, make("li", { className: "muted", textContent: "…" }));
  openChooser(field, _("Choose"), !!split, search, list);
  let all;
  try {
    const answer = await fetch(`${base}/values?kind=${encodeURIComponent(kind)}`);
    if (answer.status === 401) return location.reload();
    if (!answer.ok) throw new Error(answer.status);
    all = await answer.json();
  } catch {
    return list.replaceChildren(make("li", { textContent: _("Server not reachable") }));
  }
  // what has the sign itself in it would be two values
  if (split) all = all.filter(([v]) => !v.includes(split));
  const plain = (t) => t.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
  // what is chosen comes first, so that one sees it; it stays there until the next search
  let first = new Set(valuesOf(field));
  const row = ([value, name, count]) => {
    const b = make("button", { type: "button", className: "value" }, make("span", { className: "sign" }), make("span", { textContent: name }));
    if (count !== null) b.append(make("span", { className: "muted", textContent: count.toLocaleString(document.documentElement.lang) }));
    const show = () => {
      const on = valuesOf(field).includes(value);
      b.classList.toggle("on", on);
      b.setAttribute("aria-pressed", on);
      b.firstChild.textContent = on ? "✓" : "+";
    };
    b.onclick = () => {
      const now = valuesOf(field);
      if (!split) {
        field.value = value;
        field.dispatchEvent(new Event("input", { bubbles: true }));
        return chooser.close();
      }
      setValues(field, now.includes(value) ? now.filter((v) => v !== value) : [...now, value]);
      show();
    };
    show();
    return make("li", {}, b);
  };
  const show = () => {
    const wanted = plain(search.value.trim());
    const found = all.filter(([, name]) => plain(name).includes(wanted));
    found.sort((a, b) => first.has(b[0]) - first.has(a[0]));
    const rows = found.slice(0, SHOWN).map(row);
    // something that is not there yet, but not a playlist
    const typed = search.value.trim();
    const own = typed && !["playlist", "smart"].includes(kind) && !(split && typed.includes(split));
    if (own && !all.some(([v]) => v === typed)) rows.push(row([typed, _("“{}”, not in the library", typed), null]));
    if (found.length > SHOWN) rows.push(make("li", { className: "muted", textContent: _("… and {} more, search for them above", found.length - SHOWN) }));
    if (!rows.length) rows.push(make("li", { className: "muted", textContent: _("There is nothing here.") }));
    list.replaceChildren(...rows);
    list.scrollTop = 0;
  };
  search.oninput = () => {
    first = new Set(valuesOf(field));
    show();
  };
  // Enter takes the first one
  search.onkeydown = (e) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    if (search.value.trim()) list.querySelector(".value")?.click();
  };
  show();
  search.focus();
}

// choosing a folder instead of typing it
function chooseFolder(field) {
  const many = !!splitOf(field);
  const lines = () => valuesOf(field);
  const way = make("p", { className: "way" });
  const list = make("ul", {});
  const value = (f) => f[field.dataset.folders ?? "relative"];
  const plus = (f) => {
    const b = make("button", { type: "button", className: "plus" });
    const show = () => {
      const there = many && lines().includes(value(f));
      b.textContent = there ? "✓" : "+";
      b.classList.toggle("on", there);
      b.title = there ? _("Remove {}", f.name) : _("Choose {}", f.name);
      b.setAttribute("aria-label", b.title);
    };
    b.onclick = () => {
      if (many) {
        const all = lines();
        setValues(field, all.includes(value(f)) ? all.filter((l) => l !== value(f)) : [...all, value(f)]);
      } else {
        field.value = value(f);
        field.dispatchEvent(new Event("input", { bubbles: true }));
      }
      many ? show() : chooser.close();
    };
    show();
    return b;
  };
  const open = async (at) => {
    let found;
    try {
      const answer = await fetch(`${base}/folders?at=${encodeURIComponent(at)}${"target" in field.dataset ? "&target=true" : ""}`);
      if (answer.status === 401) return location.reload();
      // a folder that is not there any more: from the beginning
      if (!answer.ok) return at ? open("") : list.replaceChildren(make("li", { textContent: _("There are no folders here.") }));
      found = await answer.json();
    } catch {
      return list.replaceChildren(make("li", { textContent: _("Server not reachable") }));
    }
    const link = (f) => make("button", { type: "button", className: "open", textContent: f.name, onclick: () => open(f.whole) });
    way.replaceChildren(...found.way.flatMap((f, i) => (i ? [found.way[i - 1].name === "/" ? " " : " / ", link(f)] : [link(f)])));
    // the folder one is in; the whole music as a relative path would be empty
    const here = found.way.at(-1);
    if (here && value(here)) way.append(" ", plus(here));
    const rows = found.folders.map((f) => make("li", {}, link(f), value(f) ? plus(f) : ""));
    list.replaceChildren(...(rows.length ? rows : [make("li", { className: "muted", textContent: _("There are no folders here.") })]));
    list.scrollTop = 0;
  };
  openChooser(field, _("Choose a folder"), many, way, list);
  if ("target" in field.dataset) return open(field.value.trim());
  // where the last one is, if the whole path is known
  const last = many ? lines().at(-1) : "";
  open(last?.startsWith("/") ? last.replace(/\/[^/]*\/?$/, "") : "");
}
function chooseButton(field, text, choose) {
  const button = make("button", { type: "button", className: "choose" });
  // in a row of fields there is only room for the sign
  const tight = field.closest(".merge");
  button.textContent = tight ? "+" : "+ " + text;
  if (tight) button.setAttribute("aria-label", (button.title = text));
  button.addEventListener("click", (e) => {
    e.preventDefault();
    choose();
  });
  // beside the label, so that a click on its text does not press the button
  (field.closest("label") ?? field).after(button);
  return button;
}
for (const field of document.querySelectorAll("[data-folders]")) chooseButton(field, _("Choose a folder"), () => chooseFolder(field));
for (const field of document.querySelectorAll("[data-values]")) chooseButton(field, _("Choose"), () => chooseValues(field, field.dataset.values));

// what is shown depends on what is chosen in the list "What"
for (const field of document.querySelectorAll("[data-values-by]")) {
  const kind = field.form.elements[field.dataset.valuesBy];
  const label = field.closest("label");
  const typed = field.form.querySelector("[data-typed]");
  const chosen = make("ul", { className: "chosen" });
  const choose = chooseButton(field, _("Choose"), () => (kind.value === "folder" ? chooseFolder(field) : chooseValues(field, kind.value)));
  const text = make("button", { type: "button", className: "choose", textContent: _("As text") });
  choose.before(chosen);
  choose.after(" ", text);
  // of every kind, what was chosen before
  const before = {};
  let last = kind.value;
  let asText = false;
  const short = (v) => (last === "playlist" ? v.replace(/^.*[/:]/, "").replace(/\.[^.]+$/, "") : v);
  const show = () => {
    const open = asText || last === "search";
    for (const part of field.form.querySelectorAll("[data-kinds]")) part.hidden = !part.dataset.kinds.split(" ").includes(last);
    label.hidden = field.hidden = !open;
    if (typed) typed.hidden = !open;
    chosen.hidden = open;
    choose.hidden = text.hidden = last === "search";
    text.setAttribute("aria-pressed", asText);
    const all = valuesOf(field);
    const chips = all.map((v) => {
      const less = make("button", { type: "button", textContent: "×", title: _("Remove {}", short(v)) });
      less.setAttribute("aria-label", less.title);
      less.onclick = () => {
        setValues(field, all.filter((o) => o !== v));
        choose.focus();
      };
      return make("li", {}, make("span", { textContent: short(v) }), less);
    });
    chosen.replaceChildren(...(chips.length ? chips : [make("li", { className: "muted none", textContent: _("Nothing chosen yet") })]));
  };
  field.addEventListener("input", show);
  kind.addEventListener("change", () => {
    before[last] = field.value;
    last = kind.value;
    field.value = before[last] ?? "";
    show();
  });
  text.onclick = () => {
    asText = !asText;
    show();
    if (asText) field.focus();
  };
  show();
}

// the fields of a template: a click puts one where the cursor was
for (const code of document.querySelectorAll("code[data-tokens]")) {
  const place = code.closest("fieldset, form, details") ?? document;
  const templates = [...place.querySelectorAll("[data-template]")];
  if (!templates.length) continue;
  let last = templates[0];
  let touched = false;
  for (const t of templates) t.addEventListener("focus", () => ([last, touched] = [t, true]));
  const buttons = code.textContent.match(/<[^>]+>/g).map((token) => {
    const b = make("button", { type: "button", textContent: token, title: _("Insert {}", token) });
    b.onclick = () => {
      const end = last.value.length;
      last.setRangeText(token, touched ? last.selectionStart : end, touched ? last.selectionEnd : end, "end");
      last.dispatchEvent(new Event("input", { bubbles: true }));
      last.focus();
    };
    return b;
  });
  code.replaceWith(make("span", { className: "tokens" }, ...buttons));
}

// the same folder in two programs, a row for each
for (const box of document.querySelectorAll(".pairs")) {
  const more = box.querySelector(".more");
  const rows = () => box.querySelectorAll(".pair");
  const prepare = (row) => {
    const less = row.querySelector(".less");
    less.hidden = false;
    less.onclick = () => {
      if (rows().length > 1) row.remove();
      else for (const f of row.querySelectorAll("input")) f.value = "";
      edited = true;
    };
  };
  rows().forEach(prepare);
  // an empty row at the end is only needed without this script
  if (rows().length > 1) [...rows()].at(-1).remove();
  more.hidden = false;
  more.onclick = () => {
    const row = rows()[0].cloneNode(true);
    for (const f of row.querySelectorAll("input")) f.value = "";
    prepare(row);
    more.before(row);
    row.querySelector("input").focus();
  };
}
// without a login, a saved key stays with its server: say so before saving
if (!document.querySelector("main[data-login]")) {
  for (const key of document.querySelectorAll('input[type="password"][name="secret"][placeholder]')) {
    const url = key.form.querySelector('input[name="url"]');
    const machine = (text) => {
      try {
        return new URL(text.trim()).hostname;
      } catch {
        return text.trim();
      }
    };
    const saved = key.placeholder;
    const needed = key.required;
    url?.addEventListener("input", () => {
      const other = machine(url.value) !== machine(url.defaultValue);
      key.placeholder = other ? _("another server: enter the key once more") : saved;
      key.required = other || needed;
    });
  }
}
// where another program makes its keys
for (const link of document.querySelectorAll(".key-link")) {
  const url = link.closest("form").querySelector('input[name="url"]');
  const show = () => {
    let address;
    try {
      address = new URL(url.value.trim());
    } catch {}
    const fits = !!address && /^https?:$/.test(address.protocol) && !!address.hostname;
    link.hidden = !fits;
    if (fits) link.querySelector("a").href = address.origin + address.pathname.replace(/\/+$/, "") + link.dataset.path;
  };
  url.addEventListener("input", show);
  show();
}

// the search for everything: "/" or Ctrl+K
const seek = document.getElementById("seek");
document.addEventListener("keydown", (e) => {
  const typing = e.target.matches?.("input, textarea, select, [contenteditable]");
  const anywhere = (e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "k";
  // the file browser has a field of its own for this key
  const slash = e.key === "/" && !typing && !e.ctrlKey && !e.metaKey && !document.getElementById("browser");
  if (!seek || !(anywhere || slash)) return;
  e.preventDefault();
  seek.focus();
  seek.select();
});
// the menus close like all others; without this script only by themselves
const menus = [...document.querySelectorAll(".top .menu")];
const closeMenus = (but) => menus.forEach((m) => m !== but && (m.open = false));
for (const m of menus) m.addEventListener("toggle", () => m.open && closeMenus(m));
document.addEventListener("click", (e) => closeMenus(e.target.closest(".top .menu")));
document.addEventListener("keydown", (e) => {
  const open = menus.find((m) => m.open);
  if (e.key !== "Escape" || !open) return;
  open.open = false;
  open.querySelector("summary").focus();
});
// Esc closes the explanation or the small menu that is open, and only that
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  const tips = [...document.querySelectorAll(".tip:not(.off)")].filter((t) => t.matches(":hover, :focus-within"));
  const menu = document.querySelector(".columns-menu[open]");
  if (!tips.length && !menu) return;
  e.preventDefault();
  e.stopPropagation();
  for (const t of tips) {
    // it would vanish with the link that has the focus
    if (t.querySelector(".bubble").contains(document.activeElement)) t.querySelector(".mark").focus();
    t.classList.add("off");
  }
  if (tips.length) return;
  menu.open = false;
  menu.querySelector("summary").focus();
}, true);
// closed until one comes back to it
const again = (e) => {
  const tip = e.target.closest?.(".tip.off");
  if (tip && !tip.contains(e.relatedTarget)) tip.classList.remove("off");
};
document.addEventListener("mouseout", again);
document.addEventListener("focusout", again);
document.addEventListener("keydown", (e) => {
  if (!e.target.matches?.(".tip .mark") || (e.key !== "Enter" && e.key !== " ")) return;
  e.preventDefault();
  e.target.closest(".tip").classList.toggle("off");
});
document.addEventListener("click", (e) => {
  if (e.target.closest(".tip .mark")) e.target.closest(".tip").classList.remove("off");
  for (const m of document.querySelectorAll(".columns-menu[open]")) if (!m.contains(e.target)) m.open = false;
});
// colours and language apply at once
for (const select of document.querySelectorAll(`form[action="${base}/look"] select`)) {
  select.form.querySelector("button").hidden = true;
  select.addEventListener("change", () => select.form.submit());
}

// the chapter for this page, beside it; without scripts, the link leads to a page of its own
const help = document.getElementById("help");
if (help) {
  const panel = document.createElement("aside");
  panel.id = "help-panel";
  panel.hidden = true;
  panel.tabIndex = -1;
  panel.setAttribute("aria-label", _("Help"));
  const close = document.createElement("button");
  close.className = "close";
  close.type = "button";
  close.textContent = "✕";
  close.title = _("Close");
  const text = document.createElement("div");
  panel.append(close, text);
  document.body.append(panel);
  const show = async (url) => {
    const [path, part] = url.split("#");
    const answer = await fetch(`${path}?part=1`);
    if (!answer.ok) return (location.href = url);
    const page = new DOMParser().parseFromString(await answer.text(), "text/html");
    text.replaceChildren(...page.body.childNodes);
    copyable(text);
    panel.hidden = false;
    document.body.classList.add("helping");
    panel.scrollTop = 0;
    if (part) document.getElementById(decodeURIComponent(part))?.scrollIntoView();
  };
  const hide = () => {
    panel.hidden = true;
    document.body.classList.remove("helping");
    help.focus();
  };
  const plain = (e) => !e.ctrlKey && !e.metaKey && !e.shiftKey && !e.button;
  help.addEventListener("click", (e) => {
    if (!plain(e)) return;
    e.preventDefault();
    if (!panel.hidden) return hide();
    show(help.getAttribute("href")).then(() => panel.focus(), () => (location.href = help.href));
  });
  close.addEventListener("click", hide);
  panel.addEventListener("click", (e) => {
    const link = e.target.closest(`a[href^="${base}/help/"]`);
    if (!link || !plain(e)) return;
    e.preventDefault();
    show(link.getAttribute("href"));
  });
  panel.addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    hide();
  });
}

// commands are there to be copied
function copyable(where) {
  for (const pre of where.querySelectorAll("pre.copy, .guide pre")) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "copy";
    button.textContent = _("Copy");
    const frame = document.createElement("div");
    frame.className = "copyable";
    pre.replaceWith(frame);
    frame.append(pre, button);
    button.addEventListener("click", async () => {
      let done = false;
      try {
        // only over HTTPS and on the same computer
        await navigator.clipboard.writeText(pre.textContent.trimEnd());
        done = true;
      } catch {
        getSelection().selectAllChildren(pre);
        done = document.execCommand("copy");
      }
      button.textContent = done ? _("Copied") : _("Press Ctrl+C");
      setTimeout(() => (button.textContent = _("Copy")), 2000);
    });
  }
}
copyable(document);

// shows other colours at once; the server works out those that follow from them
const lookColors = document.getElementById("look-colors");
if (lookColors) {
  const sheet = document.getElementById("colors");
  const radios = [...lookColors.elements.colors];
  const parts = ["background", "card", "text", "accent"];
  const take = document.getElementById("take");
  const own = radios.find((r) => r.value === "own");
  let from = radios.find((r) => r.checked && r !== own) || radios[0];
  let waiting;
  const show = () => {
    clearTimeout(waiting);
    // a colour field reports every step of the mouse
    waiting = setTimeout(() => (sheet.href = base + "/static/colors.css?" + new URLSearchParams(new FormData(lookColors))), 60);
  };
  lookColors.addEventListener("input", (e) => {
    if (e.target.type === "color") own.checked = true;
    else if (e.target !== own) from = e.target;
    show();
  });
  take.hidden = false;
  take.addEventListener("click", () => {
    for (const mode of ["light", "dark"]) {
      from.dataset[mode].split(" ").forEach((c, i) => (lookColors.elements[`${mode}_${parts[i]}`].value = c));
    }
    own.checked = true;
    edited = true;
    show();
  });
}

// searching with Prowlarr: the state appears beside the icons, without leaving the page
async function followOrder(id, where) {
  Object.assign(where.dataset, { order: id, followed: "1" });
  // a search can take minutes, then one looks less often
  for (let n = 0; n < 200 && where.isConnected; n++) {
    await new Promise((done) => setTimeout(done, n < 20 ? 1500 : 5000));
    const r = await fetch(`${base}/prowlarr/state?id=${id}`).catch(() => null);
    if (r?.status === 404) return;
    if (!r?.ok) continue;
    const now = await r.json();
    where.textContent = now.text;
    where.classList.toggle("good", now.good);
    if (now.done) return;
  }
}
document.addEventListener("submit", async (e) => {
  const form = e.target.closest("form[data-wish]");
  if (!form) return;
  e.preventDefault();
  const where = form.parentElement.querySelector(".wish-state");
  const button = form.querySelector("button");
  button.disabled = true;
  where.classList.remove("good");
  where.textContent = _("Searching …");
  try {
    const r = await fetch(form.action, { method: "POST", body: new URLSearchParams(new FormData(form)), headers: { accept: "application/json" } });
    if (r.status === 401) return location.reload();
    if (!r.ok) {
      const page = new DOMParser().parseFromString(await r.text(), "text/html");
      where.textContent = page.querySelector("p")?.textContent ?? _("That did not work");
    } else {
      await followOrder((await r.json()).id, where);
    }
  } catch {
    where.textContent = _("Server not reachable");
  }
  button.disabled = false;
});
// searches that ran already when the page was loaded, also in the part from the internet
const followAll = () => {
  for (const s of document.querySelectorAll(".wish-state[data-order]:not([data-followed])")) {
    s.dataset.followed = "1";
    followOrder(s.dataset.order, s);
  }
};
followAll();
if (online) new MutationObserver(followAll).observe(online, { childList: true });
