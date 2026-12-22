// 问伴侣: what suits the character now (from the guide's data, at once), and
// questions answered by the AI with the data it used shown next to them. When
// it opens, the AI takes one look at the game's screen (look.rs), and what it
// saw goes with the questions until the player puts it away.
"use strict";

const input = $("#input");
const go = $("#go");
const look = $("#look");
const talk = $("#talk");
const home = $("#home");
const scroll = $("#scroll");
const KINDS = { quest: "任务", item: "物品", npc: "NPC", object: "物体", zone: "地图", dungeon: "副本", wiki: "网页" };
const QUICK = ["我现在该干什么？", "只有一个小时，玩点什么？", "怎么升级快？", "怎么攒钱？"];
const SCREEN_QUESTION = "我屏幕上这个是什么？该怎么做？";
const PLACEHOLDER = "问我任务怎么做、装备哪里掉、副本怎么打、接下来玩什么……";

let view = null;
let busy = false;
let seen = null; // the look at the screen, as Rust tells it (LookView)
let said = null; // the line about it, as the player put it right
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

function turnNode(question, screen) {
  const answer = el("div", { class: "answer" });
  const node = el("div", { class: "turn" }, [
    el("div", { class: "question" }, [question, screen ? el("span", { class: "with-screen", text: "结合了你的屏幕" }) : null]),
    answer,
  ]);
  // Follow-ups of earlier answers have had their time.
  for (const old of talk.querySelectorAll(".next")) old.remove();
  talk.append(node);
  return answer;
}

// Whether what is on the screen goes with a question.
const withScreen = () => Boolean(seen) && (seen.phase === "looking" || (seen.phase === "seen" && seen.game));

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
  renderQuick();
}

// Questions to click: what the AI thinks the player may want to know, having
// seen the screen; else a few common ones, until there is a talk.
let quickUsed = false;
function renderQuick() {
  const guessed = !quickUsed && seen && seen.phase === "seen" && seen.game ? seen.ask : [];
  const asking = seen && seen.phase === "consent";
  const texts = guessed.length ? guessed : talk.children.length || asking ? [] : QUICK;
  $("#quick").replaceChildren(...texts.map((text) => el("button", { class: "chip", text, onclick: () => submit(text) })));
  $("#quick").classList.toggle("hidden", !texts.length);
}

function setBusy(on) {
  busy = on;
  go.disabled = on;
  updateLook();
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
  const question = (text || input.value).trim() || (withScreen() ? SCREEN_QUESTION : "");
  if (!question || busy) return;
  setBusy(true);
  showMessage();
  const screen = withScreen();
  quickUsed = true;
  if (!text) input.value = "";
  home.open = false;
  const answer = turnNode(question, screen);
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
    const turn = await invoke("ask", { question, screen, said });
    working = null;
    // The look may have failed meanwhile.
    if (!turn.screen) $(".with-screen", answer.parentElement)?.remove();
    answer.replaceChildren(...answerNodes(turn.answer, true, () => submit(question)));
    // Its beginning, however long it is.
    answer.parentElement.scrollIntoView({ block: "start", behavior: "smooth" });
  } catch (error) {
    working = null;
    await early;
    const text = errorText(error);
    const line = el("p", { class: "bad", text: text });
    if (/key|设置|模型|地址/.test(text)) line.append(settingsButton());
    else line.append(el("button", { text: "再问一次", onclick: () => { answer.parentElement.remove(); submit(question); } }));
    // The data does not need the AI.
    answer.replaceChildren(line, ...facts.slice(0, 3).map((fact) => el("div", { class: "details" }, [factNode(fact, true)])));
    if (!text.includes("key") && !input.value) input.value = question;
  } finally {
    setBusy(false);
    input.focus();
  }
}

$("#new-talk").addEventListener("click", async () => {
  if (busy) return;
  await invoke("clear_talk");
  renderTalk([]);
  home.open = true;
  scroll.scrollTop = 0;
  input.focus();
});

// The look at the screen. --------------------------------------------------------

const looking = () => Boolean(seen) && seen.phase === "looking";

function updateLook() {
  const can = Boolean(view) && view.can_read_screen && !view.problem;
  look.disabled = busy || looking() || !can;
  look.textContent = looking() ? "在看……" : seen && ["seen", "failed"].includes(seen.phase) ? "再看一次" : "看屏幕";
  look.title = !view || view.can_read_screen ? "截一次游戏屏幕给 AI 看，然后接着问" : "这台电脑还不支持看屏幕";
}

function renderLook(next) {
  seen = next;
  said = null;
  quickUsed = false;
  const { phase } = seen;
  const saw = $("#saw");
  const box = $("#screen");
  $("#consent").classList.toggle("hidden", phase !== "consent");
  box.classList.toggle("hidden", !["looking", "seen", "failed"].includes(phase));
  box.classList.toggle("bad", phase === "failed");
  box.classList.toggle("looking", phase === "looking");
  $("#screen-label").textContent = { looking: "在看你的屏幕，你先打字……", seen: seen.game ? "看到：" : "", failed: `没看成：${seen.problem}` }[phase] || "";
  saw.textContent = phase === "seen" ? seen.saw : "";
  saw.contentEditable = phase === "seen" && seen.game ? "plaintext-only" : "false";
  const offer = $("#offer");
  offer.classList.toggle("hidden", !seen.offer);
  offer.textContent = seen.offer ? `上面改成 ${seen.offer}` : "";
  $("#screen-show").classList.toggle("hidden", phase !== "seen");
  $("#screen-drop").textContent = phase === "looking" ? "不用看了" : "不用管屏幕";
  $("#screen-details").classList.add("hidden");
  input.placeholder = withScreen() ? "想问什么？直接按回车，就是问屏幕上这个该怎么做" : PLACEHOLDER;
  if (phase === "consent") {
    $("#consent-provider").textContent = `你选的 AI「${view.provider}」`;
    showPicture($("#consent-picture"));
  }
  updateLook();
  renderQuick();
}

async function showPicture(image) {
  const source = await invoke("look_picture").catch(() => null);
  image.classList.toggle("hidden", !source);
  if (source) image.src = source;
  else image.removeAttribute("src");
}

// The line can be put right; the answers then go by the player's words.
$("#saw").addEventListener("input", (e) => {
  const text = e.target.textContent.trim();
  said = text && text !== seen.saw ? text : null;
});
$("#saw").addEventListener("keydown", (e) => {
  if (e.key === "Enter" && !e.isComposing && e.keyCode !== 229) {
    e.preventDefault();
    input.focus();
  }
});

look.addEventListener("click", () => invoke("look_now").catch(showMessage));
$("#screen-drop").addEventListener("click", () => {
  invoke("drop_look").catch(showMessage);
  input.focus();
});
$("#screen-show").addEventListener("click", async () => {
  const details = $("#screen-details");
  if (!details.classList.toggle("hidden")) {
    await showPicture($("#screen-picture"));
    const read = seen.picture ? "" : `屏幕上认出的字：\n${seen.text}\n\n`;
    $("#screen-text").textContent = `${read}AI 记下的：\n${seen.details || seen.saw}`;
  }
});
$("#offer").addEventListener("click", async () => {
  try {
    render(await invoke("take_offer"));
    $("#offer").classList.add("hidden");
  } catch (error) {
    showMessage(error);
  }
});
for (const [id, how] of [["#consent-picture-yes", "picture"], ["#consent-text-yes", "text"], ["#consent-no", "no"]]) {
  $(id).addEventListener("click", () => {
    invoke("answer_consent", { how }).catch(showMessage);
    input.focus();
  });
}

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
  updateLook();
}

listen("ask-progress", ({ text }) => {
  if (working) working.textContent = text;
});
listen("ask-shown", () => {
  input.focus();
  refresh();
});
let early = null; // a look that changed before the page had its first view
listen("look-changed", (next) => {
  if (view) renderLook(next);
  else early = next;
});
listen("state-changed", refresh);

refresh().then(() => {
  renderLook(early || view.look);
  renderTalk(view.talk);
  home.open = !view.talk.length;
  if (view.talk.length) scroll.scrollTop = scroll.scrollHeight;
  if (view.problem) showMessage(`${view.problem}没有 AI 也能查资料：上面的推荐，或者直接输入任务、物品、副本的名字。`);
  // Unless a look at the screen may find it out.
  if (!view.character.level && seen.phase === "none") $("#level").focus();
  else input.focus();
});
