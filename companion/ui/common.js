// Helpers shared by the pages. Tauri's API is on window.__TAURI__
// (withGlobalTauri), so no bundler is needed.
"use strict";

const tauri = window.__TAURI__;

function invoke(command, args) {
  return tauri.core.invoke(command, args || {});
}

function listen(event, handler) {
  return tauri.event.listen(event, (e) => handler(e.payload));
}

function $(selector, root) {
  return (root || document).querySelector(selector);
}

function el(tag, attributes, children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attributes || {})) {
    if (key === "class") node.className = value;
    else if (key === "text") node.textContent = value;
    else if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
    else if (value === true) node.setAttribute(key, "");
    else if (value !== false && value != null) node.setAttribute(key, value);
  }
  for (const child of [].concat(children || [])) {
    if (child == null) continue;
    node.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return node;
}

const isMac = navigator.userAgent.includes("Mac");

// "Alt+Shift+T" → "⌥⇧T" on a Mac.
function hotkeyLabel(text) {
  if (!text) return "";
  if (!isMac) return text;
  return text
    .replace(/Alt\+|Option\+/gi, "⌥")
    .replace(/Shift\+/gi, "⇧")
    .replace(/Ctrl\+|Control\+/gi, "⌃")
    .replace(/Cmd\+|Command\+|Super\+|CmdOrCtrl\+/gi, "⌘");
}

// Errors from commands arrive as strings.
function errorText(error) {
  if (typeof error === "string") return error;
  if (error && error.message) return error.message;
  return String(error);
}
