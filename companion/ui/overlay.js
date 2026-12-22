// The overlay. Reading chat, a line appears once its Chinese is there, so
// that what is already shown does not jump about. In 词典辅助 it is a box to
// look words up in instead, and no chat is read.
"use strict";

const MAX_LINES = 40;
const lines = $("#lines");
const results = $("#results");
const query = $("#query");
const byId = new Map();
let fadeSeconds = 45;
let translating = false;
let pauseHotkey = "";
let mode = "full";
const MODES = { full: "全翻译", assist: "AI 辅助", dictionary: "词典辅助" };
const KINDS = { slang: "黑话", item: "物品", spell: "法术", npc: "NPC", zone: "地名", name: "名字", word: "词典" };

const isLookup = () => mode === "dictionary";

function apply(state) {
  const overlay = state.settings.overlay;
  const wasLookup = isLookup();
  mode = state.settings.mode;
  document.body.style.setProperty("--size", `${overlay.font_size}px`);
  // The lookup box takes clicks and typing, so it is never locked.
  document.body.classList.toggle("locked", overlay.locked && !isLookup());
  document.body.classList.toggle("no-original", !overlay.show_original);
  document.body.classList.toggle("lookup", isLookup());
  fadeSeconds = overlay.fade_seconds;
  pauseHotkey = state.settings.pause_hotkey;
  $("#mode").textContent = MODES[mode];
  const lock = $("#lock");
  lock.disabled = isLookup();
  lock.title = isLookup()
    ? "查词时覆盖层要能点、能打字，所以不能锁定"
    : "锁定：鼠标点得穿，拖不动。解锁在菜单栏图标里。";
  const pause = $("#pause");
  pause.disabled = isLookup();
  pause.title = isLookup() ? "词典辅助不读聊天" : "暂停 / 继续翻译";
  $("#empty").textContent = isLookup()
    ? "输入英文单词、缩写或中文。先查游戏黑话和游戏里的名字，再查通用词典。不用 AI，不联网。点一条复制英文。"
    : "框选区域里有新的英文聊天时，翻译或说明会出现在这里。";
  setTranslating(state.translating);
  if (isLookup() && !wasLookup) focusQuery();
}

function setTranslating(on) {
  translating = on;
  const state = $("#state");
  const hotkey = pauseHotkey ? `（${hotkeyLabel(pauseHotkey)}）` : "";
  if (isLookup()) {
    state.textContent = hotkey ? `查词${hotkey}` : "查词";
    state.classList.remove("paused");
  } else {
    state.textContent = on ? "运行中" : `已暂停${hotkey}`;
    state.classList.toggle("paused", !on);
  }
  $("#pause").textContent = on || isLookup() ? "暂停" : "继续";
  updateEmpty();
}

function updateEmpty() {
  const has = isLookup() ? query.value.trim() !== "" : lines.children.length > 0;
  document.body.classList.toggle("has-lines", has);
}

// Reading chat. -----------------------------------------------------------

// A colour read off the game's chat window, as a style.
const colored = (color) => (color ? `color: ${color}` : null);

// "[频道] [名字]：" as the game's chat window shows it, in its colours, so the
// line is easy to find there.
function speaker(line) {
  if (!line.channel && !line.author) return null;
  return el("span", { class: "speaker" }, [
    line.channel ? el("span", { class: "chan", style: colored(line.channel_color), text: `[${line.channel}] ` }) : null,
    line.author ? el("span", { class: "who", style: colored(line.author_color), text: `[${line.author}]` }) : null,
    line.author ? "：" : null,
  ]);
}

// Text with its [links] in the colours of the game's links, in order: the
// translation keeps them one for one. If it did not (a link dropped or
// added), no colours rather than the wrong ones.
function withLinks(text, colors) {
  const parts = text.split(/([\[【［〔][^\]】］〕]*[\]】］〕])/).filter(Boolean);
  const isLink = (part) => /^[\[【［〔]/.test(part) && /[\]】］〕]$/.test(part);
  const links = parts.filter(isLink).length;
  const known = colors && colors.length === links ? colors : [];
  let next = 0;
  return parts.map((part) => (isLink(part) ? el("span", { class: "link", style: colored(known[next++]), text: part }) : part));
}

function originalLine(line) {
  return el("div", { class: "orig" }, [speaker(line), ...withLinks(line.body, line.link_colors)]);
}

// New lines wait here for their translation.
function add(line) {
  byId.set(line.id, line);
}

function show(line, text) {
  const asIs = text === line.body;
  const hit = line.keyword ? " hit" : "";
  const keyword = line.keyword ? el("span", { class: "keyword", text: line.keyword }) : null;
  let node;
  if (asIs) {
    // Chinese, or a line shown for its keyword: as it is, once.
    const zh = el("div", { class: "zh" }, [keyword, speaker(line), ...withLinks(text, line.link_colors)]);
    node = el("div", { class: "line as-is" + hit }, [zh]);
  } else if (mode === "assist") {
    // The message itself, and under it what it means and how it is meant.
    const original = originalLine(line);
    if (keyword) original.prepend(keyword);
    node = el("div", { class: "line assist" + hit }, [original, el("div", { class: "note", text: text })]);
  } else {
    // Who said it goes before the Chinese, unless the original above has it
    // (overlay.css).
    const zh = el("div", { class: "zh" }, [keyword, speaker(line), ...withLinks(text, line.link_colors)]);
    node = el("div", { class: "line" + hit }, [originalLine(line), zh]);
  }
  node.dataset.at = String(Date.now());
  lines.append(node);
  while (lines.children.length > MAX_LINES) lines.firstElementChild.remove();
  updateEmpty();
}

function scrollDown() {
  lines.scrollTop = lines.scrollHeight;
}

function translated(items) {
  let shown = false;
  for (const { id, zh } of items) {
    const line = byId.get(id);
    byId.delete(id);
    if (!line || isLookup()) continue;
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
    if (line && line.keyword && !isLookup()) show(line, line.body);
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
  updateEmpty();
}, 1000);

// Looking words up. ---------------------------------------------------------

let lookupTimer = null;
let lookupCount = 0;

function focusQuery() {
  query.focus();
  query.select();
}

function search() {
  clearTimeout(lookupTimer);
  lookupTimer = setTimeout(async () => {
    const text = query.value.trim();
    const count = ++lookupCount;
    const found = text ? await invoke("lookup", { query: text }).catch(() => []) : [];
    // A slower answer to an earlier word must not replace this one.
    if (count === lookupCount) showResults(text, found);
  }, 120);
  updateEmpty();
}

// The text, with what was looked up marked in it.
function marked(text, word) {
  if (!word) return [text];
  const parts = text.split(word);
  const nodes = [];
  parts.forEach((part, i) => {
    if (i > 0) nodes.push(el("mark", { text: word }));
    if (part) nodes.push(part);
  });
  return nodes;
}

function entryNode(entry, word, brief) {
  const meaning = brief ? entry.zh.split("\n")[0] : entry.zh;
  const head = el("div", { class: "head" }, [
    el("span", { class: `kind ${entry.kind}`, text: KINDS[entry.kind] || entry.kind }),
    el("span", { class: "en", text: entry.en }),
  ]);
  const node = el("div", { class: "entry" + (brief ? " brief" : ""), title: "点一下复制英文" }, [head]);
  if (brief) {
    head.append(el("span", { class: "meaning" }, marked(meaning, word)));
  } else {
    node.append(el("div", { class: "meaning" }, marked(meaning, word)));
    if (entry.note) node.append(el("div", { class: "note", text: entry.note }));
  }
  node.addEventListener("click", async () => {
    try {
      await invoke("copy_text", { text: entry.en });
      node.classList.add("copied");
      setTimeout(() => node.classList.remove("copied"), 1200);
    } catch (e) {
      status({ text: errorText(e), level: "error" });
    }
  });
  return node;
}

function showResults(text, found) {
  results.replaceChildren();
  results.scrollTop = 0;
  if (!text) return;
  if (!found.length) {
    results.append(el("div", { class: "none", text: `没查到「${text}」。` }));
    return;
  }
  // Chinese that was looked up is marked in the meanings.
  const word = /[㐀-鿿]/.test(text) ? text : "";
  const exact = found.filter((e) => e.exact);
  const close = found.filter((e) => !e.exact);
  for (const entry of exact) results.append(entryNode(entry, word, false));
  if (close.length) {
    results.append(el("div", { class: "more", text: exact.length ? "相近的" : "你是不是要找" }));
    for (const entry of close) results.append(entryNode(entry, word, true));
  }
}

// Typing Chinese, the box holds pinyin until a word is chosen: look up only
// then.
query.addEventListener("input", (e) => {
  if (!e.isComposing) search();
});
query.addEventListener("compositionend", search);
query.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    query.value = "";
    search();
  } else if (e.key === "Enter") {
    query.select();
  }
});

// Buttons and events. -------------------------------------------------------

$("#ask").addEventListener("click", () => invoke("toggle_ask"));
$("#pause").addEventListener("click", () => invoke("set_translation", { on: !translating }));
$("#mode").addEventListener("click", () => {
  const ids = Object.keys(MODES);
  invoke("set_mode", { mode: ids[(ids.indexOf(mode) + 1) % ids.length] });
});
$("#lock").addEventListener("click", () => invoke("set_overlay_lock", { locked: true }));
$("#close").addEventListener("click", () => invoke("close_overlay"));
$("#clear").addEventListener("click", () => {
  if (isLookup()) {
    query.value = "";
    search();
    focusQuery();
    return;
  }
  lines.replaceChildren();
  byId.clear();
  updateEmpty();
});

listen("chat-lines", (items) => items.forEach(add));
listen("chat-translated", translated);
listen("chat-failed", failed);
listen("status", status);
// The character has a new level: where to go now. The only line that is not
// chat.
listen("level-up", ({ level, text }) => {
  if (isLookup()) return;
  const ask = document.body.classList.contains("locked") ? "点右上角的「问」细问。" : "点上面的「问伴侣」细问。";
  const node = el("div", { class: "line as-is hit" }, [
    el("div", { class: "zh" }, [el("span", { class: "keyword", text: `升到 ${level} 级` }), `${text}。${ask}`]),
  ]);
  node.dataset.at = String(Date.now());
  lines.append(node);
  updateEmpty();
  scrollDown();
});
listen("state-changed", apply);
listen("translating-changed", setTranslating);
listen("lookup-focus", focusQuery);

invoke("get_state").then(apply);
