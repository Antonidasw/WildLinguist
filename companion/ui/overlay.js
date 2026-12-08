// The translation overlay: new chat lines appear at once (with what the
// local glossary knows), and their Chinese follows when the AI answers.
"use strict";

const MAX_LINES = 40;
const lines = $("#lines");
const byId = new Map();
let fadeSeconds = 45;
let translating = false;
let pauseHotkey = "";

function apply(state) {
  const overlay = state.settings.overlay;
  document.body.style.setProperty("--size", `${overlay.font_size}px`);
  document.body.classList.toggle("locked", overlay.locked);
  document.body.classList.toggle("no-original", !overlay.show_original);
  fadeSeconds = overlay.fade_seconds;
  pauseHotkey = state.settings.pause_hotkey;
  setTranslating(state.translating);
}

function setTranslating(on) {
  translating = on;
  const state = $("#state");
  const hotkey = pauseHotkey ? `（${hotkeyLabel(pauseHotkey)}）` : "";
  state.textContent = on ? "翻译中" : `已暂停${hotkey}`;
  state.classList.toggle("paused", !on);
  $("#pause").textContent = on ? "暂停" : "继续";
}

function originalLine(line) {
  const parts = [];
  if (line.channel) parts.push(`[${line.channel}] `);
  const node = el("div", { class: "orig" });
  if (parts.length) node.append(parts.join(""));
  if (line.author) node.append(el("span", { class: "who", text: line.author }), "：");
  node.append(line.body);
  return node;
}

function hintText(hints) {
  return hints.map((h) => `${h.en}=${h.zh}`).join("  ");
}

function add(line) {
  const zh = el("div", { class: "zh pending" });
  zh.append("翻译中…");
  if (line.hints.length) zh.append("  ", el("span", { class: "hint", text: hintText(line.hints) }));
  const node = el("div", { class: "line" }, [originalLine(line), zh]);
  node.dataset.at = String(Date.now());
  lines.append(node);
  byId.set(line.id, { node, zh, hints: line.hints });
  while (lines.children.length > MAX_LINES) {
    const first = lines.firstElementChild;
    for (const [id, entry] of byId) if (entry.node === first) byId.delete(id);
    first.remove();
  }
  document.body.classList.add("has-lines");
  scrollDown();
}

function scrollDown() {
  lines.scrollTop = lines.scrollHeight;
}

function translated(items) {
  for (const { id, zh } of items) {
    const entry = byId.get(id);
    if (!entry) continue;
    if (!zh) {
      // Nothing to translate after all (Chinese, or misread text).
      entry.node.remove();
      byId.delete(id);
      continue;
    }
    entry.zh.className = "zh";
    entry.zh.textContent = zh;
    // Shown from now on, so it fades from now.
    entry.node.dataset.at = String(Date.now());
  }
  scrollDown();
}

function failed({ ids, error }) {
  for (const id of ids) {
    const entry = byId.get(id);
    if (!entry) continue;
    entry.zh.className = "zh failed";
    entry.zh.textContent = "没翻成：" + error;
    if (entry.hints.length) entry.zh.append("  ", el("span", { class: "hint", text: hintText(entry.hints) }));
  }
}

function status({ text, level }) {
  const node = $("#status");
  node.textContent = text;
  node.className = text ? (level === "info" ? "info" : "") : "hidden";
}

// Old lines fade out, then go.
setInterval(() => {
  if (!fadeSeconds) return;
  const now = Date.now();
  for (const node of [...lines.children]) {
    const age = (now - Number(node.dataset.at)) / 1000;
    if (age > fadeSeconds + 3) {
      for (const [id, entry] of byId) if (entry.node === node) byId.delete(id);
      node.remove();
    } else if (age > fadeSeconds) {
      node.classList.add("faded");
    }
  }
  document.body.classList.toggle("has-lines", lines.children.length > 0);
}, 1000);

$("#pause").addEventListener("click", () => invoke("set_translation", { on: !translating }));
$("#lock").addEventListener("click", () => invoke("set_overlay_lock", { locked: true }));
$("#close").addEventListener("click", () => invoke("close_overlay"));
$("#clear").addEventListener("click", () => {
  lines.replaceChildren();
  byId.clear();
  document.body.classList.remove("has-lines");
});

listen("chat-lines", (items) => items.forEach(add));
listen("chat-translated", translated);
listen("chat-failed", failed);
listen("status", status);
listen("state-changed", apply);
listen("translating-changed", setTranslating);

invoke("get_state").then(apply);
