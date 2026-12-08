// The translation overlay: a chat line appears once its Chinese is there, so
// that what is already shown does not jump about.
"use strict";

const MAX_LINES = 40;
const lines = $("#lines");
const byId = new Map();
let fadeSeconds = 45;
let translating = false;
let pauseHotkey = "";
let mode = "full";
const MODES = { full: "全翻译", assist: "AI 辅助", dictionary: "词典辅助" };

function apply(state) {
  const overlay = state.settings.overlay;
  document.body.style.setProperty("--size", `${overlay.font_size}px`);
  document.body.classList.toggle("locked", overlay.locked);
  document.body.classList.toggle("no-original", !overlay.show_original);
  fadeSeconds = overlay.fade_seconds;
  pauseHotkey = state.settings.pause_hotkey;
  mode = state.settings.mode;
  $("#mode").textContent = MODES[mode];
  setTranslating(state.translating);
}

function setTranslating(on) {
  translating = on;
  const state = $("#state");
  const hotkey = pauseHotkey ? `（${hotkeyLabel(pauseHotkey)}）` : "";
  state.textContent = on ? "运行中" : `已暂停${hotkey}`;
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

// New lines wait here for their translation.
function add(line) {
  byId.set(line.id, line);
}

function show(line, text) {
  // Who said it goes before the Chinese, unless the original above has it
  // (overlay.css). Chinese is shown as it is, once, with no original.
  const zh = el("div", { class: "zh" });
  if (line.keyword) zh.append(el("span", { class: "keyword", text: line.keyword }));
  if (line.author) zh.append(el("span", { class: "who", text: `${line.author}：` }));
  zh.append(text);
  const asIs = text === line.body;
  const node = el("div", { class: "line" + (asIs ? " as-is" : "") + (line.keyword ? " hit" : "") }, asIs ? [zh] : [originalLine(line), zh]);
  node.dataset.at = String(Date.now());
  lines.append(node);
  while (lines.children.length > MAX_LINES) lines.firstElementChild.remove();
  document.body.classList.add("has-lines");
}

function scrollDown() {
  lines.scrollTop = lines.scrollHeight;
}

function translated(items) {
  let shown = false;
  for (const { id, zh } of items) {
    const line = byId.get(id);
    byId.delete(id);
    if (!line) continue;
    // No Chinese: nothing to explain, or misread text. What the player
    // watches for is shown anyway.
    if (!zh && !line.keyword) continue;
    show(line, zh || line.body);
    shown = true;
  }
  if (shown) scrollDown();
}

// Why is in the status line (see note_result in lib.rs).
function failed({ ids }) {
  for (const id of ids) {
    const line = byId.get(id);
    byId.delete(id);
    if (line && line.keyword) show(line, line.body);
  }
  scrollDown();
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
      node.remove();
    } else if (age > fadeSeconds) {
      node.classList.add("faded");
    }
  }
  document.body.classList.toggle("has-lines", lines.children.length > 0);
}, 1000);

$("#pause").addEventListener("click", () => invoke("set_translation", { on: !translating }));
$("#mode").addEventListener("click", () => {
  const ids = Object.keys(MODES);
  invoke("set_mode", { mode: ids[(ids.indexOf(mode) + 1) % ids.length] });
});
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
