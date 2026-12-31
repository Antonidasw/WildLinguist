//! Common chat lines that need no AI: "LF1M UBRS need tank pst" is made of
//! patterns in glossary/phrases.txt, with names from the glossary. Only when
//! every word of a message is covered; anything else is for the AI.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::glossary::{is_cjk, item_named, name_rows, official, place_slang};

const PHRASES: &str = include_str!("../../../glossary/phrases.txt");

/// Longer messages are rarely made of patterns alone.
const MOST_TOKENS: usize = 40;

/// The Chinese for a message, if patterns cover all of it.
pub fn translate(body: &str) -> Option<String> {
    let tokens = tokens(body)?;
    if tokens.len() > MOST_TOKENS {
        return None;
    }
    book().translate(&tokens)
}

/// Reads the file in the background, so the first message is not slowed.
pub fn warm_up() {
    std::thread::spawn(|| {
        translate("LF1M UBRS need tank");
    });
}

// Messages as tokens. -------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word {
        /// Lower case, without apostrophes: "dont".
        plain: String,
        /// As written: some short names count only in capitals ("IF").
        raw: String,
    },
    /// What is inside a [link].
    Link(String),
    Mark(char),
}

impl Token {
    fn plain(&self) -> &str {
        match self {
            Token::Word { plain, .. } => plain,
            _ => "",
        }
    }
}

/// None if there is Chinese outside of links and of the notes the addon adds
/// ("UBRS(黑上)").
fn tokens(text: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = text.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '[' {
            let end = i + chars[i..].iter().position(|c| *c == ']')?;
            let inside: String = chars[i + 1..end].iter().collect();
            tokens.push(Token::Link(inside.trim().to_string()));
            i = end + 1;
        } else if (c == '(' || c == '（') && chars.get(i + 1).is_some_and(|c| is_cjk(*c)) {
            i += chars[i..].iter().position(|c| matches!(c, ')' | '）'))? + 1;
        } else if c.is_alphanumeric() && !is_cjk(c) {
            let mut raw = String::new();
            while let Some(&c) = chars.get(i) {
                // "1.5g", "1,000g": one word.
                let in_number = matches!(c, '.' | ',') && i > 0 && digit(i - 1) && digit(i + 1);
                if !(c.is_alphanumeric() && !is_cjk(c) || matches!(c, '\'' | '’') || in_number) {
                    break;
                }
                raw.push(if c == '’' { '\'' } else { c });
                i += 1;
            }
            let raw = raw.trim_matches('\'').to_string();
            tokens.push(Token::Word { plain: raw.replace('\'', "").to_lowercase(), raw });
        } else if is_cjk(c) && !matches!(c, '，' | '。' | '？' | '！' | '：' | '、' | '；' | '（' | '）') {
            return None;
        } else {
            tokens.push(Token::Mark(match c {
                '，' | '、' => ',',
                '。' | '…' => '.',
                '？' => '?',
                '！' => '!',
                '：' => ':',
                '；' => ';',
                '（' => '(',
                '）' => ')',
                // "10-12" is a range, not a pause.
                '-' if i > 0 && digit(i - 1) && digit(i + 1) => '–',
                c => c,
            }));
            i += 1;
        }
    }
    Some(tokens)
}

/// Between two things said.
fn is_pause(token: &Token) -> bool {
    matches!(token, Token::Mark('.' | ',' | '!' | ':' | ';' | '-' | '*' | '(' | ')'))
}

// Patterns. -----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Slot {
    Goal,
    Roles,
    Who,
    Craft,
    Items,
    Price,
    Mark,
}

const SLOTS: [(&str, Slot); 7] = [
    ("{goal}", Slot::Goal),
    ("{roles}", Slot::Roles),
    ("{who}", Slot::Who),
    ("{craft}", Slot::Craft),
    ("{items}", Slot::Items),
    ("{price}", Slot::Price),
    ("{mark}", Slot::Mark),
];

#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Is(Token),
    /// A number, maybe inside a word: "lf#m" is ("lf", "m").
    Number(String, String),
}

#[derive(Debug)]
enum Part {
    /// One of these.
    One(Vec<Vec<Piece>>),
    /// One of these, or nothing.
    Maybe(Vec<Vec<Piece>>),
    Slot(Slot),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Asks {
    No,
    /// Only with a "?".
    Marked,
    /// With or without.
    Always,
}

#[derive(Debug)]
struct Pattern {
    parts: Vec<Part>,
    asks: Asks,
    /// Only after something else.
    after: bool,
    zh: &'static str,
}

/// How far a pattern has got in a message, and what it found.
#[derive(Clone, Debug, Default)]
struct Found {
    at: usize,
    numbers: Vec<String>,
    slots: Vec<(Slot, String)>,
}

fn pieces(text: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for word in text.split_whitespace() {
        match word.split_once('#') {
            Some((before, after)) => pieces.push(Piece::Number(before.to_lowercase(), after.to_lowercase())),
            None => pieces.extend(tokens(word).unwrap_or_default().into_iter().map(Piece::Is)),
        }
    }
    pieces
}

fn parse_pattern(english: &str, zh: &'static str) -> Option<Pattern> {
    let mut rest = english.trim();
    let after = rest.starts_with("+ ");
    rest = rest.trim_start_matches("+ ");
    let mut asks = Asks::No;
    if let Some(before) = rest.strip_suffix("[?]") {
        (rest, asks) = (before.trim_end(), Asks::Always);
    } else if let Some(before) = rest.strip_suffix('?') {
        (rest, asks) = (before.trim_end(), Asks::Marked);
    }
    let mut parts = Vec::new();
    while !rest.is_empty() {
        let (part, length) = match rest.chars().next()? {
            open @ ('(' | '[') => {
                let end = rest.find(if open == '(' { ')' } else { ']' })?;
                let choices = rest[1..end].split('/').map(pieces).collect();
                (if open == '(' { Part::One(choices) } else { Part::Maybe(choices) }, end + 1)
            }
            '{' => {
                let end = rest.find('}')? + 1;
                (Part::Slot(SLOTS.iter().find(|(name, _)| *name == &rest[..end])?.1), end)
            }
            _ => {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                (Part::One(vec![pieces(&rest[..end])]), end)
            }
        };
        parts.push(part);
        rest = rest[length..].trim_start();
    }
    Some(Pattern { parts, asks, after, zh })
}

/// The number in a word like "lf1m"; there, text recognition's l and I for 1.
fn number_in(word: &str, before: &str, after: &str) -> Option<String> {
    let inside = word.strip_prefix(before)?.strip_suffix(after)?;
    let number = if before.is_empty() { inside.to_string() } else { inside.replace(['l', 'i'], "1") };
    (!number.is_empty() && number.len() <= 3 && number.chars().all(|c| c.is_ascii_digit())).then_some(number)
}

fn match_pieces(pieces: &[Piece], tokens: &[Token], mut found: Found) -> Option<Found> {
    for piece in pieces {
        let token = tokens.get(found.at)?;
        match piece {
            Piece::Is(Token::Mark(mark)) if *token == Token::Mark(*mark) => {}
            Piece::Is(wanted) if !wanted.plain().is_empty() && wanted.plain() == token.plain() => {}
            Piece::Number(before, after) => found.numbers.push(number_in(token.plain(), before, after)?),
            _ => return None,
        }
        found.at += 1;
    }
    Some(found)
}

// The book. -----------------------------------------------------------------

/// Words and names for the {slots}, by lower-case English.
type Words = HashMap<&'static str, &'static str>;

#[derive(Default)]
struct Book {
    patterns: Vec<Pattern>,
    goals: Words,
    /// Places whose short names count only in capitals.
    exact_goals: Words,
    roles: Words,
    classes: Words,
    specs: Words,
    crafts: Words,
    items: Words,
    marks: Words,
    /// Lines of the file that make no sense, for the test.
    bad: Vec<&'static str>,
}

/// Zones whose name is an ordinary word.
const NOT_PLACES: &[&str] = &[
    "city", "camp", "farm", "ruins", "den", "mine", "mines", "prison", "coil", "loch", "lighthouse", "blacksmith", "stables", "crafting",
    "overlook", "comb", "vice", "maul", "reservoir", "hatchery", "cleft", "cauldron", "stockpile", "cemetary", "sanctum", "uplands",
    "headland", "moonwell", "undercroft", "harborage", "quagmire", "outland", "waterworks", "bulwark", "marshlands", "longshore", "unsinkable",
];

fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(read_book)
}

fn read_book() -> Book {
    let mut book = Book::default();
    for line in PHRASES.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((english, zh)) = line.split_once(" | ") else {
            book.bad.push(line);
            continue;
        };
        let zh = zh.trim();
        if let Some(words) = line.strip_prefix('@') {
            let (kind, english) = words.split_once(' ').unwrap_or_default();
            let english = english.split(" | ").next().unwrap_or("");
            let map = match kind {
                "goal" => &mut book.goals,
                "role" => &mut book.roles,
                "class" => &mut book.classes,
                "spec" => &mut book.specs,
                "craft" => &mut book.crafts,
                "item" => &mut book.items,
                "mark" => &mut book.marks,
                _ => {
                    book.bad.push(line);
                    continue;
                }
            };
            for word in english.split(',') {
                map.insert(lowercase(word.trim()), zh);
            }
        } else if let Some(pattern) = parse_pattern(english, zh) {
            book.patterns.push(pattern);
        } else {
            book.bad.push(line);
        }
    }
    for (form, zh) in place_slang() {
        match form.strip_prefix('=') {
            Some(exact) => book.exact_goals.insert(exact, zh),
            None => book.goals.insert(lowercase(form), zh),
        };
    }
    for (_, en, zh) in name_rows().filter(|(kind, _, _)| *kind == "zone") {
        let en = lowercase(en);
        let short = en.strip_prefix("the ").unwrap_or(en);
        if !NOT_PLACES.contains(&short) {
            book.goals.entry(en).or_insert(zh);
            book.goals.entry(short).or_insert(zh);
        }
    }
    book
}

/// Read once and kept for good, like the names themselves.
fn lowercase(text: &'static str) -> &'static str {
    if text.chars().any(char::is_uppercase) {
        Box::leak(text.to_lowercase().into_boxed_str())
    } else {
        text
    }
}

/// Up to `most` words from `at` on, as a name would be written.
fn name_at(tokens: &[Token], at: usize, count: usize) -> Option<String> {
    let words: Option<Vec<String>> = tokens
        .get(at..at + count)?
        .iter()
        .map(|t| match t {
            Token::Word { raw, .. } => Some(raw.to_lowercase()),
            _ => None,
        })
        .collect();
    Some(words?.join(" "))
}

fn longest(words: &Words, tokens: &[Token], at: usize) -> Option<(usize, &'static str)> {
    (1..=5).rev().find_map(|n| Some((at + n, *words.get(name_at(tokens, at, n)?.as_str())?)))
}

/// Between two things in a list, and how it is written in Chinese.
fn joiner(tokens: &[Token], at: usize) -> Option<(usize, &'static str)> {
    match tokens.get(at)? {
        Token::Mark(',') => match tokens.get(at + 1).map(Token::plain) {
            Some("and") => Some((at + 2, "、")),
            Some("or") => Some((at + 2, "或")),
            _ => Some((at + 1, "、")),
        },
        Token::Mark('&' | '+') => Some((at + 1, "、")),
        Token::Mark('/') => Some((at + 1, "/")),
        token => match token.plain() {
            "and" | "n" => Some((at + 1, "、")),
            "or" => Some((at + 1, "或")),
            _ => None,
        },
    }
}

fn whole_number(token: Option<&Token>) -> Option<&str> {
    let word = token?.plain();
    (!word.is_empty() && word.len() <= 4 && word.chars().all(|c| c.is_ascii_digit())).then_some(word)
}

/// "20", "20x" or "x20".
fn count(token: Option<&Token>) -> Option<(&str, bool)> {
    if let Some(number) = whole_number(token) {
        return Some((number, false));
    }
    let word = token?.plain();
    let number = word.strip_suffix('x').or_else(|| word.strip_prefix('x'))?;
    (!number.is_empty() && number.chars().all(|c| c.is_ascii_digit())).then_some((number, true))
}

impl Book {
    fn translate(&self, tokens: &[Token]) -> Option<String> {
        let first = tokens.iter().position(|t| !is_pause(t))?;
        // From each token to the end: how many patterns it takes at least,
        // and the Chinese.
        let mut best: Vec<Option<(usize, String)>> = vec![None; tokens.len() + 1];
        best[tokens.len()] = Some((0, String::new()));
        for at in (first..tokens.len()).rev() {
            if is_pause(&tokens[at]) {
                best[at] = best[at + 1].clone();
                continue;
            }
            for pattern in self.patterns.iter().filter(|p| !(p.after && at == first)) {
                for found in self.matches(pattern, tokens, at) {
                    let Some(next) = after_asking(pattern.asks, tokens, found.at) else { continue };
                    let Some((patterns, rest)) = &best[next] else { continue };
                    if best[at].as_ref().is_none_or(|(fewest, _)| patterns + 1 < *fewest) {
                        let mut zh = fill(pattern.zh, &found);
                        if !rest.is_empty() {
                            if !zh.ends_with('？') {
                                zh.push('，');
                            }
                            zh.push_str(rest);
                        }
                        best[at] = Some((patterns + 1, zh));
                    }
                }
            }
        }
        best[first].take().map(|(_, zh)| zh)
    }

    /// Every way the pattern matches from `at` on.
    fn matches(&self, pattern: &Pattern, tokens: &[Token], at: usize) -> Vec<Found> {
        let mut found = vec![Found { at, ..Found::default() }];
        for (i, part) in pattern.parts.iter().enumerate() {
            let mut next = Vec::new();
            for so_far in found {
                let mut start = so_far.clone();
                while i > 0 && matches!(tokens.get(start.at), Some(Token::Mark(',' | ':' | '-' | '*'))) {
                    start.at += 1;
                }
                match part {
                    Part::One(choices) => next.extend(choices.iter().filter_map(|c| match_pieces(c, tokens, start.clone()))),
                    Part::Maybe(choices) => {
                        next.extend(choices.iter().filter_map(|c| match_pieces(c, tokens, start.clone())));
                        next.push(so_far);
                    }
                    Part::Slot(slot) => next.extend(self.slot(*slot, tokens, start.at).into_iter().map(|(at, zh)| {
                        let mut found = Found { at, ..start.clone() };
                        found.slots.push((*slot, zh));
                        found
                    })),
                }
            }
            if next.is_empty() {
                return next;
            }
            found = next;
        }
        found
    }

    /// What a slot can be from `at` on: where it ends, and its Chinese.
    fn slot(&self, slot: Slot, tokens: &[Token], at: usize) -> Vec<(usize, String)> {
        let one = |found: Option<(usize, &'static str)>| found.map(|(end, zh)| (end, zh.to_string())).into_iter().collect();
        match slot {
            Slot::Goal => self.goal(tokens, at),
            Slot::Roles => self.role_list(tokens, at),
            Slot::Who => self.who(tokens, at).into_iter().collect(),
            Slot::Craft => one(longest(&self.crafts, tokens, at)),
            Slot::Items => self.item_list(tokens, at),
            Slot::Price => price(tokens, at).into_iter().collect(),
            Slot::Mark => one(longest(&self.marks, tokens, at)),
        }
    }

    fn place(&self, tokens: &[Token], at: usize) -> Option<(usize, &'static str)> {
        if let Some(Token::Word { raw, .. }) = tokens.get(at) {
            if let Some(zh) = self.exact_goals.get(raw.as_str()) {
                return Some((at + 1, zh));
            }
        }
        longest(&self.goals, tokens, at)
    }

    /// "UBRS", "SM lib/cath", "Westfall quests", "BRD run".
    fn goal(&self, tokens: &[Token], at: usize) -> Vec<(usize, String)> {
        const WINGS: [&str; 4] = ["墓地", "图书馆", "武器库", "大教堂"];
        let mut found = Vec::new();
        let mut zh = String::new();
        let mut at = at;
        while let Some((end, name)) = self.place(tokens, at) {
            zh.push_str(name);
            at = end;
            if let Some((end, more)) = self.place(tokens, at) {
                if name == "血色" && WINGS.contains(&more) || matches!(more, "任务" | "精英任务") {
                    zh.push_str(more);
                    at = end;
                }
            }
            found.push((at, zh.clone()));
            if matches!(tokens.get(at).map(Token::plain), Some("run" | "runs")) {
                found.push((at + 1, zh.clone()));
            }
            let Some((next, join)) = joiner(tokens, at) else { break };
            zh.push_str(join);
            at = next;
        }
        found
    }

    /// "tank", "mage", "prot warrior", "resto healer", "warrior tank".
    fn role(&self, tokens: &[Token], at: usize) -> Option<(usize, String)> {
        let role_of = |class: &str, at: usize| {
            longest(&self.roles, tokens, at).filter(|(_, role)| match *role {
                "坦克" => matches!(class, "战士" | "圣骑士" | "德鲁伊"),
                "治疗" => matches!(class, "牧师" | "圣骑士" | "德鲁伊" | "萨满"),
                role => role == "输出",
            })
        };
        if let Some((end, spec)) = longest(&self.specs, tokens, at) {
            if let Some((end, class)) = longest(&self.classes, tokens, end) {
                return Some(match role_of(class, end) {
                    Some((end, role)) => (end, format!("{spec}{class}{role}")),
                    None => (end, format!("{spec}{class}")),
                });
            }
            return longest(&self.roles, tokens, end).map(|(end, role)| (end, format!("{spec}{role}")));
        }
        if let Some((end, class)) = longest(&self.classes, tokens, at) {
            return Some(match role_of(class, end) {
                Some((end, role)) => (end, format!("{class}{role}")),
                None => (end, class.to_string()),
            });
        }
        longest(&self.roles, tokens, at).map(|(end, role)| (end, role.to_string()))
    }

    /// "tank", "tank and 2 dps", "tank heals".
    fn role_list(&self, tokens: &[Token], at: usize) -> Vec<(usize, String)> {
        let mut found = Vec::new();
        let mut zh = String::new();
        let mut at = at;
        loop {
            let mut number = None;
            if let Some((digits, _)) = count(tokens.get(at)).filter(|(d, _)| d.len() < 3 && *d <= "40") {
                number = Some(digits);
                at += 1;
                if tokens.get(at).map(Token::plain) == Some("more") {
                    at += 1;
                }
            }
            // "60 tank" is a level.
            if number.is_some_and(|n| n.parse::<u32>().is_ok_and(|n| n > 10)) {
                break;
            }
            let Some((end, role)) = self.role(tokens, at) else { break };
            if let Some(number) = number {
                zh.push_str(&format!("{number}个"));
            }
            zh.push_str(&role);
            at = end;
            found.push((at, zh.clone()));
            match joiner(tokens, at) {
                Some((next, join)) => {
                    zh.push_str(join);
                    at = next;
                }
                None => zh.push('、'),
            }
        }
        found
    }

    /// "23 mage", "lvl 23 prot warrior", "mage 23", "2 dps", "tank".
    fn who(&self, tokens: &[Token], at: usize) -> Option<(usize, String)> {
        let level_word = |token: Option<&Token>| matches!(token.map(Token::plain), Some("lvl" | "level" | "lv"));
        let mut at = at;
        let said = level_word(tokens.get(at));
        at += usize::from(said);
        let mut number = whole_number(tokens.get(at));
        if number.is_none() && !said {
            number = tokens.get(at).and_then(|t| t.plain().strip_prefix("lvl")).filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        }
        if said && number.is_none() {
            return None;
        }
        at += usize::from(number.is_some());
        let (mut end, role) = self.role(tokens, at)?;
        if number.is_none() {
            // "mage lvl 23", "mage 23"
            let said = level_word(tokens.get(end));
            if let Some(level) = whole_number(tokens.get(end + usize::from(said))) {
                if said || level.parse::<u32>().is_ok_and(|n| (10..=60).contains(&n)) {
                    end += 1 + usize::from(said);
                    return Some((end, format!("{level}级{role}")));
                }
            }
        }
        Some((
            end,
            match number.map(|n| (n, n.parse::<u32>().unwrap_or(0))) {
                Some((n, value)) if value > 5 || said => format!("{n}级{role}"),
                Some((n, _)) => format!("{n}个{role}"),
                None => role,
            },
        ))
    }

    fn item(&self, tokens: &[Token], at: usize) -> Option<(usize, String)> {
        if let Token::Link(inside) = tokens.get(at)? {
            // One the game does not know by this name stays as it is.
            return Some((at + 1, format!("[{}]", official(inside).unwrap_or(inside))));
        }
        let named = (2..=8).rev().find_map(|n| {
            let name = name_at(tokens, at, n)?;
            let zh = item_named(&name).or_else(|| item_named(name.strip_suffix('s')?))?;
            Some((at + n, zh))
        });
        named.or_else(|| longest(&self.items, tokens, at)).map(|(end, zh)| (end, zh.to_string()))
    }

    /// "[A] 5g, 20 [B] 10s each", "2 stacks of linen".
    fn item_list(&self, tokens: &[Token], at: usize) -> Vec<(usize, String)> {
        struct One {
            zh: String,
            price: Option<String>,
            join: &'static str,
        }
        let render = |list: &[One]| {
            let mut zh = String::new();
            for (i, one) in list.iter().enumerate() {
                zh.push_str(&one.zh);
                if let Some(price) = &one.price {
                    zh.push_str(if list.len() == 1 { "，" } else { " " });
                    zh.push_str(price);
                }
                if i + 1 < list.len() {
                    zh.push_str(one.join);
                }
            }
            zh
        };
        let mut found = Vec::new();
        let mut list: Vec<One> = Vec::new();
        let mut at = at;
        // After "[A] 5" and then "[B]", the 5 could belong to either.
        let mut apart = true;
        loop {
            let word = |at: usize| tokens.get(at).map(Token::plain).unwrap_or("");
            let mut amount = String::new();
            if let Some((number, marked)) = count(tokens.get(at)).filter(|(_, marked)| apart || *marked) {
                at += 1;
                amount = format!("×{number}");
                if !marked && matches!(word(at), "stack" | "stacks") {
                    at += 1 + usize::from(word(at + 1) == "of");
                    amount = format!("{number}组");
                }
            } else if apart && matches!(word(at), "stack" | "stacks") && word(at + 1) == "of" {
                at += 2;
                amount = "一组".into();
            } else if apart && word(at) == "a" && word(at + 1) == "stack" && word(at + 2) == "of" {
                at += 3;
                amount = "一组".into();
            }
            let Some((end, mut zh)) = self.item(tokens, at) else { break };
            at = end;
            if amount.is_empty() {
                if let Some((number, true)) = count(tokens.get(at)) {
                    at += 1;
                    amount = format!("×{number}");
                }
            }
            zh.push_str(&amount);
            list.push(One { zh, price: None, join: "、" });
            found.push((at, render(&list)));
            let mut paid = at;
            while matches!(tokens.get(paid), Some(Token::Mark('-' | ':' | '@' | '=' | ','))) || matches!(word(paid), "for" | "at") {
                paid += 1;
            }
            if let Some((end, price)) = price(tokens, paid) {
                at = end;
                list.last_mut().expect("just added").price = Some(price);
                found.push((at, render(&list)));
            }
            match joiner(tokens, at) {
                Some((next, join)) => {
                    list.last_mut().expect("just added").join = join;
                    at = next;
                    apart = true;
                }
                None if matches!(tokens.get(at), Some(Token::Link(_))) => apart = false,
                None => break,
            }
        }
        found
    }
}

/// "50g", "1g50s", "1g 50s", "5 gold each", "20s/stack".
fn price(tokens: &[Token], at: usize) -> Option<(usize, String)> {
    let coin = |word: &str| match word {
        "g" | "gold" => Some("金"),
        "s" | "silver" => Some("银"),
        "c" | "copper" => Some("铜"),
        _ => None,
    };
    let is_number = |text: &str| text.starts_with(|c: char| c.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ','));
    let mut zh = String::new();
    let mut end = at;
    while let Some(token) = tokens.get(end) {
        let word = token.plain();
        if is_number(word) {
            // "5 gold"
            let Some(unit) = tokens.get(end + 1).and_then(|t| coin(t.plain())) else { break };
            zh.push_str(word);
            zh.push_str(unit);
            end += 2;
            continue;
        }
        // "1g50s"
        let mut rest = word;
        let mut part = String::new();
        while !rest.is_empty() {
            let digits = rest.find(|c: char| c.is_alphabetic()).unwrap_or(rest.len());
            let letters = rest[digits..].find(|c: char| !c.is_alphabetic()).map_or(rest.len(), |n| digits + n);
            match coin(&rest[digits..letters]) {
                Some(unit) if is_number(&rest[..digits]) => {
                    part.push_str(&rest[..digits]);
                    part.push_str(unit);
                }
                _ => break,
            }
            rest = &rest[letters..];
        }
        if part.is_empty() || !rest.is_empty() {
            break;
        }
        zh.push_str(&part);
        end += 1;
    }
    if zh.is_empty() {
        return None;
    }
    let word = |at: usize| tokens.get(at).map(Token::plain).unwrap_or("");
    let of = |word: &str| match word {
        "ea" | "each" | "piece" => Some("一个"),
        "stack" | "stk" => Some("一组"),
        "run" => Some("一次"),
        "hour" | "hr" => Some("一小时"),
        _ => None,
    };
    let slash = tokens.get(end) == Some(&Token::Mark('/'));
    if let (true, Some(per)) = (slash || matches!(word(end), "per" | "a"), of(word(end + 1))) {
        return Some((end + 2, zh + per));
    }
    if matches!(word(end), "ea" | "each" | "apiece") {
        return Some((end + 1, zh + "一个"));
    }
    Some((end, zh))
}

/// Past the "?" after a question; None if there is one where none belongs,
/// or none where one must be.
fn after_asking(asks: Asks, tokens: &[Token], at: usize) -> Option<usize> {
    let mut end = at;
    let mut marked = false;
    while let Some(Token::Mark(mark @ ('?' | '!' | '.'))) = tokens.get(end) {
        marked |= *mark == '?';
        end += 1;
    }
    match (asks, marked) {
        (Asks::No, true) | (Asks::Marked, false) => None,
        _ => Some(end),
    }
}

fn fill(zh: &str, found: &Found) -> String {
    let mut filled = String::new();
    let mut numbers = found.numbers.iter();
    for c in zh.chars() {
        match c {
            '#' => filled.push_str(numbers.next().map_or("", String::as_str)),
            c => filled.push(c),
        }
    }
    for (name, slot) in SLOTS {
        if let Some((_, value)) = found.slots.iter().find(|(s, _)| *s == slot) {
            filled = filled.replace(name, value);
        }
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zh(text: &str) -> String {
        translate(text).unwrap_or_default()
    }

    #[test]
    fn the_file_makes_sense() {
        let book = book();
        assert_eq!(book.bad, Vec::<&str>::new());
        assert!(book.patterns.len() > 400, "{}", book.patterns.len());
        for pattern in &book.patterns {
            let mut slots: Vec<&str> = Vec::new();
            for part in &pattern.parts {
                match part {
                    Part::Slot(slot) => slots.push(SLOTS.iter().find(|(_, s)| s == slot).unwrap().0),
                    Part::One(choices) | Part::Maybe(choices) => {
                        assert!(choices.iter().all(|c| !c.is_empty()), "an empty choice: {pattern:?}");
                        // The Chinese has a place for each number, whichever
                        // is chosen.
                        let numbers = |c: &Vec<Piece>| c.iter().filter(|p| matches!(p, Piece::Number(..))).count();
                        assert!(choices.iter().all(|c| numbers(c) == numbers(&choices[0])), "{pattern:?}");
                        assert!(matches!(part, Part::One(_)) || numbers(&choices[0]) == 0, "{pattern:?}");
                    }
                }
            }
            for slot in &slots {
                assert_eq!(pattern.zh.matches(slot).count(), 1, "{pattern:?}");
                assert_eq!(slots.iter().filter(|s| s == &slot).count(), 1, "{pattern:?}");
            }
            assert_eq!(pattern.zh.matches('{').count(), slots.len(), "{pattern:?}");
            let numbers: usize = pattern
                .parts
                .iter()
                .map(|p| match p {
                    Part::One(choices) => choices[0].iter().filter(|p| matches!(p, Piece::Number(..))).count(),
                    _ => 0,
                })
                .sum();
            assert_eq!(pattern.zh.matches('#').count(), numbers, "{pattern:?}");
            assert_eq!(pattern.asks != Asks::No, pattern.zh.ends_with('？'), "{pattern:?}");
        }
    }

    /// No two patterns give the same words different meanings.
    #[test]
    fn one_meaning_each() {
        let mut seen: HashMap<String, (&str, bool)> = HashMap::new();
        let mut twice = Vec::new();
        for pattern in &book().patterns {
            let mut all = vec![String::new()];
            for part in &pattern.parts {
                let choices: Vec<String> = match part {
                    Part::Slot(slot) => vec![format!("{slot:?}")],
                    Part::One(c) => c.iter().map(|c| format!("{c:?}")).collect(),
                    Part::Maybe(c) => c.iter().map(|c| format!("{c:?}")).chain([String::new()]).collect(),
                };
                all = all.iter().flat_map(|a| choices.iter().map(move |c| format!("{a}{c}"))).collect();
            }
            for text in all {
                let asks = pattern.asks;
                let ways = [(asks != Asks::Marked).then_some("."), (asks != Asks::No).then_some("?")];
                for way in ways.into_iter().flatten() {
                    // Said on its own, or after something else.
                    if let Some((other, after)) = seen.insert(format!("{text}{way}"), (pattern.zh, pattern.after)) {
                        if other != pattern.zh && after == pattern.after {
                            twice.push(format!("{other} / {}: {text}", pattern.zh));
                        }
                    }
                }
            }
        }
        assert!(twice.is_empty(), "{}", twice.join("\n"));
    }

    #[test]
    fn group_finding() {
        assert_eq!(zh("LF1M UBRS need tank pst"), "黑上还缺1人，要坦克，密我");
        assert_eq!(zh("LFlM UBRS"), "黑上还缺1人");
        assert_eq!(zh("LFM BRD, tank and 2 dps!"), "黑石深渊缺坦克、2个输出");
        assert_eq!(zh("LFM UBRS(黑上) need heals"), "黑上缺治疗");
        assert_eq!(zh("LF tank for Scarlet Monastery"), "血色修道院找坦克");
        assert_eq!(zh("LFM SM lib/cath"), "血色图书馆/大教堂缺人");
        assert_eq!(zh("23 mage LFG Deadmines"), "23级法师求组死矿");
        assert_eq!(zh("lvl 45 prot warrior LFG ZF"), "45级防护战士求组祖尔法拉克");
        assert_eq!(zh("2 dps LFG BRD"), "2个输出求组黑石深渊");
        assert_eq!(zh("anyone for Westfall quests?"), "有人去西部荒野任务吗？");
        assert_eq!(zh("hunter 18 LFG strat live"), "18级猎人求组斯坦索姆活人区");
        assert_eq!(zh("LFM Stocks need healer then gtg"), "监狱缺治疗，齐了就走");
    }

    #[test]
    fn trade() {
        assert_eq!(zh("WTS [Arcanite Bar] 2g each pst"), "出售[奥金锭]，2金一个，密我");
        assert_eq!(zh("WTS [奥金锭] 2g ea"), "出售[奥金锭]，2金一个");
        assert_eq!(zh("WTB 20 Black Lotus 50g ea, pst"), "收购黑莲花×20，50金一个，密我");
        assert_eq!(zh("WTS [Black Lotus] 50g [Arcanite Bar] 1g50s"), "出售[黑莲花] 50金、[奥金锭] 1金50银");
        assert_eq!(zh("WTS 2 stacks of linen 20s/stack"), "出售亚麻布2组，20银一组");
        assert_eq!(zh("anyone selling [Runecloth]?"), "有人卖[符文布]吗？");
        assert_eq!(zh("LF enchanter, have mats, will tip"), "找附魔师，材料我有，给小费");
        assert_eq!(zh("WTB port to IF"), "求传送门去铁炉堡");
        // An item of the shop's own: its name stays, in its brackets.
        assert_eq!(zh("WTS [Some New Thing] 5g"), "出售[Some New Thing]，5金");
    }

    #[test]
    fn in_a_dungeon() {
        assert_eq!(zh("ty all"), "谢谢");
        assert_eq!(zh("thanks for the run guys!"), "谢谢大家，打得很顺");
        assert_eq!(zh("don't pull"), "先别拉怪");
        assert_eq!(zh("sheep moon, sap star"), "羊月亮，闷棍星星");
        assert_eq!(zh("inc 2"), "来了2个");
        assert_eq!(zh("brb 5 min"), "离开5分钟");
        assert_eq!(zh("1 sec"), "稍等一下");
        assert_eq!(zh("ready?"), "准备好了吗？");
        assert_eq!(zh("ready"), "准备好了");
        assert_eq!(zh("who has the quest"), "谁有任务？");
    }

    #[test]
    fn everything_else_is_for_the_ai() {
        for text in [
            // A word that is not covered.
            "LF1M UBRS need tank who knows the jump run",
            "WTS [Arcanite Bar] 2g each, not a gnome pst",
            // Which one?
            "LFM DM",
            // A number that could be a price or a count, or has no meaning.
            "WTS [Arcanite Bar] 5 [Black Lotus] 10",
            "WTS [Arcanite Bar] 10-20g",
            "WTS [Arcanite Bar] ~20g",
            "LFM 60 tank UBRS",
            // A question where none was foreseen.
            "LFM UBRS?",
            "still LFM",
            // Too much depends on what was said before.
            "inc",
            "ok",
            "gg",
            "pst if you dare",
            "黑上来个奶",
            "",
            "?",
        ] {
            assert_eq!(translate(text), None, "{text}");
        }
    }

    #[test]
    fn single_items_have_their_official_names() {
        for (en, zh) in &book().items {
            if let Some(official) = official(en) {
                assert_eq!(official, *zh, "{en}");
            }
        }
        assert_eq!(official("wool cloth"), book().items.get("wool").copied());
    }

    #[test]
    fn quick() {
        translate("warm up");
        let started = std::time::Instant::now();
        for _ in 0..20 {
            translate("LF1M UBRS need tank and healer, have summons, last spot, then gtg, whisper me for invite but not if you are a gnome");
        }
        // Even unoptimized; a reading of the screen takes much longer.
        assert!(started.elapsed().as_millis() < 1000, "{:?}", started.elapsed());
    }
}
