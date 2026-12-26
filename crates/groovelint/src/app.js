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

async function poll() {
  try {
    const answer = await fetch("/status");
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
  setInterval(() => !edited && !document.activeElement?.matches("select, textarea") && location.reload(), 5000);
}

// what runs in the background, always as it is now
const activity = document.getElementById("activity");
if (activity) {
  setInterval(async () => {
    // a button must not vanish under the finger, and the keyboard keeps its place
    if (document.hidden || activity.querySelector(":active, :focus")) return;
    try {
      const answer = await fetch("/activity?part=1");
      if (answer.status === 401) return location.reload();
      const page = new DOMParser().parseFromString(await answer.text(), "text/html");
      activity.replaceChildren(...page.body.childNodes);
    } catch {
      // the line at the top says that the server is gone
    }
  }, 2000);
}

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
for (const select of document.querySelectorAll('form[action="/look"] select')) {
  select.form.querySelector("button").hidden = true;
  select.addEventListener("change", () => select.form.submit());
}
