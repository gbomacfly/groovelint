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
  fetch(online.dataset.src)
    .then((r) => (r.status === 401 ? location.reload() : r.text()))
    .then((text) => {
      if (!text) return online.replaceChildren();
      const page = new DOMParser().parseFromString(text, "text/html");
      online.replaceChildren(...page.body.childNodes);
      for (const img of online.querySelectorAll("img.cover")) img.addEventListener("error", () => img.closest("a").remove());
    })
    .catch(() => (online.textContent = _("The server is not reachable.")));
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
