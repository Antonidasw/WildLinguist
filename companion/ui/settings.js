// The settings page. Every change is saved at once.
"use strict";

let state = null;
let changingKey = false;
const previews = new Map(); // region id → preview lines or an error

const PRIVACY_SETTINGS = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

function preset() {
  return state.presets.find((p) => p.id === state.settings.provider) || state.presets[0];
}

function providerSettings() {
  return state.settings.providers[state.settings.provider] || { base_url: "", model: "" };
}

// Fields being typed in are left alone when the page is refreshed.
function setValue(input, value) {
  if (document.activeElement !== input) input.value = value;
}

function render() {
  const s = state.settings;
  $("#version").textContent = `v${state.version}`;
  if (!state.mac) $("#paste-key").textContent = "Ctrl+V";

  const problems = $("#problems");
  problems.replaceChildren(...state.hotkey_problems.map((p) => el("p", { text: p })));
  problems.classList.toggle("hidden", !state.hotkey_problems.length);

  // Provider.
  const select = $("#provider");
  if (!select.options.length) {
    for (const p of state.presets) select.append(el("option", { value: p.id, text: p.name }));
  }
  select.value = s.provider;
  const p = preset();
  const note = $("#provider-note");
  note.textContent = p.note;
  note.classList.toggle("hidden", !p.note);
  const ps = providerSettings();
  setValue($("#model"), ps.model);
  $("#model").placeholder = p.model || "填模型名";
  setValue($("#base-url"), ps.base_url);
  $("#base-url").placeholder = p.base_url || "https://…/v1";

  const tail = state.keys[p.id];
  const saved = Boolean(tail) && !changingKey;
  $("#key-saved").classList.toggle("hidden", !saved);
  $("#key-new").classList.toggle("hidden", saved);
  $("#key-tail").textContent = tail || "";
  $("#key").placeholder = p.needs_key ? "粘贴你的 key" : "这个服务商可以不填 key";
  $("#key-link").classList.toggle("hidden", !p.key_url);
  $("#key-env").classList.toggle("hidden", !state.key_from_env);

  // Hotkeys.
  setValue($("#reply-hotkey"), s.reply_hotkey);
  $("#reply-hotkey-label").textContent = hotkeyLabel(s.reply_hotkey);
  setValue($("#pause-hotkey"), s.pause_hotkey);
  $("#pause-hotkey-label").textContent = hotkeyLabel(s.pause_hotkey);
  setValue($("#ask-hotkey"), s.ask_hotkey);
  $("#ask-hotkey-label").textContent = hotkeyLabel(s.ask_hotkey);
  setValue($("#ask-model"), ps.ask_model || "");
  $("#ask-model").placeholder = `和翻译一样（${ps.model || p.model || "还没填"}）`;
  $("#wiki").checked = s.wiki;
  $("#look-on-open").checked = s.look_on_open;
  $("#look-picture").value = s.look_picture ? "picture" : "text";

  // Translation.
  $("#capture-unsupported").classList.toggle("hidden", state.capture_supported);
  $("#permission").classList.toggle("hidden", !state.capture_supported || !state.mac);
  $("#permission-state").textContent = state.permission ? "已开启 ✓" : "还没开启";
  $("#permission-state").className = state.permission ? "good" : "bad";
  $("#permission-ask").classList.toggle("hidden", state.permission);
  $("#permission-help").classList.toggle("hidden", state.permission);
  $("#mode").value = s.mode;
  $("#mode-note").textContent = MODE_NOTES[s.mode] || "";
  renderRegions();
  const lookup = s.mode === "dictionary";
  const toggle = $("#toggle-translation");
  if (lookup) {
    toggle.textContent = state.translating ? "关闭查词框" : "打开查词框";
    toggle.disabled = false;
  } else {
    toggle.textContent = state.translating ? "暂停翻译" : "开始翻译";
    toggle.disabled = !state.capture_supported || !s.regions.some((r) => r.enabled);
  }
  $("#translation-state").textContent = state.translating ? (lookup ? "查词框已打开" : "正在翻译") : "";
  $("#translation-state").className = state.translating ? "small good" : "small";
  setValue($("#player-names"), s.player_names.join(", "));
  setValue($("#keywords"), s.keywords.join("，"));
  $("#keywords-only").checked = s.keywords_only;
  $("#interval").value = closest(s.scan_ms, [150, 250, 500]);
  $("#context").value = closest(s.context_lines, [0, 4, 8, 15]);
  $("#keep-translations").checked = s.keep_translations;

  // Overlay.
  setValue($("#font-size"), s.overlay.font_size);
  $("#fade").value = closest(s.overlay.fade_seconds, [20, 45, 90, 0]);
  $("#show-original").checked = s.overlay.show_original;
  $("#locked").checked = s.overlay.locked && !lookup;
  $("#locked").disabled = lookup;
}

const MODE_NOTES = {
  full: "每句英文都由 AI 翻成中文；中文消息原样显示。",
  assist: "原文照常显示，下面一行是 AI 的说明：这句话想干什么、是什么语气（开玩笑、反话、着急、骂人……），黑话顺带讲清楚。一看就懂的消息和中文消息不显示。",
  dictionary: "覆盖层变成查词框：输入英文或中文，先查游戏黑话和游戏里的名字（物品、法术、NPC、地名），再查通用词典。不读聊天、不用 AI、不联网，不花钱。",
};

function closest(value, options) {
  return String(options.reduce((a, b) => (Math.abs(b - value) < Math.abs(a - value) ? b : a)));
}

let renderedRegions = "";

function renderRegions() {
  const regions = state.settings.regions;
  // Rebuilt only when the list itself changed, so typing a name is not lost.
  const shape = JSON.stringify(regions.map((r) => [r.id, r.x, r.y, r.width, r.height, r.enabled, r.name]));
  const box = $("#regions");
  if (shape === renderedRegions && box.children.length === regions.length) {
    for (const region of regions) renderPreview(region.id);
    return;
  }
  renderedRegions = shape;
  box.replaceChildren();
  if (!regions.length) {
    box.append(el("p", { class: "muted indent", text: "还没有框选区域。点下面的按钮，在屏幕上框住游戏的聊天框。" }));
    return;
  }
  for (const region of regions) {
    const name = el("input", { type: "text", value: region.name, maxlength: "20" });
    name.addEventListener("change", () => {
      region.name = name.value.trim() || region.name;
      save();
    });
    const enabled = el("input", { type: "checkbox", title: "翻译这个区域" });
    enabled.checked = region.enabled;
    enabled.addEventListener("change", () => {
      region.enabled = enabled.checked;
      save();
    });
    const node = el("div", { class: "region", "data-id": region.id }, [
      el("div", { class: "region-head" }, [
        enabled,
        name,
        el("span", { class: "size muted small", text: `${Math.round(region.width)} × ${Math.round(region.height)}` }),
        el("button", { text: "看看识别出什么", onclick: () => preview(region.id) }),
        el("button", { text: "重新框选", onclick: () => invoke("pick_region", { id: region.id }).catch(showError) }),
        el("button", {
          text: "删除",
          onclick: () => {
            state.settings.regions = state.settings.regions.filter((r) => r.id !== region.id);
            previews.delete(region.id);
            save();
          },
        }),
      ]),
      el("div", { class: "preview hidden" }),
    ]);
    box.append(node);
    renderPreview(region.id);
  }
}

function renderPreview(id) {
  const node = $(`.region[data-id="${id}"] .preview`);
  if (!node) return;
  const result = previews.get(id);
  node.classList.toggle("hidden", !result);
  if (!result) return;
  if (result.working) {
    node.replaceChildren(el("div", { class: "skip", text: "正在截取并识别……" }));
  } else if (result.error) {
    node.replaceChildren(el("div", { class: "bad", text: result.error }));
  } else if (!result.lines.length) {
    node.replaceChildren(el("div", { class: "skip", text: "框里没认出文字。确认游戏开着、聊天框在框里。" }));
  } else {
    const copy = el("button", { class: "link", text: "复制", title: "复制识别结果，方便贴出来反馈问题" });
    copy.addEventListener("click", async () => {
      const text = result.lines.map((l) => `${l.translate ? "[译]" : "[跳过]"} ${l.text}`).join("\n");
      try {
        await invoke("copy_text", { text });
        copy.textContent = "已复制 ✓";
      } catch (error) {
        showError(error);
      }
    });
    node.replaceChildren(
      el("div", { class: "preview-head" }, [
        el("span", { class: "muted", text: "带「译」的会被翻译，灰色的会跳过（中文、自己说的、看不出是聊天的）：" }),
        copy,
      ]),
      ...result.lines.map((l) => el("div", { class: l.translate ? "take" : "skip", text: l.text })),
    );
  }
}

async function preview(id) {
  previews.set(id, { working: true });
  renderPreview(id);
  try {
    previews.set(id, { lines: await invoke("preview_region", { id }) });
  } catch (error) {
    previews.set(id, { error: errorText(error) });
  }
  renderPreview(id);
}

function showError(error) {
  const problems = $("#problems");
  problems.replaceChildren(el("p", { text: errorText(error) }));
  problems.classList.remove("hidden");
  problems.scrollIntoView({ behavior: "smooth", block: "center" });
}

async function save() {
  try {
    state = await invoke("save_settings", { settings: state.settings });
    render();
  } catch (error) {
    showError(error);
    state = await invoke("get_state");
    render();
  }
}

function setProvider(changes) {
  const id = state.settings.provider;
  state.settings.providers[id] = { ...providerSettings(), ...changes };
  save();
}

// Provider and key.
$("#provider").addEventListener("change", (e) => {
  state.settings.provider = e.target.value;
  changingKey = false;
  $("#test-result").textContent = "";
  save();
});
$("#model").addEventListener("change", (e) => setProvider({ model: e.target.value.trim() }));
$("#base-url").addEventListener("change", (e) => setProvider({ base_url: e.target.value.trim() }));
$("#key-save").addEventListener("click", async () => {
  const input = $("#key");
  try {
    state = await invoke("set_api_key", { provider: state.settings.provider, key: input.value });
    input.value = "";
    changingKey = false;
    render();
    $("#test-result").textContent = "";
  } catch (error) {
    showError(error);
  }
});
$("#key").addEventListener("keydown", (e) => {
  if (e.key === "Enter") $("#key-save").click();
});
$("#key-change").addEventListener("click", () => {
  changingKey = true;
  render();
  $("#key").focus();
});
$("#key-delete").addEventListener("click", async () => {
  try {
    state = await invoke("delete_api_key", { provider: state.settings.provider });
    render();
  } catch (error) {
    showError(error);
  }
});
$("#key-link").addEventListener("click", () => invoke("open_link", { url: preset().key_url }).catch(showError));
$("#test").addEventListener("click", async () => {
  const result = $("#test-result");
  const button = $("#test");
  button.disabled = true;
  result.className = "small muted";
  result.textContent = "测试中……";
  try {
    result.textContent = await invoke("test_provider");
    result.className = "small good";
  } catch (error) {
    result.textContent = errorText(error);
    result.className = "small bad";
  } finally {
    button.disabled = false;
  }
});

// 问伴侣.
$("#ask-open").addEventListener("click", () => invoke("open_ask"));
$("#ask-model").addEventListener("change", (e) => setProvider({ ask_model: e.target.value.trim() }));
$("#wiki").addEventListener("change", (e) => {
  state.settings.wiki = e.target.checked;
  save();
});

$("#look-on-open").addEventListener("change", (e) => {
  state.settings.look_on_open = e.target.checked;
  save();
});
$("#look-picture").addEventListener("change", (e) => {
  state.settings.look_picture = e.target.value === "picture";
  save();
});

// Hotkeys.
for (const [id, field] of [["#reply-hotkey", "reply_hotkey"], ["#pause-hotkey", "pause_hotkey"], ["#ask-hotkey", "ask_hotkey"]]) {
  $(id).addEventListener("change", (e) => {
    state.settings[field] = e.target.value.trim();
    save();
  });
}

// Translation.
$("#permission-ask").addEventListener("click", async () => {
  const granted = await invoke("request_permission");
  if (!granted) invoke("open_link", { url: PRIVACY_SETTINGS }).catch(() => {});
});
$("#add-region").addEventListener("click", () => invoke("pick_region", { id: null }).catch(showError));
$("#toggle-translation").addEventListener("click", async () => {
  state = await invoke("set_translation", { on: !state.translating });
  render();
});
$("#player-names").addEventListener("change", (e) => {
  state.settings.player_names = e.target.value.split(/[,，、]+/).map((n) => n.trim()).filter(Boolean);
  save();
});
$("#keywords").addEventListener("change", (e) => {
  state.settings.keywords = e.target.value.split(/[,，、]+/).map((k) => k.trim()).filter(Boolean);
  save();
});
$("#keywords-only").addEventListener("change", (e) => {
  state.settings.keywords_only = e.target.checked;
  save();
});
$("#mode").addEventListener("change", (e) => {
  state.settings.mode = e.target.value;
  save();
});
$("#interval").addEventListener("change", (e) => {
  state.settings.scan_ms = Number(e.target.value);
  save();
});
$("#context").addEventListener("change", (e) => {
  state.settings.context_lines = Number(e.target.value);
  save();
});

// Overlay.
$("#font-size").addEventListener("change", (e) => {
  state.settings.overlay.font_size = Number(e.target.value) || 15;
  save();
});
$("#fade").addEventListener("change", (e) => {
  state.settings.overlay.fade_seconds = Number(e.target.value);
  save();
});
$("#show-original").addEventListener("change", (e) => {
  state.settings.overlay.show_original = e.target.checked;
  save();
});
$("#locked").addEventListener("change", (e) => {
  state.settings.overlay.locked = e.target.checked;
  save();
});

listen("state-changed", (next) => {
  state = next;
  render();
});
listen("translating-changed", (on) => {
  if (state) {
    state.translating = on;
    render();
  }
});
listen("region-saved", (id) => preview(id));
listen("status", ({ text, level }) => {
  if (text && level === "error" && /权限|区域/.test(text)) showError(text);
});
// Permission may have been granted in System Settings meanwhile.
window.addEventListener("focus", async () => {
  if (state) {
    state = await invoke("get_state");
    render();
  }
});

// Usage.
function usageText(tallies) {
  const sum = (field) => tallies.reduce((n, t) => n + t[field], 0);
  const requests = sum("requests");
  if (!requests) return "还没有";
  const input = sum("input") + sum("cache_read") + sum("cache_write");
  let text = `${requests.toLocaleString()} 次请求，输入 ${input.toLocaleString()}（其中缓存 ${sum("cache_read").toLocaleString()}）、输出 ${sum("output").toLocaleString()} token`;
  if (sum("unpriced") < requests) text += `，约 $${sum("dollars").toFixed(4)}`;
  if (sum("unpriced")) text += "（部分模型价格未知，没算进去）";
  return text;
}

async function renderUsage() {
  const usage = await invoke("get_usage");
  const midnight = new Date().setHours(0, 0, 0, 0) / 1000;
  const today = Object.entries(usage.recent).filter(([at]) => Number(at) >= midnight).map(([, t]) => t);
  $("#usage-today").textContent = usageText(today);
  $("#usage-total").textContent = usageText([usage.total]);
  $("#usage-since").textContent = usage.since ? `从 ${new Date(usage.since * 1000).toLocaleDateString()} 开始统计` : "";
}
renderUsage();
setInterval(renderUsage, 5000);

// Speed.
function seconds(ms) {
  return `${(ms / 1000).toFixed(ms < 1000 ? 2 : ms < 10000 ? 1 : 0)} 秒`;
}

async function renderSpeed() {
  const speed = await invoke("get_speed");
  for (const step of ["reading", "answer", "translated", "reply", "ask", "look"]) {
    const found = speed[step];
    $(`#speed-${step}`).textContent = found ? `一般 ${seconds(found[0])}，最慢 ${seconds(found[1])}` : "还没有";
  }
}
renderSpeed();
setInterval(renderSpeed, 2000);

// Lines that needed no AI.
function showKnown(known) {
  const { lines, phrases, kept } = known;
  const share = Math.round(((phrases + known.known) / lines) * 100);
  $("#known-count").textContent = lines
    ? `累计 ${lines.toLocaleString()} 句里有 ${(phrases + known.known).toLocaleString()} 句（${share}%）：以前翻过的 ${known.known.toLocaleString()}，常用句 ${phrases.toLocaleString()}`
    : "还没有";
  $("#known-kept").textContent = kept ? `记住了 ${kept.toLocaleString()} 句` : "还没记住什么";
  $("#known-clear").disabled = !kept && !lines;
}

const renderKnown = async () => showKnown(await invoke("get_known"));
renderKnown();
setInterval(renderKnown, 5000);
$("#known-clear").addEventListener("click", () => invoke("clear_known").then(showKnown).catch(showError));
$("#keep-translations").addEventListener("change", (e) => {
  state.settings.keep_translations = e.target.checked;
  save();
});

invoke("get_state").then((s) => {
  state = s;
  render();
});
