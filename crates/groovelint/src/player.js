// Listening to files at the bottom of the page. Goes on while the file browser changes.
"use strict";
(() => {
  document.documentElement.classList.add("plays");
  const make = (name, props = {}, ...inside) => {
    const e = Object.assign(document.createElement(name), props);
    e.append(...inside);
    return e;
  };
  const button = (text, label, action, className = "") => {
    const b = make("button", { type: "button", textContent: text, title: label, className });
    b.setAttribute("aria-label", label);
    b.addEventListener("click", action);
    return b;
  };
  const time = (s) => {
    s = Math.floor(s || 0);
    const rest = `${String(Math.floor(s / 60) % 60).padStart(s < 3600 ? 1 : 2, "0")}:${String(s % 60).padStart(2, "0")}`;
    return s < 3600 ? rest : `${Math.floor(s / 3600)}:${rest}`;
  };
  const stored = (name, value) => {
    try {
      if (value !== undefined) localStorage.setItem(name, value);
      return localStorage.getItem(name);
    } catch { return null; /* private window */ }
  };

  let bar;
  let file = "";
  let start = 0; // where to begin once the file is known
  let song; // the track of a cue sheet that is playing
  const audio = new Audio();
  audio.preload = "metadata";
  const volume = Number(stored("volume") ?? 1);
  audio.volume = volume >= 0 && volume <= 1 ? volume : 1;

  const all = () => [...document.querySelectorAll("[data-play]")];
  const skip = (seconds) => {
    if (!Number.isFinite(audio.duration)) return;
    // not into the end, which would start the next file
    audio.currentTime = Math.max(0, Math.min(audio.currentTime + seconds, audio.duration - 0.5));
  };
  const neighbour = (by) => {
    // a file can be on the page twice, in its row and at its tags
    const names = [...new Set(all().map((b) => b.dataset.play))];
    const at = names.indexOf(file);
    const next = at < 0 ? undefined : names[at + by];
    return next && all().find((b) => b.dataset.play === next);
  };
  // tracks inside the file, from its cue sheet
  const songs = () => all().filter((b) => b.dataset.play === file && b.dataset.from);
  const songAt = () => songs().findLast((b) => Number(b.dataset.from) <= audio.currentTime + 0.05);
  const go = (by) => {
    const inside = songs();
    const other = inside[inside.indexOf(songAt()) + by];
    if (inside.length && other && !audio.ended) {
      audio.currentTime = Number(other.dataset.from);
      return true;
    }
    const next = neighbour(by);
    if (next) play(next);
    return !!next;
  };

  function build() {
    const seek = make("input", { type: "range", min: 0, max: 0, step: "any", value: 0, className: "seek" });
    seek.setAttribute("aria-label", _("Position"));
    const loud = make("input", { type: "range", min: 0, max: 1, step: 0.05, value: audio.volume, className: "loud", title: _("Volume") });
    loud.setAttribute("aria-label", _("Volume"));
    const on = make("input", { type: "checkbox", checked: stored("play-on") !== "no" });
    const at = make("span", { className: "muted", textContent: "0:00" });
    const end = make("span", { className: "muted" });
    const title = make("strong");
    const artist = make("span", { className: "muted" });
    const toggle = button("▶\uFE0E", _("Play"), () => (audio.paused ? audio.play().catch(() => {}) : audio.pause()), "primary");
    bar = make("section", { id: "player" },
      make("div", { className: "what" }, title, artist),
      make("div", { className: "keys" },
        button("⏮\uFE0E", _("Previous file"), () => go(-1), "side"),
        button("−10 s", _("10 seconds back"), () => skip(-10)),
        toggle,
        button("+10 s", _("10 seconds ahead"), () => skip(10)),
        button("+30 s", _("30 seconds ahead"), () => skip(30)),
        button("⏭\uFE0E", _("Next file"), () => go(1), "side")),
      make("div", { className: "where" }, at, seek, end),
      make("label", { className: "check on", title: _("Start the next file of the list at the end") }, on, make("span", { textContent: _("Play on") })),
      loud,
      button("✕\uFE0E", _("Close"), close, "close"));
    bar.setAttribute("aria-label", _("Player"));
    Object.assign(bar, { title_: title, artist_: artist });
    let dragging = false;
    seek.addEventListener("input", () => { dragging = true; at.textContent = time(seek.value); });
    seek.addEventListener("change", () => { dragging = false; audio.currentTime = seek.value; });
    loud.addEventListener("input", () => { audio.volume = loud.value; stored("volume", loud.value); });
    on.addEventListener("change", () => stored("play-on", on.checked ? "yes" : "no"));
    audio.addEventListener("timeupdate", () => {
      const now = songAt();
      if (now !== song) {
        song = now;
        if (now) show(now.dataset);
        marks();
      }
      if (dragging) return;
      seek.value = audio.currentTime;
      at.textContent = time(audio.currentTime);
    });
    audio.addEventListener("durationchange", () => {
      const known = Number.isFinite(audio.duration);
      seek.max = known ? audio.duration : 0;
      if (known && start) audio.currentTime = start;
      start = 0;
      end.textContent = known ? time(audio.duration) : "";
    });
    const state = () => {
      toggle.textContent = audio.paused ? "▶\uFE0E" : "⏸\uFE0E";
      toggle.title = audio.paused ? _("Play") : _("Pause");
      toggle.setAttribute("aria-label", toggle.title);
      marks();
    };
    audio.addEventListener("play", state);
    audio.addEventListener("pause", state);
    audio.addEventListener("ended", () => on.checked && go(1));
    audio.addEventListener("error", () => {
      if (file) artist.textContent = _("This browser cannot play this file, or it is gone.");
      state();
    });
    document.body.append(bar);
    const media = navigator.mediaSession;
    for (const [name, action] of [
      ["previoustrack", () => go(-1)],
      ["nexttrack", () => go(1)],
      ["seekbackward", () => skip(-10)],
      ["seekforward", (d) => skip(d.seekOffset || 30)],
    ]) {
      try { media?.setActionHandler(name, action); } catch { /* unknown there */ }
    }
  }
  // which file of the page is playing
  function marks() {
    for (const b of all()) {
      const on = b.dataset.play === file && !audio.paused && (!b.dataset.from || b === song);
      b.classList.toggle("on", on);
      b.textContent = on ? "⏸\uFE0E" : "▶\uFE0E";
    }
  }
  function show({ title, artist = "" }) {
    bar.title_.textContent = title;
    bar.artist_.textContent = artist;
    if (!navigator.mediaSession || !window.MediaMetadata) return;
    const at = file.indexOf(":");
    const q = new URLSearchParams({ lib: file.slice(0, at), path: file.slice(at + 1) });
    const artwork = [{ src: `${base}/thumb?${q}&large=1`, type: "image/jpeg" }];
    navigator.mediaSession.metadata = new MediaMetadata({ title, artist, artwork });
  }
  function play(b) {
    const from = b.dataset.from;
    if (b.dataset.play === file && !audio.error && from && b !== song) {
      audio.currentTime = Number(from);
      return audio.play().catch(() => {});
    }
    if (b.dataset.play === file && !audio.error) {
      return audio.paused ? audio.play().catch(() => {}) : audio.pause();
    }
    if (!bar) build();
    file = b.dataset.play;
    const at = file.indexOf(":");
    const q = new URLSearchParams({ lib: file.slice(0, at), path: file.slice(at + 1) });
    bar.hidden = false;
    document.documentElement.classList.add("playing");
    song = undefined;
    start = Number(from || 0);
    show(b.dataset);
    audio.src = base + "/listen?" + q;
    audio.play().catch(() => {});
    marks();
  }
  function close() {
    file = "";
    audio.pause();
    audio.removeAttribute("src");
    audio.load();
    bar.hidden = true;
    document.documentElement.classList.remove("playing");
    marks();
  }

  // before the file browser takes the click for a selection
  addEventListener("click", (e) => {
    const b = e.target.closest?.("[data-play]");
    if (!b) return;
    e.preventDefault();
    e.stopPropagation();
    play(b);
  }, true);
  addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.target.matches?.("input:not([type=checkbox]), textarea, select")) return;
    if (e.key.toLowerCase() === "p") {
      const row = document.querySelector("#files tr.cursor [data-play]");
      if (row) play(row);
      else if (file) audio.paused ? audio.play().catch(() => {}) : audio.pause();
    } else if (file && e.code === "Period") skip(e.shiftKey ? 30 : 10);
    else if (file && e.code === "Comma") skip(-10);
  });
  // the file browser replaces its lists
  const browser = document.getElementById("browser");
  if (browser) new MutationObserver(() => file && marks()).observe(browser, { childList: true });
})();
