// The order of a playlist: by dragging, or with buttons.
"use strict";
(() => {
  const list = document.getElementById("entries");
  const inputs = list ? [...list.querySelectorAll(".at")] : [];
  if (!inputs.length) return;
  let changed = false;
  let leaving = false;
  const number = () => {
    [...list.children].forEach((li, i) => (li.querySelector(".at").value = i + 1));
    changed = true;
  };
  for (const input of inputs) {
    const li = input.closest("li");
    input.type = "hidden";
    const move = (text, label, by) => {
      const b = Object.assign(document.createElement("button"), { type: "button", textContent: text, title: label });
      b.setAttribute("aria-label", label);
      b.addEventListener("click", () => {
        const other = by < 0 ? li.previousElementSibling : li.nextElementSibling;
        if (!other) return;
        by < 0 ? other.before(li) : other.after(li);
        number();
        b.focus();
      });
      return b;
    };
    const span = document.createElement("span");
    span.className = "moves";
    span.append(move("↑", _("Up"), -1), move("↓", _("Down"), 1));
    li.prepend(span);
    li.draggable = true;
  }
  let dragged;
  list.addEventListener("dragstart", (e) => {
    dragged = e.target.closest?.("li");
    // text in fields and links can still be dragged
    if (e.target !== dragged) return (dragged = undefined);
    e.dataTransfer.effectAllowed = "move";
    dragged.classList.add("dragged");
  });
  list.addEventListener("dragover", (e) => {
    const over = e.target.closest("li");
    if (!dragged || !over) return;
    e.preventDefault();
    if (over === dragged) return;
    const { top, height } = over.getBoundingClientRect();
    e.clientY < top + height / 2 ? over.before(dragged) : over.after(dragged);
  });
  list.addEventListener("dragend", () => {
    dragged?.classList.remove("dragged");
    if (dragged) number();
    dragged = undefined;
  });
  list.addEventListener("change", () => (changed = true));
  document.getElementById("list-form").addEventListener("submit", () => (leaving = true));
  addEventListener("beforeunload", (e) => changed && !leaving && e.preventDefault());
})();
