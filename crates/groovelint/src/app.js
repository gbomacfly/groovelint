// Live progress of a scan. The page reloads once it is finished.
const status = document.getElementById("scan");
let edited = false;
document.addEventListener("input", () => (edited = true));
// a run of changes that is not finished yet
const progress = document.getElementById("progress");
let running = status?.dataset.running === "true";

async function poll() {
  try {
    const s = await (await fetch("/status")).json();
    status.textContent = s.text;
    if (progress) {
      const run = Number(progress.dataset.run);
      if (!s.pending.includes(run)) return location.reload();
      if (s.run === run) progress.textContent = s.text;
    }
    if (running && !s.running) {
      // never throw away something typed or ticked
      const typing = document.activeElement?.matches("input, textarea, select") || edited;
      if (!typing) return location.reload();
    }
    running = s.running;
  } catch {
    status.textContent = "Server not reachable";
  }
  setTimeout(poll, running ? 1000 : 15000);
}
if (status) setTimeout(poll, running ? 500 : 15000);

// a missing cover should not leave a broken image
for (const img of document.querySelectorAll("img.cover")) {
  const hide = () => img.remove();
  if (img.complete && !img.naturalWidth) hide();
  img.addEventListener("error", hide);
}
