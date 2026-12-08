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

  // Translation.
  $("#capture-unsupported").classList.toggle("hidden", state.capture_supported);
  $("#permission").classList.toggle("hidden", !state.capture_supported);
  $("#permission-state").textContent = state.permission ? "已开启 ✓" : "还没开启";
  $("#permission-state").className = state.permission ? "good" : "bad";
  $("#permission-ask").classList.toggle("hidden", state.permission);
  $("#permission-help").classList.toggle("hidden", state.permission);
  renderRegions();
  const toggle = $("#toggle-translation");
  toggle.textContent = state.translating ? "暂停翻译" : "开始翻译";
  toggle.disabled = !state.capture_supported || !s.regions.some((r) => r.enabled);
  $("#translation-state").textContent = state.translating ? "正在翻译" : "";
  $("#translation-state").className = state.translating ? "small good" : "small";
  setValue($("#player-names"), s.player_names.join(", "));
  $("#interval").value = closest(s.interval_ms, [400, 700, 1500]);
  $("#context").value = closest(s.context_lines, [0, 4, 8, 15]);

  // Overlay.
  setValue($("#font-size"), s.overlay.font_size);
  $("#fade").value = closest(s.overlay.fade_seconds, [20, 45, 90, 0]);
  $("#show-original").checked = s.overlay.show_original;
  $("#locked").checked = s.overlay.locked;
}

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
    node.replaceChildren(
      el("div", { class: "muted", text: "带「译」的会被翻译，灰色的会跳过（中文、自己说的、看不出是聊天的）：" }),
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

// Hotkeys.
for (const [id, field] of [["#reply-hotkey", "reply_hotkey"], ["#pause-hotkey", "pause_hotkey"]]) {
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
  state.settings.player_names = e.target.value.split(/[,，、\s]+/).map((n) => n.trim()).filter(Boolean);
  save();
});
$("#interval").addEventListener("change", (e) => {
  state.settings.interval_ms = Number(e.target.value);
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

invoke("get_state").then((s) => {
  state = s;
  render();
});
