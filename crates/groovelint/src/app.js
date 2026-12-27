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
        online.textContent = _("The server is not reachable.");
        later();
      });
  load();
}

// artists are being looked up in the background
if (document.getElementById("lookup")) {
  // never throw away something typed or chosen
  setInterval(() => !edited && !document.querySelector(".play.on") && !document.activeElement?.matches("select, textarea") && location.reload(), 5000);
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

// choosing a folder instead of typing it
let chooser;
function chooseFolder(field) {
  const many = field.matches("textarea");
  const lines = () => field.value.split("\n").map((l) => l.trim()).filter(Boolean);
  const make = (tag, props, ...inner) => {
    const e = Object.assign(document.createElement(tag), props);
    e.append(...inner);
    return e;
  };
  chooser?.remove();
  const way = make("p", { className: "way" });
  const list = make("ul", {});
  const close = make("button", { type: "button", textContent: many ? _("Done") : _("Cancel") });
  chooser = make("dialog", { className: "chooser" }, make("h2", { textContent: _("Choose a folder") }), way, list, make("div", { className: "actions" }, close));
  close.onclick = () => chooser.close();
  chooser.addEventListener("close", () => field.focus());
  const value = (f) => f[field.dataset.folders];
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
        field.value = (all.includes(value(f)) ? all.filter((l) => l !== value(f)) : [...all, value(f)]).join("\n");
      } else {
        field.value = value(f);
      }
      field.dispatchEvent(new Event("input", { bubbles: true }));
      many ? show() : chooser.close();
    };
    show();
    return b;
  };
  const open = async (at) => {
    let found;
    try {
      const answer = await fetch(`${base}/folders?at=${encodeURIComponent(at)}`);
      if (answer.status === 401) return location.reload();
      // a folder that is not there any more: from the beginning
      if (!answer.ok) return at ? open("") : list.replaceChildren(make("li", { textContent: _("There are no folders here.") }));
      found = await answer.json();
    } catch {
      return list.replaceChildren(make("li", { textContent: _("Server not reachable") }));
    }
    const link = (f) => make("button", { type: "button", className: "open", textContent: f.name, onclick: () => open(f.whole) });
    way.replaceChildren(...found.way.flatMap((f, i) => (i ? [" / ", link(f)] : [link(f)])));
    // the folder one is in; the whole music as a relative path would be empty
    const here = found.way.at(-1);
    if (here && value(here)) way.append(" ", plus(here));
    const rows = found.folders.map((f) => make("li", {}, link(f), value(f) ? plus(f) : ""));
    list.replaceChildren(...(rows.length ? rows : [make("li", { className: "muted", textContent: _("There are no folders here.") })]));
    list.scrollTop = 0;
  };
  document.body.append(chooser);
  chooser.showModal();
  // where the last one is, if the whole path is known
  const last = many ? lines().at(-1) : "";
  open(last?.startsWith("/") ? last.replace(/\/[^/]*\/?$/, "") : "");
}
for (const field of document.querySelectorAll("[data-folders]")) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "choose";
  // in a row of fields there is only room for the sign
  const tight = field.closest(".merge");
  button.textContent = tight ? "+" : "+ " + _("Choose a folder");
  if (tight) button.setAttribute("aria-label", (button.title = _("Choose a folder")));
  button.addEventListener("click", (e) => {
    e.preventDefault();
    chooseFolder(field);
  });
  // beside the label, so that a click on its text does not press the button
  (field.closest("label") ?? field).after(button);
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
