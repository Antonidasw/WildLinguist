// Drag a frame over the screen; only what is inside it will be read.
"use strict";

const box = $("#box");
const panel = $("#panel");
const nameInput = $("#name");
let start = null;
let rect = null;

function place(node, r) {
  node.style.left = `${r.x}px`;
  node.style.top = `${r.y}px`;
  node.style.width = `${r.width}px`;
  node.style.height = `${r.height}px`;
}

function normalized(a, b) {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    width: Math.abs(a.x - b.x),
    height: Math.abs(a.y - b.y),
  };
}

function showPanel() {
  panel.classList.remove("hidden");
  $("#error").classList.add("hidden");
  // Below the frame if there is room, else above it, else inside.
  const width = panel.offsetWidth;
  const height = panel.offsetHeight;
  let top = rect.y + rect.height + 30;
  if (top + height > window.innerHeight - 8) top = rect.y - height - 10;
  if (top < 8) top = rect.y + 8;
  const left = Math.max(8, Math.min(rect.x, window.innerWidth - width - 8));
  panel.style.top = `${top}px`;
  panel.style.left = `${left}px`;
  nameInput.focus();
  nameInput.select();
}

function redo() {
  rect = null;
  box.classList.add("hidden");
  panel.classList.add("hidden");
}

document.addEventListener("mousedown", (event) => {
  if (event.button !== 0 || panel.contains(event.target)) return;
  redo();
  start = { x: event.clientX, y: event.clientY };
  rect = { ...start, width: 0, height: 0 };
  place(box, rect);
  box.classList.remove("hidden");
});

document.addEventListener("mousemove", (event) => {
  if (!start) return;
  rect = normalized(start, { x: event.clientX, y: event.clientY });
  place(box, rect);
  $("#size").textContent = `${Math.round(rect.width)} × ${Math.round(rect.height)}`;
});

document.addEventListener("mouseup", () => {
  if (!start) return;
  start = null;
  if (!rect || rect.width < 40 || rect.height < 20) {
    redo();
    return;
  }
  showPanel();
});

panel.addEventListener("submit", async (event) => {
  event.preventDefault();
  if (!rect) return;
  try {
    await invoke("picker_done", { ...rect, name: nameInput.value });
  } catch (error) {
    const node = $("#error");
    node.textContent = errorText(error);
    node.classList.remove("hidden");
  }
});

$("#redo").addEventListener("click", redo);
$("#cancel").addEventListener("click", () => invoke("picker_cancel"));
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") invoke("picker_cancel");
});

invoke("picker_info").then((info) => {
  nameInput.value = info.name;
  for (const region of info.regions) {
    const old = el("div", { class: "old" + (region.id === info.editing ? " editing" : "") }, [
      el("span", { text: region.id === info.editing ? `${region.name}（重新框选）` : region.name }),
    ]);
    place(old, region);
    $("#existing").append(old);
  }
});
