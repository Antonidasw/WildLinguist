// 问伴侣: what suits the character now (from the guide's data, at once), and
// questions answered by the AI with the data it used shown next to them.
"use strict";

const input = $("#input");
const go = $("#go");
const look = $("#look");
const talk = $("#talk");
const home = $("#home");
const scroll = $("#scroll");
const KINDS = { quest: "任务", item: "物品", npc: "NPC", object: "物体", zone: "地图", dungeon: "副本", wiki: "网页" };
const QUICK = ["我现在该干什么？", "只有一个小时，玩点什么？", "怎么升级快？", "怎么攒钱？"];
const SCREEN_QUESTION = "我屏幕上打开的这个是什么？该怎么做？";

let view = null;
let busy = false;
let screenRead = null; // what 看屏幕 read, for the next question
let working = null; // the "在想……" line of the question being answered

function showMessage(error) {
  const message = $("#message");
  const text = error ? errorText(error) : "";
  message.className = text ? "bad" : "hidden";
  message.textContent = text;
  if (/权限|key|设置/.test(text)) message.append(settingsButton());
}

function settingsButton() {
  return el("button", { text: "打开设置", onclick: () => invoke("open_settings") });
}

// Entries of the guide. ------------------------------------------------------

function factNode(fact, titled) {
  const name = fact.zh || fact.en;
  const tail = [el("span", { class: "source", text: `来自：${fact.source}` })];
  if (fact.url) {
    tail.push(el("button", { class: "link", text: "打开网页", onclick: () => invoke("open_link", { url: fact.url }).catch(showMessage) }));
  }
  if (fact.en) {
    const copy = el("button", { class: "link", text: "复制英文名", title: "跟别人说的时候用" });
    copy.addEventListener("click", async () => {
      try {
        await invoke("copy_text", { text: fact.en });
        copy.textContent = "已复制 ✓";
        setTimeout(() => (copy.textContent = "复制英文名"), 1500);
      } catch (error) {
        showMessage(error);
      }
    });
    tail.push(copy);
  }
  return el("div", { class: "fact" }, [
    titled ? el("span", { class: "title", text: `${name} ` }) : null,
    fact.zh ? el("span", { class: "en", text: fact.en }) : null,
    el("div", { class: "body", text: fact.text }),
    el("div", { class: "tail" }, tail),
  ]);
}

// Chips that open the entry they stand for, one at a time.
function factChips(facts, label) {
  const details = el("div", { class: "details" });
  const chips = facts.map((fact) => {
    const chip = el("button", { class: "chip" }, [
      el("span", { class: "kind", text: KINDS[fact.kind] || fact.kind }),
      fact.zh || fact.en,
    ]);
    chip.addEventListener("click", () => {
      const open = !chip.classList.contains("open");
      for (const other of chips) other.classList.remove("open");
      chip.classList.toggle("open", open);
      details.replaceChildren(...(open ? [factNode(fact, true)] : []));
      if (open) details.scrollIntoView({ block: "nearest", behavior: "smooth" });
    });
    return chip;
  });
  return el("div", {}, [el("div", { class: "sources" }, [label, ...chips]), details]);
}

// What suits the character. ---------------------------------------------------

// A row that opens on its details, with a question to go on from.
function tipNode(tip, ask) {
  const node = el("div", { class: "entry" });
  const head = el("button", { class: "head" }, [
    el("span", { class: "name", text: tip.zh }),
    el("span", { class: "levels", text: tip.levels }),
    el("span", { class: "why", text: tip.why }),
  ]);
  head.addEventListener("click", async () => {
    if (node.classList.toggle("open")) {
      const fact = await invoke("guide_fact", { key: tip.key }).catch(() => null);
      if (!fact || !node.classList.contains("open") || $(".fact", node)) return;
      const details = factNode(fact, false);
      $(".tail", details).prepend(el("button", { class: "link", text: ask, onclick: () => submit(`${tip.zh}${ask}`) }));
      node.append(details);
    } else {
      $(".fact", node)?.remove();
    }
  });
  node.append(head);
  return node;
}

function renderHome() {
  const { character, advice } = view;
  const known = character.level > 0;
  $("#home-title").textContent = known ? `${character.level} 级，现在适合你的` : "现在适合你的";
  $("#need-level").classList.toggle("hidden", known);
  const groups = [
    ["练级和做任务", advice.zones, "怎么玩？"],
    ["副本", advice.dungeons, "怎么打？"],
    ["职业任务", advice.quests, "怎么做？"],
  ];
  $("#advice").replaceChildren(
    ...groups.flatMap(([title, tips, ask]) => (tips.length ? [el("h3", { text: title }), ...tips.map((tip) => tipNode(tip, ask))] : [])),
  );
}

// The character. --------------------------------------------------------------

function renderCharacter() {
  const { character } = view;
  const fill = (select, options, none) => {
    if (!select.options.length) {
      select.append(el("option", { value: "", text: none }), ...options.map(([id, name]) => el("option", { value: id, text: name })));
    }
  };
  fill($("#race"), view.races, "种族");
  fill($("#class"), view.classes, "职业");
  const set = (node, value) => {
    if (document.activeElement !== node) node.value = value;
  };
  set($("#level"), character.level || "");
  $("#race").value = character.race;
  $("#class").value = character.class;
  set($("#about"), character.about);
  $("#level-down").disabled = character.level <= 1;
  $("#level-up").disabled = character.level >= 60;
}

let shown = "";

// The advice is only drawn again when it changed: what is open stays open.
function render(next) {
  view = next;
  renderCharacter();
  const now = JSON.stringify([view.character, view.advice]);
  if (now !== shown) {
    shown = now;
    renderHome();
  }
}

async function saveCharacter(change) {
  try {
    render(await invoke("save_character", { character: { ...view.character, ...change } }));
  } catch (error) {
    showMessage(error);
  }
}

const setLevel = (level) => saveCharacter({ level: Math.min(60, Math.max(0, Math.round(level) || 0)) });
$("#level").addEventListener("change", (e) => {
  const level = Number(e.target.value);
  e.target.blur();
  setLevel(level);
});
$("#level-down").addEventListener("click", () => setLevel(view.character.level - 1));
$("#level-up").addEventListener("click", () => setLevel(view.character.level + 1));
$("#race").addEventListener("change", (e) => saveCharacter({ race: e.target.value }));
$("#class").addEventListener("change", (e) => saveCharacter({ class: e.target.value }));
$("#about").addEventListener("change", (e) => saveCharacter({ about: e.target.value.trim() }));

// The talk. -------------------------------------------------------------------

// Lines that start with "- " are steps.
function answerText(text) {
  const node = el("div", { class: "text" });
  let plain = [];
  const flush = () => {
    if (plain.length) node.append(el("div", { text: plain.join("\n") }));
    plain = [];
  };
  for (const line of text.split("\n")) {
    const step = line.match(/^\s*(?:[-•*])\s+(.*)$/);
    if (step) {
      flush();
      node.append(el("span", { class: "step", text: step[1] }));
    } else {
      plain.push(line);
    }
  }
  flush();
  return node;
}

function answerNodes(answer, last, again) {
  const nodes = [answerText(answer.text)];
  if (answer.unsure) {
    const note = el("p", { class: "unsure", text: "这个资料里没查到，主要靠 AI 自己的知识，可能不准，以游戏里为准。" });
    if (last && !view.wiki) note.append(wikiOffer(again));
    nodes.push(note);
  }
  if (answer.sources.length) nodes.push(factChips(answer.sources, "依据："));
  if (last && answer.next.length) {
    nodes.push(el("div", { class: "next" }, answer.next.map((text) => el("button", { class: "chip", text, onclick: () => submit(text) }))));
  }
  return nodes;
}

function turnNode(question, withScreen) {
  const answer = el("div", { class: "answer" });
  const node = el("div", { class: "turn" }, [
    el("div", { class: "question" }, [question, withScreen ? el("span", { class: "with-screen", text: "附上了屏幕上的字" }) : null]),
    answer,
  ]);
  // Follow-ups of earlier answers have had their time.
  for (const old of talk.querySelectorAll(".next")) old.remove();
  talk.append(node);
  return answer;
}

function renderTalk(turns) {
  talk.replaceChildren();
  turns.forEach((turn, i) => {
    turnNode(turn.question, turn.screen).append(...answerNodes(turn.answer, i === turns.length - 1, () => submit(turn.question)));
  });
  talkChanged();
}

function talkChanged() {
  const any = talk.children.length > 0;
  $("#new-talk").classList.toggle("hidden", !any);
  $("#quick").classList.toggle("hidden", any);
}

function setBusy(on) {
  busy = on;
  go.disabled = on;
  look.disabled = on || !view || !view.can_read_screen;
}

// The wiki knows much of what is new in Forever. It is asked only once the
// player has said so, here or in the settings.
function wikiOffer(again) {
  const button = el("button", {
    text: "去 Warcraft Wiki 查一下",
    onclick: async () => {
      if (busy) return;
      try {
        render(await invoke("use_wiki"));
      } catch (error) {
        showMessage(errorText(error));
        return;
      }
      offer.remove();
      again();
    },
  });
  const offer = el("span", { class: "wiki-offer" }, [
    button,
    el("span", { class: "muted", text: "英文网站，《无限》的新任务、新副本它多半有。只发要查的名字；以后查不到也会去，设置里能关。" }),
  ]);
  return offer;
}

async function submit(text) {
  const question = (text || input.value).trim() || (screenRead ? SCREEN_QUESTION : "");
  if (!question || busy) return;
  setBusy(true);
  showMessage();
  const screen = screenRead;
  setScreen(null);
  if (!text) input.value = "";
  home.open = false;
  const answer = turnNode(question, Boolean(screen));
  talkChanged();
  working = el("p", { class: "working", text: "在想……" });
  answer.append(working);
  answer.parentElement.scrollIntoView({ block: "start", behavior: "smooth" });

  // What the data says is there at once, before the AI is done.
  const early = invoke("guide_search", { text: question }).catch(() => []);
  let facts = [];
  early.then((found) => {
    facts = found;
    if (working && working.parentElement === answer && found.length) answer.append(factChips(found, "资料里有："));
  });
  try {
    const result = await invoke("ask", { question, screen: screen ? screen.text : null });
    working = null;
    answer.replaceChildren(...answerNodes(result, true, () => {
      screenRead = screen;
      submit(question);
    }));
    // Its beginning, however long it is.
    answer.parentElement.scrollIntoView({ block: "start", behavior: "smooth" });
  } catch (error) {
    working = null;
    await early;
    const text = errorText(error);
    const line = el("p", { class: "bad", text: text });
    if (/key|设置|模型|地址/.test(text)) line.append(settingsButton());
    else line.append(el("button", { text: "再问一次", onclick: () => { screenRead = screen; answer.parentElement.remove(); submit(question); } }));
    // The data does not need the AI.
    answer.replaceChildren(line, ...facts.slice(0, 3).map((fact) => el("div", { class: "details" }, [factNode(fact, true)])));
    if (!text.includes("key") && !input.value) input.value = question;
  } finally {
    setBusy(false);
    input.focus();
  }
}

$("#quick").append(...QUICK.map((text) => el("button", { class: "chip", text, onclick: () => submit(text) })));
$("#new-talk").addEventListener("click", async () => {
  if (busy) return;
  await invoke("clear_talk");
  renderTalk([]);
  home.open = true;
  scroll.scrollTop = 0;
  input.focus();
});

// 看屏幕. ----------------------------------------------------------------------

function setScreen(read) {
  screenRead = read;
  $("#screen").classList.toggle("hidden", !read);
  $("#screen-text").classList.add("hidden");
  input.placeholder = read ? "想问什么？直接按回车就是问：这是什么，该怎么做" : "问我任务怎么做、装备哪里掉、副本怎么打、接下来玩什么……";
  if (!read) return;
  const names = read.facts.slice(0, 3).map((f) => f.zh || f.en).join("、");
  $("#screen-label").textContent = names ? `读到屏幕上有：${names}` : `读到了屏幕上的 ${[...read.text].length} 个字`;
  $("#screen-text").textContent = read.text;
}

look.addEventListener("click", async () => {
  if (busy) return;
  setBusy(true);
  showMessage();
  look.textContent = "在读……";
  try {
    setScreen(await invoke("read_screen"));
  } catch (error) {
    showMessage(error);
  } finally {
    look.textContent = "看屏幕";
    setBusy(false);
    input.focus();
  }
});
$("#screen-show").addEventListener("click", () => $("#screen-text").classList.toggle("hidden"));
$("#screen-drop").addEventListener("click", () => {
  setScreen(null);
  input.focus();
});

// Keys and events. ---------------------------------------------------------------

input.addEventListener("keydown", (event) => {
  // Enter while the input method is still composing belongs to it.
  if (event.isComposing || event.keyCode === 229) return;
  if (event.key === "Enter" && !event.shiftKey) {
    event.preventDefault();
    submit();
  }
});
go.addEventListener("click", () => submit());
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !event.isComposing) {
    event.preventDefault();
    invoke("hide_ask");
  }
});

async function refresh() {
  render(await invoke("get_ask"));
  look.disabled = busy || !view.can_read_screen;
  look.title = view.can_read_screen ? "读一次游戏屏幕上的字，比如打开着的任务说明，然后接着问" : "这台电脑还不支持屏幕识字";
}

listen("ask-progress", ({ text }) => {
  if (working) working.textContent = text;
});
listen("ask-shown", () => {
  input.focus();
  refresh();
});
listen("state-changed", refresh);

refresh().then(() => {
  renderTalk(view.talk);
  home.open = !view.talk.length;
  if (view.talk.length) scroll.scrollTop = scroll.scrollHeight;
  if (view.problem) showMessage(`${view.problem}没有 AI 也能查资料：上面的推荐，或者直接输入任务、物品、副本的名字。`);
  if (!view.character.level) $("#level").focus();
  else input.focus();
});
