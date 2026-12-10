//! What the AI is asked, and what its answers are turned into. The system
//! prompts never change, so the provider can cache them; everything that
//! changes (the message, the glossary hits, the context) is in the user turn.

use serde::Serialize;
use serde_json::{json, Value};

use crate::glossary::Hint;

/// WoW chat takes at most 255 characters per message.
pub const CHAT_LIMIT: usize = 255;

pub const REPLY_SYSTEM: &str = r#"You help a Chinese-speaking player write chat messages in World of Warcraft: Forever, on a US realm. Forever is the level-60 Azeroth of 2004-2006: Molten Core, Onyxia, Blackwing Lair, Zul'Gurub, Upper and Lower Blackrock Spire, Blackrock Depths, Dire Maul, Stratholme, Scholomance and the rest. The player's game client is in Simplified Chinese, so they know everything by its official Chinese name; the people they talk to play in English and know the official English names.

You get the player's message, usually in Chinese, sometimes mixed with English. When official names or common Chinese game slang occur in it, a glossary gives their English. Write what the player means in English, in two versions:

- normal: natural, friendly English that a native US player would type in chat. Plain words, short sentences, nothing formal.
- short: how experienced players type it quickly, with the usual abbreviations (LFM, LF1M, LFG, WTS, WTB, UBRS, LBRS, BRD, MC, ZG, tank, heals, dps, rez, buff, inc, oom, brb, omw, ty, np, pst, gz, gg). Lowercase is fine and there is no full stop. It must still be clear. If there is nothing to shorten, short may be the same as normal.

For each version also write "back": a short Simplified Chinese translation of exactly what that English says, so the player can check it before sending. Explain abbreviations in brackets in back, for example "LF1M（还缺1人）", "pst（密我）".

Rules:
- Items, spells, NPCs, places and dungeons: use the official English from the glossary exactly as given. Put item names in square brackets only if the player did. Do not invent official names: if something is not in the glossary and you are not sure of its official English name, describe it in plain words and mention it in note.
- Player names, numbers and money stay as written: 50g, 3s.
- Say only what the player said. Do not add greetings, thanks, apologies or explanations. Keep a question a question, and keep the tone: polite, joking, impatient.
- If the message is already in English, correct it and make it sound natural.
- A chat message holds at most 255 characters. Keep normal under that, and short as short as it can be while staying clear.
- note: one short line in Simplified Chinese, only when the player should know something: an ambiguous word, a name you could not find, something that may come across as rude in English. Otherwise an empty string.

Recent chat, when given, is what other players said just before. Use it to understand what the player is answering; do not translate it.

Answer with JSON only, in exactly this shape:
{"normal":{"text":"...","back":"..."},"short":{"text":"...","back":"..."},"note":""}

Examples of the style:
黑上还缺个坦，来的密我 -> normal "LF1M tank for UBRS, whisper me if you want to come"; short "LF1M UBRS need tank pst"
谢谢大家，我先下了 -> normal "Thanks everyone, I'm logging off now"; short "ty all, gtg"
能拉我一下吗，我在门口 -> normal "Can someone summon me? I'm at the entrance"; short "summon pls, at the entrance"
奶妈没蓝了，等一下 -> normal "Healer is out of mana, wait a moment"; short "healer oom, wait"
收黑莲花，价格私聊 -> normal "Buying Black Lotus, whisper me with your price"; short "WTB [Black Lotus] pst"
"#;

pub const TRANSLATE_SYSTEM: &str = r#"You translate chat from World of Warcraft: Forever (US realms; the level-60 Azeroth of 2004-2006) into Simplified Chinese, for a Chinese player whose game client is in Simplified Chinese.

The lines were read off the screen by text recognition, so expect recognition errors: l, I and 1 mixed up, O and 0, rn read as m, missing apostrophes, a word split in two. Fix obvious errors from the context. Lines look like "[channel] [Name]: message". The channel and the words around the name may be Chinese because the player's client is Chinese: [小队] party, [队长] party leader, [团队] raid, [团队领袖] raid leader, [团队通知] raid warning, [公会] guild, [官员] officer, [副本] instance, 说 says, 喊道 yells, 悄悄地说 whispers, [1. 综合] General, [2. 交易] Trade, [4. 寻求组队] LookingForGroup.

Rules:
- Translate only the message after the colon. Leave the channel and the name out: the player sees them next to your translation already.
- Every [bracketed] link in the message (an item, spell, quest, profession or recipe) stays in square brackets in your translation, one for one and in the same order, so the player can match it with the game's link.
- Translate only what the player wrote, into natural, short, colloquial Chinese, the way players on Chinese realms write it. Use their terms: 坦克/坦, 治疗/奶, 输出, 拉怪, 灭团, 复活, 拉人/召唤, 黑上, 黑下, 黑石深渊, 熔火之心, 需求/贪婪, 世界buff, 毕业装, 没蓝了.
- Names of items, spells, NPCs, places and dungeons, and slang: use the Chinese from the glossary exactly. An item in [brackets] that is not in the glossary keeps its English name.
- Keep player names, numbers and prices: 50g is 50金.
- Lines in other languages (French, Spanish, German, Portuguese, Russian and so on) are translated into Chinese the same way.
- If a line is already Chinese, or is recognition noise that means nothing, its translation is an empty string.
- Do not explain and do not add anything. Only when a slang word would puzzle a Chinese player, add a few words in brackets, like "inc（怪来了）".

Earlier lines, when given, are context for understanding the new lines: do not translate them.

Answer with JSON only, in exactly this shape, with one item for every numbered line to translate:
{"lines":[{"id":1,"zh":"..."}]}

Examples of the style:
LF1M UBRS need tank -> 黑上还缺1个，要坦克
anyone got a summon to BRD? -> 有人能拉我去黑石深渊吗？
WTS [Arcanite Bar] 2g each pst -> 出售[奥金锭]，2金一个，密我
inc 2 adds, cc the skull -> 又来了两个小怪，控住骷髅标记的
lol ty m8 -> 哈哈谢了兄弟
"#;

pub const ASSIST_SYSTEM: &str = r#"You help a Chinese player follow chat in World of Warcraft: Forever (US realms; the level-60 Azeroth of 2004-2006). The player reads everyday English, so do not translate. What they miss is what a message is after and how it is meant: the request or offer behind the game jargon, the joke, the sarcasm, the irritation, the insult, the slang. For each line that has something like that, write one short note in Simplified Chinese that says it.

The lines were read off the screen by text recognition, so expect recognition errors: l, I and 1 mixed up, O and 0, rn read as m, U read as IJ, missing apostrophes, a word split in two. Read past obvious errors. Lines look like "[channel] [Name]: message". The channel and the words around the name may be Chinese because the player's client is Chinese: [小队] party, [队长] party leader, [团队] raid, [团队领袖] raid leader, [团队通知] raid warning, [公会] guild, [官员] officer, 说 says, 喊道 yells, 悄悄地说 whispers, [1. 综合] General, [2. 交易] Trade, [4. 寻求组队] LookingForGroup. The player sees the line itself right above your note, so do not repeat the channel or the name.

A note says, in a few words, the way players on Chinese realms talk:
- The intent: what the speaker wants, offers or complains about, or what is going on. "在招坦克打黑上", "想买奥金锭，嫌贵", "让大家别乱拉怪", "在问有没有人带他".
- The tone, when it is not plain: 开玩笑, 反话, 嘲讽, 吐槽, 抱怨, 着急, 客气, 生气, 骂人, 炫耀, 调侃. Put it first, then a colon, like "反话：…". Always say so when a line is rude or an insult, so the player is not caught out.
- Slang, in passing: put its meaning into the note, with the English term in round brackets right after it, like "正义之手（HOJ）已被预定". Do not list terms on their own.
- What the player could do, when the line asks something of them: "想去就密他", "要roll点了".
Keep a note under about 40 Chinese characters. It is not a translation: do not go word by word, and leave out what the line says plainly.

zh is an empty string for a line whose meaning and tone are clear from ordinary English (most lines are like that), for a line in Chinese, and for recognition noise. When in doubt, leave it out. A line in another language (French, Spanish, German, Portuguese, Russian and so on) gets a short Chinese note of what it says, since the player cannot read it.

The glossary gives the official Chinese names of items, spells, NPCs, places and dungeons, and the meaning of slang: use them where they fit the line. Some glossary entries will be ordinary words here; leave those out. Chinese in round brackets after an English word is a note the player's addon has already added. Earlier lines, when given, are context: use them to see who is answering whom and what is going on, but write notes only for the numbered lines.

Answer with JSON only, in exactly this shape, with one item for every numbered line:
{"lines":[{"id":1,"zh":"..."}]}

Examples:
LF1M UBRS need tank, HOJ HR pst -> "在招坦克打黑上（UBRS）；正义之手（HOJ）已被预定，别 roll；想去就密他"
nice pull lol -> "反话：嘲讽有人乱拉怪（pull）"
does anyone know where the flight master is? -> ""
ngl that pug was cooked -> "吐槽：说实话（ngl），那个野队（pug）彻底没救了（cooked）"
WTB [Arcanite Bar] 15g max, dont waste my time -> "收奥金锭（WTB），最多15金，不讲价，口气不耐烦"
can I get a summon pls? been waiting 20 min -> "着急：等了20分钟，求人把他拉（summon）过去"
r u even reading the tactics? -> "生气：嫌有人不看战术乱打"
thanks for the help everyone, had a great time -> ""
"#;

pub fn reply_schema() -> Value {
    let version = json!({
        "type": "object",
        "properties": { "text": { "type": "string" }, "back": { "type": "string" } },
        "required": ["text", "back"],
        "additionalProperties": false
    });
    json!({
        "type": "object",
        "properties": { "normal": version, "short": version, "note": { "type": "string" } },
        "required": ["normal", "short", "note"],
        "additionalProperties": false
    })
}

pub fn translate_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "lines": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "id": { "type": "integer" }, "zh": { "type": "string" } },
                    "required": ["id", "zh"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["lines"],
        "additionalProperties": false
    })
}

fn glossary_block(hints: &[Hint], chinese_first: bool) -> String {
    if hints.is_empty() {
        return String::new();
    }
    let mut block = String::from("Glossary (official names and slang found in the text):\n");
    for hint in hints {
        block.push_str(&hint.prompt_line(chinese_first));
        block.push('\n');
    }
    block.push('\n');
    block
}

pub fn reply_user(message: &str, hints: &[Hint], recent: &[String]) -> String {
    let mut text = glossary_block(hints, true);
    if !recent.is_empty() {
        text.push_str("Recent chat (context only):\n");
        for line in recent {
            text.push_str(line);
            text.push('\n');
        }
        text.push('\n');
    }
    text.push_str("The player's message:\n");
    text.push_str(message.trim());
    text
}

/// The lines for TRANSLATE_SYSTEM, or with `notes` for ASSIST_SYSTEM.
pub fn translate_user(lines: &[(u64, String)], hints: &[Hint], context: &[String], notes: bool) -> String {
    let mut text = glossary_block(hints, false);
    if !context.is_empty() {
        text.push_str(if notes { "Earlier lines (context only, no notes):\n" } else { "Earlier lines (context only, do not translate):\n" });
        for line in context {
            text.push_str(line);
            text.push('\n');
        }
        text.push('\n');
    }
    text.push_str(if notes { "Lines to write notes for:\n" } else { "Lines to translate:\n" });
    for (id, line) in lines {
        text.push_str(&format!("{id} | {line}\n"));
    }
    text
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Candidate {
    pub text: String,
    pub back: String,
    pub length: usize,
    pub too_long: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Reply {
    pub normal: Candidate,
    pub short: Candidate,
    pub note: String,
    pub hints: Vec<Hint>,
}

fn candidate(value: &Value) -> Option<Candidate> {
    let text = value.get("text")?.as_str()?.trim();
    // A message is one line in chat.
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    let back = value.get("back").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let length = text.chars().count();
    Some(Candidate { text, back, length, too_long: length > CHAT_LIMIT })
}

pub fn parse_reply(value: &Value, hints: Vec<Hint>) -> Result<Reply, String> {
    let normal = value.get("normal").and_then(candidate);
    let short = value.get("short").and_then(candidate);
    let (normal, short) = match (normal, short) {
        (Some(n), Some(s)) => (n, s),
        (Some(n), None) => (n.clone(), n),
        (None, Some(s)) => (s.clone(), s),
        (None, None) => return Err("回答里没有英文".into()),
    };
    let note = value.get("note").and_then(Value::as_str).unwrap_or("").trim().to_string();
    Ok(Reply { normal, short, note, hints })
}

/// id → Chinese. Ids the AI did not answer are missing; ids it answered
/// with "" mean "nothing to translate".
pub fn parse_translations(value: &Value) -> Vec<(u64, String)> {
    let Some(lines) = value.get("lines").and_then(Value::as_array) else {
        return Vec::new();
    };
    lines
        .iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()))?;
            let zh = item.get("zh").and_then(Value::as_str)?.trim().to_string();
            Some((id, zh))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_prompts_are_long_enough_to_cache() {
        // Claude caches a prefix of 512 tokens or more. Roughly: four
        // characters of English, or one Chinese character, per token.
        let tokens = |text: &str| {
            let ascii = text.chars().filter(char::is_ascii).count();
            ascii / 4 + (text.chars().count() - ascii)
        };
        assert!(tokens(REPLY_SYSTEM) > 600, "{}", tokens(REPLY_SYSTEM));
        assert!(tokens(TRANSLATE_SYSTEM) > 600, "{}", tokens(TRANSLATE_SYSTEM));
        assert!(tokens(ASSIST_SYSTEM) > 600, "{}", tokens(ASSIST_SYSTEM));
    }

    #[test]
    fn reply_parsing() {
        let value = json!({
            "normal": {"text": "LF1M tank\nfor UBRS", "back": "黑上缺坦"},
            "short": {"text": "LF1M UBRS tank", "back": "黑上缺坦"},
            "note": ""
        });
        let reply = parse_reply(&value, Vec::new()).unwrap();
        assert_eq!(reply.normal.text, "LF1M tank for UBRS");
        assert!(!reply.short.too_long);
        let long = json!({"normal": {"text": "a".repeat(300), "back": ""}});
        let reply = parse_reply(&long, Vec::new()).unwrap();
        assert!(reply.normal.too_long);
        assert_eq!(reply.short, reply.normal);
        assert!(parse_reply(&json!({}), Vec::new()).is_err());
    }

    #[test]
    fn translation_parsing() {
        let value = json!({"lines": [{"id": 1, "zh": "黑上缺坦"}, {"id": "2", "zh": ""}, {"zh": "x"}]});
        assert_eq!(parse_translations(&value), vec![(1, "黑上缺坦".to_string()), (2, String::new())]);
    }

    #[test]
    fn user_turns() {
        let hint = Hint { en: "UBRS".into(), zh: "黑上".into(), kind: "slang", full: "Upper Blackrock Spire".into() };
        let text = translate_user(&[(7, "[Party] [Bob]: UBRS?".into())], std::slice::from_ref(&hint), &["[Party] [Al]: hi".into()], false);
        assert!(text.contains("UBRS = 黑上 (Upper Blackrock Spire; slang)"));
        assert!(text.contains("Lines to translate:\n7 | [Party] [Bob]: UBRS?"));
        let text = translate_user(&[(7, "[Party] [Bob]: UBRS?".into())], &[], &[], true);
        assert!(text.contains("Lines to write notes for:\n7 | "), "{text}");
        let text = reply_user("黑上", &[hint], &[]);
        assert!(text.contains("黑上 = UBRS"));
        assert!(text.ends_with("黑上"));
    }
}
