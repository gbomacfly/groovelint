// The file browser: selection, keyboard, suggestions and saving without reloading.
"use strict";
const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => [...root.querySelectorAll(s)];
const browser = $("#browser");
// after the login has expired, the page asks for the password again
const fetch = async (...what) => {
  const answer = await window.fetch(...what);
  if (answer.status === 401) {
    location.reload();
    await new Promise(() => {});
  }
  return answer;
};
const mac = /Mac|iPhone|iPad/.test(navigator.platform);
const command = (e) => (mac ? e.metaKey : e.ctrlKey);

let current = null; // file under the cursor
let anchor = null; // where a range starts
let dirty = false;
let saving = false;
let shown = ""; // selection the panel belongs to

const rows = () => $$("#files tbody tr");
const row = (id) => rows().find((r) => r.dataset.file === id);
// what has the keyboard: the table, or its place while it is empty
const list = () => $("#files") ?? $("#list");
const selected = () => rows().filter((r) => r.getAttribute("aria-selected") === "true");
const mark = (r, on) => {
  r.setAttribute("aria-selected", on);
  $("input", r).checked = on;
};

// ---- messages
let hide;
function toast(text, buttons = [], stay = false) {
  const t = $("#toast");
  clearTimeout(hide);
  t.replaceChildren(Object.assign(document.createElement("span"), { textContent: text }));
  for (const [name, action] of buttons) {
    const b = Object.assign(document.createElement("button"), { type: "button", textContent: name });
    b.addEventListener("click", () => { t.hidden = true; action(); });
    t.append(b);
  }
  t.hidden = false;
  if (!stay) hide = setTimeout(() => (t.hidden = true), 8000);
}

// What is happening while files are written: how far, which file, and how long it still takes.
// `since`: when the first one of them was done
function working(title, now, since) {
  const t = $("#toast");
  clearTimeout(hide);
  if (!$(".working", t)) {
    const make = (tag, cls = "") => Object.assign(document.createElement(tag), { className: cls });
    const all = make("div", "working");
    const [name, more] = [make("strong"), make("div")];
    name.textContent = title;
    // spoken once, not with every file
    more.setAttribute("aria-live", "off");
    const bar = make("progress");
    bar.setAttribute("aria-label", title);
    more.append(make("span", "doing"), bar, make("span", "file"), make("span", "left"));
    all.append(name, more);
    t.replaceChildren(all);
  }
  $(".working", t).classList.toggle("waiting", Boolean(now.waiting));
  $(".doing", t).textContent = now.waiting ? _("Waits until this is done: {}", now.text) : now.text;
  const bar = $("progress", t);
  if (now.of && !now.waiting) [bar.max, bar.value] = [now.of, now.at];
  else bar.removeAttribute("value");
  const file = $(".file", t);
  file.textContent = (!now.waiting && now.file?.split("/").pop()) || "\u00a0";
  file.title = now.file ?? "";
  const seconds = (Date.now() - since.time) / 1000;
  const done = now.at - since.at;
  let left = "\u00a0";
  if (!now.waiting && now.file && seconds > 3 && done > 4) {
    const rest = ((now.of - now.at) * seconds) / done;
    left = rest < 90 ? _("about {} seconds left", Math.max(5, Math.ceil(rest / 5) * 5)) : _("about {} minutes left", Math.round(rest / 60));
  }
  $(".left", t).textContent = left;
  t.hidden = false;
}

// typed text is never thrown away silently
function guarded(action) {
  if (!dirty) return action();
  toast(_("There are unsaved changes."), [
    [_("Save"), () => save(action)],
    [_("Discard"), () => { dirty = false; action(); }],
    [_("Keep editing"), () => $("#tags input[type=text]")?.focus()],
  ], true);
}

// ---- navigation without reloading
let visit = 0;
// `keep`: what is selected stays so, as far as it is on the new page. That is the page
// with the file under the cursor. `near`: the page with this file
async function go(url, push = true, focus = "", keep = false, near = "") {
  const mine = ++visit;
  const chosen = keep ? ids() : [];
  const cursor = chosen.includes(current) ? current : chosen[0];
  near ||= cursor;
  let page;
  try {
    const wanted = new URL(url, location.href);
    if (near) wanted.searchParams.set("near", near);
    const r = await fetch(wanted);
    page = new DOMParser().parseFromString(await r.text(), "text/html");
  } catch {
    return toast(_("The server is not reachable."));
  }
  // a slow answer must not replace a newer one
  if (mine !== visit) return;
  const fresh = $("#browser", page);
  if (!fresh) return (location.href = url);
  const side = $("#groups").scrollTop;
  const sameSide = $(".views .on")?.textContent === $(".views .on", fresh)?.textContent;
  browser.replaceChildren(...fresh.childNodes);
  const place = new URL(url, location.href);
  if (near) {
    place.searchParams.delete("page");
    if (fresh.dataset.page > 0) place.searchParams.set("page", fresh.dataset.page);
  }
  if (push) history.pushState(null, "", place);
  else if (near) history.replaceState(null, "", place);
  if (sameSide) $("#groups").scrollTop = side;
  dirty = false;
  start();
  const still = rows().map((r) => r.dataset.file).filter((id) => chosen.includes(id));
  if (still.length) {
    for (const r of rows()) mark(r, still.includes(r.dataset.file));
    setCursor(still.includes(cursor) ? cursor : still[0]);
    anchor = current;
    show();
  }
  const gone = chosen.length - still.length;
  if (gone) toast(_("{} file is on another page now and is not selected any more.|{} files are on other pages now and are not selected any more.", gone));
  if (focus) (focus === "#list" ? list() : $(focus))?.focus();
}
addEventListener("popstate", () => go(location.href, false));
addEventListener("beforeunload", (e) => dirty && e.preventDefault());

browser.addEventListener("click", (e) => {
  const link = e.target.closest("a[data-go]");
  if (link && !e.metaKey && !e.ctrlKey && !e.shiftKey) {
    e.preventDefault();
    const side = link.closest("#groups");
    const sorting = !!link.closest("thead") || link.hasAttribute("data-keep");
    guarded(() => go(link.href, true, side ? "#groups .on, #groups a" : "#list", sorting));
  }
});
let typing;
function submitSearch(form, now) {
  clearTimeout(typing);
  typing = setTimeout(() => {
    const typedIn = document.activeElement;
    const name = typedIn?.name;
    guarded(async () => {
      await go(base + "/files?" + new URLSearchParams(new FormData(form)));
      const input = name && $(`form[data-go] input[name="${name}"]:not([type=hidden])`);
      if (!input || input === typedIn) return;
      input.focus();
      if (input.type === "search") {
        // what was typed while the answer was on its way
        input.value = typedIn.value;
        input.setSelectionRange(typedIn.selectionStart, typedIn.selectionStart);
      }
    });
  }, now ? 0 : 250);
}
browser.addEventListener("input", (e) => {
  const form = e.target.closest("form[data-go]");
  if (form && !e.target.dataset.column) submitSearch(form, e.target.type === "checkbox");
});

// ---- selection
function choose(ids, cursor) {
  const wanted = new Set(ids);
  for (const r of rows()) mark(r, wanted.has(r.dataset.file));
  if (cursor) setCursor(cursor);
  show();
}
function setCursor(id) {
  current = id;
  for (const r of rows()) {
    r.classList.toggle("cursor", r.dataset.file === id);
    r.removeAttribute("id");
  }
  const now = row(id);
  if (!now) return list().removeAttribute("aria-activedescendant");
  // so that a screen reader says where the keyboard is
  now.id = "cursor";
  if (!now.hasAttribute("aria-label")) {
    const text = [".c-title", ".c-artist", ".c-album"].map((c) => $(c, now)?.textContent.trim());
    now.setAttribute("aria-label", [...text, $(".c-file", now).textContent.trim()].filter((t) => t && t !== "–").join(", "));
  }
  list().setAttribute("aria-activedescendant", "cursor");
  now.scrollIntoView({ block: "nearest" });
}
function range(a, b) {
  const all = rows().map((r) => r.dataset.file);
  const [i, j] = [all.indexOf(a), all.indexOf(b)].sort((x, y) => x - y);
  return i < 0 ? [b] : all.slice(i, j + 1);
}
const ids = () => selected().map((r) => r.dataset.file);

browser.addEventListener("mousedown", (e) => {
  // shift-click would select text
  if (e.shiftKey && e.target.closest("#files tbody")) e.preventDefault();
});
browser.addEventListener("click", (e) => {
  const r = e.target.closest("#files tbody tr");
  if (!r) return;
  const id = r.dataset.file;
  const box = e.target.closest(".c-check");
  const page = e.target.closest("a[data-page]");
  e.preventDefault();
  if (page && !e.shiftKey && !command(e)) {
    return guarded(() => {
      // so that the way back leads to this file
      const here = new URL(location.href);
      here.searchParams.set("file", id);
      history.replaceState(null, "", here);
      location.href = page.href;
    });
  }
  list().focus({ preventScroll: true });
  guarded(() => {
    if (e.shiftKey) {
      const span = range(anchor ?? id, id);
      choose(command(e) ? [...ids(), ...span] : span, id);
    } else if (command(e) || box) {
      const now = new Set(ids());
      now.has(id) ? now.delete(id) : now.add(id);
      anchor = id;
      choose(now, id);
    } else {
      anchor = id;
      choose([id], id);
      if (matchMedia("(max-width: 60rem)").matches) $("#panel").scrollIntoView({ behavior: "smooth" });
    }
  });
});

browser.addEventListener("click", (e) => {
  const how = e.target.closest("[data-select]")?.dataset.select;
  if (!how) return;
  guarded(() => {
    const wanted = { all: () => true, none: () => false, invert: (r) => r.getAttribute("aria-selected") !== "true" }[how];
    choose(rows().filter(wanted).map((r) => r.dataset.file));
  });
});

let asked = 0;
let wait;
function show() {
  const files = ids();
  $("#count").textContent = files.length > 1 ? _("{} selected", files.length) : $("#count").dataset.all;
  if (files.join("\n") === shown) return;
  clearTimeout(wait);
  // holding an arrow key must not ask for every file on the way
  wait = setTimeout(() => load(files), 90);
}
async function load(files) {
  const mine = ++asked;
  const body = new URLSearchParams(files.map((f) => ["file", f]));
  try {
    const text = await (await fetch(base + "/files/show", { method: "POST", body })).text();
    if (mine !== asked) return;
    const open = $$("#panel details[open] > summary").map((s) => s.textContent.replace(/[\d:]+/g, ""));
    const page = new DOMParser().parseFromString(text, "text/html");
    $("#panel").replaceChildren(...page.body.childNodes);
    for (const s of $$("#panel summary")) s.parentElement.open = open.includes(s.textContent.replace(/[\d:]+/g, ""));
    shown = files.join("\n");
    dirty = false;
  } catch {
    toast(_("The server is not reachable."));
  }
}

// ---- keyboard
function move(to, e) {
  const all = rows();
  if (!all.length) return;
  const at = all.findIndex((r) => r.dataset.file === current);
  const next = all[Math.max(0, Math.min(all.length - 1, to(at, all.length)))].dataset.file;
  guarded(() => {
    if (e.shiftKey) {
      choose(range((anchor ??= current ?? next), next), next);
    } else if (command(e)) {
      setCursor(next);
    } else {
      anchor = next;
      choose([next], next);
    }
  });
}
const visibleRows = () => Math.max(1, Math.floor($("#list").clientHeight / (rows()[0]?.offsetHeight || 30)) - 2);
const moves = {
  ArrowDown: (i) => i + 1,
  ArrowUp: (i) => (i < 0 ? 0 : i - 1),
  Home: () => 0,
  End: (i, n) => n - 1,
  PageDown: (i) => i + visibleRows(),
  PageUp: (i) => i - visibleRows(),
};
document.addEventListener("keydown", (e) => {
  const inPanel = e.target.closest?.("#panel");
  const inList = e.target.closest?.("#list");
  const inGroups = e.target.closest?.("#groups");
  const text = e.target.matches?.("input:not([type=checkbox]), textarea, select");
  if (command(e) && e.key.toLowerCase() === "s") {
    e.preventDefault();
    return save();
  }
  if (inPanel && command(e) && e.key === "Enter") {
    e.preventDefault();
    const all = rows();
    const next = all[all.findIndex((r) => r.dataset.file === current) + 1]?.dataset.file;
    const field = document.activeElement?.id;
    const then = async () => {
      if (!next) return;
      anchor = next;
      for (const r of rows()) mark(r, r.dataset.file === next);
      setCursor(next);
      await load([next]);
      const input = document.getElementById(field);
      input?.focus();
      input?.select?.();
    };
    return dirty ? save(then) : then();
  }
  if (e.key === "Escape") {
    if (e.target.id === "new-file-name") {
      e.preventDefault();
      $("#rename-box").open = false;
      return $("#rename-box summary").focus();
    }
    if (!$("#suggestions")?.hidden && $("#suggestions")) return closeSuggestions();
    if (inPanel || text) {
      e.preventDefault();
      return list().focus({ preventScroll: true });
    }
  }
  if (e.key === "F2" && $("#rename-box")) {
    e.preventDefault();
    $("#rename-box").open = true;
    return $("#new-file-name").focus();
  }
  if (e.key === "/" && !text) {
    e.preventDefault();
    return $("#search").focus();
  }
  if (inGroups && !text) {
    const links = $$("#groups a");
    const at = links.indexOf(document.activeElement);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      links[at + (e.key === "ArrowDown" ? 1 : -1)]?.focus();
    } else if (e.key === "ArrowRight") {
      e.preventDefault();
      list().focus();
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      $("#groups .up")?.click();
    }
    return;
  }
  if (e.target.id === "search" && e.key === "ArrowDown") {
    e.preventDefault();
    list().focus();
    return move(moves.Home, e);
  }
  if (!inList) return;
  if (moves[e.key]) {
    e.preventDefault();
    move(moves[e.key], e);
  } else if (command(e) && e.key.toLowerCase() === "a") {
    e.preventDefault();
    guarded(() => choose(rows().map((r) => r.dataset.file)));
  } else if (e.key === " " && current) {
    e.preventDefault();
    guarded(() => {
      const now = new Set(ids());
      now.has(current) ? now.delete(current) : now.add(current);
      anchor = current;
      choose(now, current);
    });
  } else if (e.key === "Enter") {
    e.preventDefault();
    const first = $("#f-title") ?? $("#tags input[type=text]");
    first?.focus();
    first?.select();
  } else if (e.key === "ArrowLeft") {
    e.preventDefault();
    ($("#groups .on") ?? $("#groups a"))?.focus();
  }
});

// ---- suggestions
let box;
let target;
let picked = -1;
const suggesting = ["genre", "artist", "album_artist", "album", "composer", "remixer"];
// only the last of several values is completed
const several = (input) => ["f.genre", "f.artist", "f.album_artist", "f.composer", "f.remixer"].includes(input.name);
const part = (input) => (several(input) ? input.value.split(";").at(-1) : input.value).trim();
function closeSuggestions() {
  if (box) box.hidden = true;
  target?.setAttribute("aria-expanded", "false");
  picked = -1;
}
async function suggest(input) {
  const field = input.name.slice(2);
  const q = part(input);
  if (!suggesting.includes(field) || !q) return closeSuggestions();
  const found = await (await fetch(base + "/files/suggest?" + new URLSearchParams({ field, q }))).json();
  if (document.activeElement !== input || part(input) !== q) return;
  const list = found.filter((v) => v !== q);
  if (!list.length) return closeSuggestions();
  box ??= Object.assign(document.createElement("ul"), { id: "suggestions", role: "listbox" });
  box.replaceChildren(...list.map((v, i) => {
    const li = Object.assign(document.createElement("li"), { textContent: v, id: "s-" + i });
    li.setAttribute("role", "option");
    // before the input loses the focus
    li.addEventListener("mousedown", (e) => { e.preventDefault(); take(input, v); });
    return li;
  }));
  target = input;
  input.after(box);
  input.setAttribute("role", "combobox");
  input.setAttribute("aria-controls", "suggestions");
  input.setAttribute("aria-expanded", "true");
  box.hidden = false;
  picked = -1;
}
function take(input, value) {
  const parts = several(input) ? input.value.split(";").slice(0, -1).map((v) => v.trim()) : [];
  input.value = [...parts, value].join("; ");
  closeSuggestions();
  input.dispatchEvent(new Event("change", { bubbles: true }));
}
// what does not belong in a field gets a note, but can be saved
function check(input) {
  const note = input.dataset?.pattern && document.getElementById(input.getAttribute("aria-describedby"));
  if (!note) return;
  const text = input.value.trim();
  const fits = (v) => new RegExp("^(?:" + input.dataset.pattern + ")$", "i").test(v);
  note.hidden = !text || fits(text) || text.split(";").map((v) => v.trim()).filter(Boolean).every(fits);
}
// a new field can have a list to choose from
let naming;
async function named(input) {
  const name = input.value.trim();
  const place = $("#new-value");
  clearTimeout(naming);
  naming = setTimeout(async () => {
    const html = name ? await (await fetch(base + "/files/field?" + new URLSearchParams({ name }))).text() : "";
    if (!place.isConnected || input.value.trim() !== name || !html) return;
    const old = $("[name='new.value']", place);
    const focused = document.activeElement === old;
    const typed = old.value;
    place.innerHTML = html;
    const now = $("[name='new.value']", place);
    now.setAttribute("aria-label", old.getAttribute("aria-label"));
    now.value = typed;
    if (now.value !== typed) now.value = "";
    check(now);
    if (focused) now.focus();
  }, 200);
}
browser.addEventListener("input", (e) => {
  if (!e.target.closest("#tags")) return;
  check(e.target);
  if (e.target.id === "new-name") named(e.target).catch(() => {});
  const color = e.target.closest(".color");
  if (color) {
    const [picker, text] = $$("input", color);
    // as it was written before: with # or without it, in small letters or not
    if (e.target === picker) {
      const like = text.defaultValue;
      const value = /[A-F]/.test(like) ? picker.value.toUpperCase() : picker.value;
      text.value = like.startsWith("#") ? value : value.slice(1);
      changed(text);
    } else if (/^#?[0-9a-f]{6}$/i.test(text.value)) picker.value = "#" + text.value.replace("#", "").toLowerCase();
  }
  if (/^[fx]\./.test(e.target.name)) changed(e.target);
  if (e.target.name.startsWith("new.")) {
    e.target.closest(".field").classList.toggle("changed", !!$("#tags [name='new.value']").value);
    dirty = !!$("#tags .changed");
  }
  if (e.target.name.startsWith("f.")) suggest(e.target).catch(closeSuggestions);
});
browser.addEventListener("change", (e) => /^[fx]\./.test(e.target.name ?? "") && changed(e.target));
browser.addEventListener("focusout", closeSuggestions);
browser.addEventListener("keydown", (e) => {
  if (!box || box.hidden || e.target !== target) return;
  const all = $$("li", box);
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    e.stopPropagation();
    picked = (picked + (e.key === "ArrowDown" ? 1 : -1) + all.length + (picked < 0 && e.key === "ArrowUp" ? 1 : 0)) % all.length;
    all.forEach((li, i) => li.setAttribute("aria-selected", i === picked));
    all[picked].scrollIntoView({ block: "nearest" });
    target.setAttribute("aria-activedescendant", "s-" + picked);
  } else if ((e.key === "Enter" && !command(e) && picked >= 0) || (e.key === "Tab" && picked >= 0)) {
    if (e.key === "Enter") e.preventDefault();
    e.stopPropagation();
    take(target, all[picked].textContent);
  }
});

// ---- editing
function changed(input) {
  const field = input.closest(".field");
  const same = $(`[name^="f."]`, field).value === $(`[name^="o."]`, field).value;
  field.classList.toggle("changed", !same || !!$(`[name^="x."]:checked`, field));
  dirty = !!$("#tags .changed");
}
const post = async (url, form) => {
  const r = await fetch(url, { method: "POST", body: new URLSearchParams(form), headers: { accept: "application/json" } });
  return r.json();
};
async function finished(run, title) {
  let since;
  for (let i = 0; ; i++) {
    const o = await (await fetch(base + "/files/outcome?run=" + run)).json();
    if (!o.busy) return o;
    // the time it takes counts from the first file that is written
    if (!o.file || o.waiting || !since?.file) since = { time: Date.now(), at: o.at, file: o.file };
    // what is quick needs no message
    if (i > 3) working(title, o, since);
    await new Promise((r) => setTimeout(r, i < 10 ? 60 : 400));
  }
}
async function refresh() {
  const chosen = ids();
  const keep = $("#list").scrollTop;
  const focus = document.activeElement?.id;
  shown = "";
  const url = new URL(location.href);
  url.searchParams.delete("file");
  await go(url.href, false);
  for (const r of rows()) mark(r, chosen.includes(r.dataset.file));
  $("#list").scrollTop = keep;
  if (current) setCursor(current);
  // files may have left the list, for example after a new genre
  await load(chosen);
  if (focus) document.getElementById(focus)?.focus({ preventScroll: true });
}
async function save(then) {
  const form = $("#tags");
  if (!form || saving) return;
  if (!dirty) return then?.();
  if (!form.reportValidity()) return;
  saving = true;
  closeSuggestions();
  try {
    const data = new FormData(form);
    data.set("action", "save");
    const answer = await post(base + "/files/change", data);
    if (answer.error) return toast(answer.error);
    dirty = false;
    const o = await finished(answer.run, _("Saving"));
    await refresh();
    const undo = [_("Undo"), async () => {
      await post(base + "/changes/" + answer.run, { action: "undo" }).catch(() => {});
      const back = await finished(answer.run, _("Restoring"));
      await refresh();
      toast(back.done ? _("Not everything could be restored: {}", back.messages.join(" ")) : _("Restored."));
    }];
    if (o.failed) toast(_("{} not changed. {}", o.failed, o.messages.join(" ")), o.done ? [undo] : [], true);
    else toast(_("Saved.|{} files saved.", o.done), [undo]);
    await then?.();
  } catch {
    toast(_("The server is not reachable."));
  } finally {
    saving = false;
  }
}
// ---- the name of the file
async function rename(data) {
  if (saving) return;
  saving = true;
  try {
    const answer = await post(base + "/files/rename", data);
    if (answer.error) return toast(answer.error);
    const o = await finished(answer.run, _("Renaming"));
    if (o.failed) {
      await refresh();
      return toast(o.messages.join(" "), [], true);
    }
    await follow(answer.file);
    toast(_("Renamed."), [[_("Undo"), async () => {
      await post(base + "/changes/" + answer.run, { action: "undo" }).catch(() => {});
      const back = await finished(answer.run, _("Restoring"));
      await follow(back.done ? answer.file : data.get("file"));
      toast(back.done ? _("Not everything could be restored: {}", back.messages.join(" ")) : _("Restored."));
    }]]);
  } catch {
    toast(_("The server is not reachable."));
  } finally {
    saving = false;
  }
}
// the list anew, with the file under its new name
async function follow(id) {
  const url = new URL(location.href);
  url.searchParams.delete("file");
  const keep = $("#list").scrollTop;
  // a new name can be on another page
  await go(url.href, false, "", false, id);
  $("#list").scrollTop = keep;
  for (const r of rows()) mark(r, r.dataset.file === id);
  anchor = id;
  setCursor(id);
  await load([id]);
  list().focus({ preventScroll: true });
}
browser.addEventListener("toggle", (e) => {
  if (e.target.id !== "rename-box") return;
  const input = $("#new-file-name");
  if (e.target.open) {
    input.focus();
    input.select();
  } else input.value = input.defaultValue;
}, true);

browser.addEventListener("submit", async (e) => {
  if (e.target.matches("form[data-go]")) {
    e.preventDefault();
    return submitSearch(e.target, true);
  }
  if (e.target.id === "rename") {
    e.preventDefault();
    const data = new FormData(e.target);
    return guarded(() => rename(data));
  }
  if (e.target.id !== "tags") return;
  e.preventDefault();
  // Enter in a field saves
  const action = e.submitter?.value ?? "save";
  if (action === "save" || !e.submitter) return save();
  const data = new FormData(e.target);
  if (e.submitter.hasAttribute("data-fill")) {
    const answer = await post(base + "/files/name", data);
    if (answer.error) return toast(answer.error);
    for (const [name, values] of Object.entries(answer.values)) {
      const input = document.getElementById("f-" + name);
      if (!input) continue;
      input.value = values.join("; ");
      check(input);
      changed(input);
    }
    return toast(_("Filled in, not saved yet."));
  }
  data.set("action", action);
  // places come from what is saved
  if (action === "sort") return guarded(() => preview(data));
  return preview(data);
});
async function preview(data) {
  const answer = await post(base + "/files/change", data);
  if (answer.error) return toast(answer.error);
  if (answer.applied) {
    // added to a playlist: nothing here changes
    const o = await finished(answer.run, _("Saving"));
    if (o.failed) return toast(o.messages.join(" "), [], true);
    await load(ids());
    const undo = async () => {
      await post(base + "/changes/" + answer.run, { action: "undo" }).catch(() => {});
      await finished(answer.run, _("Restoring"));
      toast(_("Undone."));
    };
    return toast(_("Added to the playlist."), [[_("Undo"), undo], [_("Show playlists"), () => (location.href = base + "/playlists")]]);
  }
  dirty = false;
  location.href = base + "/changes/" + answer.run;
}

// ---- columns
const standard = ["aartist", "disc", "length", "cover", "added"];
function columns() {
  let off = standard;
  try {
    off = JSON.parse(localStorage.getItem("columns")) ?? standard;
  } catch { /* private window */ }
  for (const b of $$("[data-column]")) {
    b.checked = !off.includes(b.dataset.column);
    $("#files")?.classList.toggle("no-" + b.dataset.column, !b.checked);
  }
}
browser.addEventListener("change", (e) => {
  if (!e.target.dataset.column) return;
  const off = $$("[data-column]").filter((b) => !b.checked).map((b) => b.dataset.column);
  try {
    localStorage.setItem("columns", JSON.stringify(off));
  } catch { /* private window */ }
  for (const b of $$("[data-column]")) $("#files")?.classList.toggle("no-" + b.dataset.column, !b.checked);
});
document.addEventListener("click", (e) => {
  for (const d of $$(".columns-menu[open]")) if (!d.contains(e.target)) d.open = false;
});

function start() {
  $("#count").dataset.all = $("#count").textContent;
  columns();
  $("#select")?.removeAttribute("hidden");
  const first = selected()[0]?.dataset.file;
  if (first) {
    anchor = first;
    setCursor(first);
  }
  shown = ids().join("\n");
}
start();
