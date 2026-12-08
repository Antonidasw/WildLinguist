// The reply assistant: Chinese in, two English versions out; picking one
// copies it and gives the keyboard back to the game.
"use strict";

const input = $("#input");
const go = $("#go");
const message = $("#message");
const results = $("#results");
const candidates = [...document.querySelectorAll(".candidate")];
let reply = null;
let busy = false;
let asked = "";

if (!isMac) {
  $("#mod1").textContent = "Ctrl+1";
  $("#mod2").textContent = "Ctrl+2";
  $("#paste").textContent = "Ctrl+V";
}

function showMessage(text, options) {
  message.className = options && options.working ? "working" : "";
  message.textContent = text;
  if (options && options.settings) {
    message.append(el("button", { text: "打开设置", onclick: () => invoke("open_settings") }));
  }
}

function hideMessage() {
  message.className = "hidden";
}

function updateCount() {
  const n = [...input.value.trim()].length;
  $("#count").textContent = n ? `${n} 字` : "";
}

function fill(button, candidate) {
  $(".text", button).textContent = candidate.text;
  $(".back", button).textContent = candidate.back;
  const length = $(".length", button);
  length.textContent = candidate.too_long
    ? `${candidate.length} 个字符，超过聊天框的 255 上限，发不出去`
    : `${candidate.length} 个字符`;
  length.classList.toggle("bad", candidate.too_long);
}

function show(result) {
  reply = result;
  fill(candidates[0], result.normal);
  fill(candidates[1], result.short);
  // The same text twice: offer one.
  candidates[1].classList.toggle("hidden", result.short.text === result.normal.text);
  const note = $("#note");
  note.textContent = result.note || "";
  note.classList.toggle("hidden", !result.note);
  const hints = $("#hints");
  hints.textContent = result.hints.length
    ? "对照表：" + result.hints.slice(0, 8).map((h) => `${h.zh} = ${h.en}`).join("；")
    : "";
  hints.classList.toggle("hidden", !result.hints.length);
  results.classList.remove("hidden");
  candidates[0].focus();
}

async function translate() {
  const text = input.value.trim();
  if (!text || busy) return;
  busy = true;
  go.disabled = true;
  asked = text;
  showMessage("翻译中……", { working: true });
  try {
    const result = await invoke("reply", { text });
    // Typed something else meanwhile: that answer is stale.
    if (input.value.trim() !== asked) return;
    hideMessage();
    show(result);
  } catch (error) {
    const text = errorText(error);
    showMessage(text, { settings: /设置|key|模型|地址/.test(text) });
  } finally {
    busy = false;
    go.disabled = false;
  }
}

async function copy(which) {
  if (!reply) return;
  const candidate = reply[which];
  try {
    await invoke("use_reply", { text: candidate.text });
  } catch (error) {
    showMessage(errorText(error));
  }
}

input.addEventListener("input", updateCount);
input.addEventListener("keydown", (event) => {
  // Enter while the input method is still composing belongs to it.
  if (event.isComposing || event.keyCode === 229) return;
  if (event.key === "Enter" && !event.shiftKey) {
    event.preventDefault();
    translate();
  } else if (event.key === "ArrowDown" && reply && !results.classList.contains("hidden")) {
    event.preventDefault();
    candidates[0].focus();
  }
});
go.addEventListener("click", translate);

for (const [index, button] of candidates.entries()) {
  button.addEventListener("click", () => copy(button.dataset.which));
  button.addEventListener("keydown", (event) => {
    const visible = candidates.filter((c) => !c.classList.contains("hidden"));
    const at = visible.indexOf(button);
    if (event.key === "ArrowDown" && at < visible.length - 1) {
      event.preventDefault();
      visible[at + 1].focus();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      if (at > 0) visible[at - 1].focus();
      else input.focus();
    } else if (event.key.length === 1 && !event.metaKey && !event.ctrlKey && !"12".includes(event.key)) {
      // Typing goes back to the input.
      input.focus();
    }
  });
  button.dataset.index = index;
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    event.preventDefault();
    invoke("hide_reply");
    return;
  }
  const modifier = isMac ? event.metaKey : event.ctrlKey;
  const onCandidate = document.activeElement && document.activeElement.classList.contains("candidate");
  if ((modifier || onCandidate) && (event.key === "1" || event.key === "2")) {
    event.preventDefault();
    const button = candidates[Number(event.key) - 1];
    if (reply && !button.classList.contains("hidden")) copy(button.dataset.which);
  }
});

listen("reply-shown", () => {
  input.focus();
  input.select();
});

updateCount();
input.focus();
