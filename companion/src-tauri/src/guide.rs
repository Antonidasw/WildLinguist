//! What the companion knows about the game: quests, who gives them and
//! where, where items come from, dungeons, bosses and zones
//! (data/guide.tsv, made by tools/build_guide_data.py). No AI and no
//! network: it is looked up here, shown to the player as it is, and given to
//! the AI so that answers come from data instead of from memory.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::OnceLock;

use aho_corasick::{AhoCorasick, AhoCorasickKind, MatchKind};
use serde::{Deserialize, Serialize};

use crate::glossary;

const GUIDE: &str = include_str!("../data/guide.tsv");

/// Said wherever quests, places and drops are shown.
pub const SOURCE_OLD: &str = "经典旧世资料（无限可能有改动）";
pub const SOURCE_NEW: &str = "无限客户端数据";

/// Classes, with their bit in quests' class masks.
pub const CLASSES: [(&str, &str, u32); 9] = [
    ("warrior", "战士", 1),
    ("paladin", "圣骑士", 2),
    ("hunter", "猎人", 4),
    ("rogue", "潜行者", 8),
    ("priest", "牧师", 16),
    ("shaman", "萨满祭司", 64),
    ("mage", "法师", 128),
    ("warlock", "术士", 256),
    ("druid", "德鲁伊", 1024),
];

/// Races, with their side and their bit in quests' race masks (0 for the
/// new ones, which the old quests do not know).
pub const RACES: [(&str, &str, char, u32); 10] = [
    ("human", "人类", 'A', 1),
    ("dwarf", "矮人", 'A', 4),
    ("nightelf", "暗夜精灵", 'A', 8),
    ("gnome", "侏儒", 'A', 64),
    ("skyborne_alliance", "高阶会天裔（联盟）", 'A', 0),
    ("orc", "兽人", 'H', 2),
    ("undead", "亡灵", 'H', 16),
    ("tauren", "牛头人", 'H', 32),
    ("troll", "巨魔", 'H', 128),
    ("skyborne_horde", "塑风者天裔（部落）", 'H', 0),
];

pub const MAX_LEVEL: u32 = 60;

/// The zone each race starts in, and the city its trainers are in.
const HOMES: [(&str, u32, u32); 10] = [
    ("human", 12, 1519),
    ("dwarf", 1, 1537),
    ("nightelf", 141, 1657),
    ("gnome", 1, 1537),
    ("skyborne_alliance", 16593, 1519),
    ("orc", 14, 1637),
    ("undead", 85, 1497),
    ("tauren", 215, 1638),
    ("troll", 14, 1637),
    ("skyborne_horde", 16593, 1637),
];

/// The player's character, as they entered it; all of it may be missing.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Character {
    /// 0: not given.
    pub level: u32,
    /// An id of RACES, or "".
    pub race: String,
    /// An id of CLASSES, or "".
    pub class: String,
    /// Anything else to go by: talents, professions, what they like to do.
    pub about: String,
}

impl Character {
    pub fn normalize(&mut self) {
        self.level = self.level.min(MAX_LEVEL);
        if !RACES.iter().any(|r| r.0 == self.race) {
            self.race.clear();
        }
        if !CLASSES.iter().any(|c| c.0 == self.class) {
            self.class.clear();
        }
        self.about = self.about.trim().chars().take(200).collect();
    }

    fn side(&self) -> Option<char> {
        RACES.iter().find(|r| r.0 == self.race).map(|r| r.2)
    }

    fn race_bit(&self) -> u32 {
        RACES.iter().find(|r| r.0 == self.race).map_or(0, |r| r.3)
    }

    fn class_bit(&self) -> u32 {
        CLASSES.iter().find(|c| c.0 == self.class).map_or(0, |c| c.2)
    }

    /// "23 级 人类 战士，联盟。…", or "" when nothing is known.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if self.level > 0 {
            parts.push(format!("{} 级", self.level));
        }
        if let Some(race) = RACES.iter().find(|r| r.0 == self.race) {
            parts.push(race.1.to_string());
        }
        if let Some(class) = CLASSES.iter().find(|c| c.0 == self.class) {
            parts.push(class.1.to_string());
        }
        let mut text = parts.join(" ");
        if let Some(side) = self.side() {
            let _ = write!(text, "，{}", side_name(side));
        }
        if !self.about.is_empty() {
            if !text.is_empty() {
                text.push('。');
            }
            text.push_str(&self.about);
        }
        text
    }
}

fn side_name(side: char) -> &'static str {
    if side == 'A' {
        "联盟"
    } else {
        "部落"
    }
}

/// Something in the guide: a quest, item, NPC, object, zone or dungeon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ref {
    Quest(u32),
    Item(u32),
    Unit(u32),
    Object(u32),
    Zone(u32),
    Dungeon(u32),
}

impl Ref {
    /// "q166": what the AI and the page call it.
    pub fn key(self) -> String {
        match self {
            Ref::Quest(id) => format!("q{id}"),
            Ref::Item(id) => format!("i{id}"),
            Ref::Unit(id) => format!("u{id}"),
            Ref::Object(id) => format!("o{id}"),
            Ref::Zone(id) => format!("z{id}"),
            Ref::Dungeon(id) => format!("d{id}"),
        }
    }

    fn parse(text: &str) -> Option<Ref> {
        let id = text.get(1..)?.parse().ok()?;
        Some(match text.as_bytes()[0] {
            b'q' => Ref::Quest(id),
            b'i' => Ref::Item(id),
            b'u' => Ref::Unit(id),
            b'o' => Ref::Object(id),
            b'z' => Ref::Zone(id),
            b'd' => Ref::Dungeon(id),
            _ => return None,
        })
    }

    pub fn from_key(key: &str) -> Option<Ref> {
        let found = Ref::parse(key)?;
        guide().names(found).map(|_| found)
    }
}

/// One entry, written out for the player and the AI alike.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Fact {
    pub key: String,
    /// quest, item, npc, object, zone, dungeon; or wiki.
    pub kind: &'static str,
    pub zh: String,
    pub en: String,
    pub text: String,
    pub source: String,
    /// A page to open, for the wiki; else "".
    pub url: String,
}

struct Zone {
    en: &'static str,
    zh: &'static str,
    low: u32,
    high: u32,
    side: Option<char>,
    city: bool,
    note: &'static str,
}

struct Boss {
    unit: u32,
    zh: &'static str,
    en: &'static str,
}

struct Dungeon {
    en: &'static str,
    zh: &'static str,
    low: u32,
    high: u32,
    side: Option<char>,
    area: u32,
    raid: bool,
    new: bool,
    bosses: Vec<Boss>,
    note: &'static str,
}

struct Unit {
    en: &'static str,
    zh: &'static str,
    low: u32,
    high: u32,
    rank: u8,
    side: Option<char>,
    place: &'static str,
}

struct Object {
    en: &'static str,
    zh: &'static str,
    place: &'static str,
}

struct Item {
    en: &'static str,
    zh: &'static str,
    quality: u8,
    level: u32,
    slot: u8,
    sources: &'static str,
}

struct Quest {
    en: &'static str,
    zh: &'static str,
    level: u32,
    min: u32,
    side: Option<char>,
    races: u32,
    classes: u32,
    skill: u32,
    event: bool,
    start: &'static str,
    end: &'static str,
    needs: &'static str,
    before: &'static str,
    after: &'static str,
    text: &'static str,
}

struct Guide {
    build: &'static str,
    zones: HashMap<u32, Zone>,
    /// Names of places that are not zones of their own.
    areas: HashMap<u32, &'static str>,
    dungeons: HashMap<u32, Dungeon>,
    units: HashMap<u32, Unit>,
    objects: HashMap<u32, Object>,
    items: HashMap<u32, Item>,
    quests: HashMap<u32, Quest>,
    /// What a unit drops (chance in percent, 0 if not known) and sells.
    drops: HashMap<u32, Vec<(u32, f64)>>,
    /// Quests an item, unit or object is wanted for or gives.
    wanted: HashMap<Ref, Vec<u32>>,
    gives: HashMap<Ref, Vec<u32>>,
    /// Quests that start in a zone.
    quests_in: HashMap<u32, Vec<u32>>,
    by_zh: HashMap<&'static str, Vec<Ref>>,
    by_en: HashMap<String, Vec<Ref>>,
    in_chinese: AhoCorasick,
    in_english: AhoCorasick,
    english: Vec<String>,
}

/// Built when first asked for: it takes some 25 MB, which those who never
/// open 问伴侣 need not spend.
fn guide() -> &'static Guide {
    static GUIDE_DATA: OnceLock<Guide> = OnceLock::new();
    GUIDE_DATA.get_or_init(build)
}

/// The game build the data is from.
pub fn game_build() -> &'static str {
    guide().build
}

fn number(text: &str) -> u32 {
    text.parse().unwrap_or(0)
}

fn side(text: &str) -> Option<char> {
    text.chars().next()
}

fn refs(list: &str) -> impl Iterator<Item = Ref> + '_ {
    list.split(',').filter_map(Ref::parse)
}

/// Other names dungeons go by in chat that neither the slang glossary nor
/// their official names cover. Checked against the glossary's full names.
fn slang_dungeons(dungeons: &HashMap<u32, Dungeon>) -> Vec<(&'static str, u32)> {
    let mut found = Vec::new();
    for (forms, full) in glossary::dungeon_slang() {
        let full = full.to_lowercase();
        // "Deadmines / Dire Maul" is two; a wing's full name holds its dungeon's.
        let matching: Vec<u32> = dungeons
            .iter()
            .filter(|(_, d)| {
                let name = d.en.to_lowercase();
                let name = name.trim_start_matches("the ").trim_end_matches("'s lair");
                full.contains(name) || (name == "blackrock spire" && full.contains("blackrock spire"))
            })
            .map(|(id, _)| *id)
            .collect();
        for form in forms {
            for id in &matching {
                found.push((form, *id));
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

fn build() -> Guide {
    let mut zones = HashMap::new();
    let mut areas = HashMap::new();
    let mut dungeons = HashMap::new();
    let mut units = HashMap::new();
    let mut objects = HashMap::new();
    let mut items = HashMap::new();
    let mut quests = HashMap::new();
    let mut game = "";
    for line in GUIDE.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&'static str> = line.split('\t').collect();
        let id = f.get(1).map_or(0, |v| number(v));
        match (f[0], f.len()) {
            ("V", 3) => game = f[1],
            ("Z", 9) => {
                zones.insert(id, Zone { en: f[2], zh: f[3], low: number(f[4]), high: number(f[5]), side: side(f[6]), city: f[7] == "city", note: f[8] });
            }
            ("A", 4) => {
                areas.insert(id, f[3]);
            }
            ("D", 12) => {
                let bosses = f[10]
                    .split(';')
                    .filter_map(|b| {
                        let mut parts = b.splitn(3, ':');
                        Some(Boss { unit: number(parts.next()?), en: parts.next()?, zh: parts.next()? })
                    })
                    .collect();
                dungeons.insert(
                    id,
                    Dungeon { en: f[2], zh: f[3], low: number(f[4]), high: number(f[5]), side: side(f[6]), area: number(f[7]), raid: f[8] == "raid", new: f[9] == "1", bosses, note: f[11] },
                );
            }
            ("U", 9) => {
                units.insert(id, Unit { en: f[2], zh: f[3], low: number(f[4]), high: number(f[5]), rank: number(f[6]) as u8, side: side(f[7]), place: f[8] });
            }
            ("O", 5) => {
                objects.insert(id, Object { en: f[2], zh: f[3], place: f[4] });
            }
            ("I", 8) => {
                items.insert(id, Item { en: f[2], zh: f[3], quality: number(f[4]) as u8, level: number(f[5]), slot: number(f[6]) as u8, sources: f[7] });
            }
            ("Q", 17) => {
                quests.insert(
                    id,
                    Quest {
                        en: f[2],
                        zh: f[3],
                        level: number(f[4]),
                        min: number(f[5]),
                        side: side(f[6]),
                        races: number(f[7]),
                        classes: number(f[8]),
                        skill: number(f[9]),
                        event: f[10] == "1",
                        start: f[11],
                        end: f[12],
                        needs: f[13],
                        before: f[14],
                        after: f[15],
                        text: f[16],
                    },
                );
            }
            _ => debug_assert!(false, "unusable guide row {line:?}"),
        }
    }

    let mut drops: HashMap<u32, Vec<(u32, f64)>> = HashMap::new();
    for (&id, item) in &items {
        for source in item.sources.split(',') {
            if let Some((unit, chance)) = source.strip_prefix('u').and_then(|s| s.split_once(':')) {
                drops.entry(number(unit)).or_default().push((id, chance.parse().unwrap_or(0.0)));
            }
        }
    }
    for list in drops.values_mut() {
        // Best first, then likeliest.
        list.sort_by(|a, b| {
            let quality = |i: u32| items.get(&i).map_or(0, |i: &Item| i.quality);
            quality(b.0).cmp(&quality(a.0)).then(b.1.total_cmp(&a.1)).then(a.0.cmp(&b.0))
        });
    }
    let mut wanted: HashMap<Ref, Vec<u32>> = HashMap::new();
    let mut gives: HashMap<Ref, Vec<u32>> = HashMap::new();
    let mut quests_in: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut ids: Vec<u32> = quests.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let quest: &Quest = &quests[&id];
        for need in refs(quest.needs) {
            wanted.entry(need).or_default().push(id);
        }
        let mut area = None;
        for giver in refs(quest.start) {
            gives.entry(giver).or_default().push(id);
            let place = match giver {
                Ref::Unit(unit) => units.get(&unit).map(|u: &Unit| u.place),
                Ref::Object(object) => objects.get(&object).map(|o: &Object| o.place),
                _ => None,
            };
            area = area.or(place.and_then(|p| p.split_once(',')).map(|(a, _)| number(a)));
        }
        if let Some(area) = area {
            quests_in.entry(area).or_default().push(id);
        }
    }

    // Names, for finding them in a question or on the screen.
    let mut by_zh: HashMap<&'static str, Vec<Ref>> = HashMap::new();
    let mut by_en: HashMap<String, Vec<Ref>> = HashMap::new();
    {
        let mut add = |zh: &'static str, en: &'static str, what: Ref| {
            if zh.chars().count() >= 2 {
                by_zh.entry(zh).or_default().push(what);
            }
            if en.len() >= 2 {
                by_en.entry(en.to_lowercase()).or_default().push(what);
            }
        };
        let mut all: Vec<(Ref, &'static str, &'static str)> = Vec::new();
        all.extend(dungeons.iter().map(|(id, d)| (Ref::Dungeon(*id), d.zh, d.en)));
        all.extend(zones.iter().map(|(id, z)| (Ref::Zone(*id), z.zh, z.en)));
        all.extend(quests.iter().map(|(id, q)| (Ref::Quest(*id), q.zh, q.en)));
        all.extend(units.iter().map(|(id, u)| (Ref::Unit(*id), u.zh, u.en)));
        all.extend(items.iter().map(|(id, i)| (Ref::Item(*id), i.zh, i.en)));
        all.extend(objects.iter().map(|(id, o)| (Ref::Object(*id), o.zh, o.en)));
        all.sort_by_key(|(what, _, _)| rank_of_kind(*what));
        for (what, zh, en) in all {
            add(zh, en, what);
        }
        for (form, id) in slang_dungeons(&dungeons) {
            let what = Ref::Dungeon(id);
            let list = if form.is_ascii() { by_en.entry(form.to_lowercase()).or_default() } else { by_zh.entry(form).or_default() };
            if !list.contains(&what) {
                list.insert(0, what);
            }
        }
    }
    let automaton = |patterns: Vec<&str>| {
        AhoCorasick::builder()
            .match_kind(MatchKind::LeftmostLongest)
            .kind(Some(AhoCorasickKind::ContiguousNFA))
            .build(patterns)
            .expect("guide names")
    };
    let mut chinese: Vec<&'static str> = by_zh.keys().copied().collect();
    chinese.sort_unstable();
    let mut english: Vec<String> = by_en.keys().cloned().collect();
    english.sort_unstable();
    Guide {
        build: game,
        in_chinese: automaton(chinese),
        in_english: automaton(english.iter().map(String::as_str).collect()),
        english,
        zones,
        areas,
        dungeons,
        units,
        objects,
        items,
        quests,
        drops,
        wanted,
        gives,
        quests_in,
        by_zh,
        by_en,
    }
}

/// Dungeons before zones before quests and so on; then by number.
fn rank_of_kind(what: Ref) -> (u8, u32) {
    match what {
        Ref::Dungeon(id) => (0, id),
        Ref::Zone(id) => (1, id),
        Ref::Quest(id) => (2, id),
        Ref::Unit(id) => (3, id),
        Ref::Item(id) => (4, id),
        Ref::Object(id) => (5, id),
    }
}

impl Guide {
    fn names(&self, what: Ref) -> Option<(&'static str, &'static str)> {
        match what {
            Ref::Quest(id) => self.quests.get(&id).map(|q| (q.zh, q.en)),
            Ref::Item(id) => self.items.get(&id).map(|i| (i.zh, i.en)),
            Ref::Unit(id) => self.units.get(&id).map(|u| (u.zh, u.en)),
            Ref::Object(id) => self.objects.get(&id).map(|o| (o.zh, o.en)),
            Ref::Zone(id) => self.zones.get(&id).map(|z| (z.zh, z.en)),
            Ref::Dungeon(id) => self.dungeons.get(&id).map(|d| (d.zh, d.en)),
        }
    }

    fn area(&self, id: u32) -> &'static str {
        self.zones.get(&id).map(|z| z.zh).or_else(|| self.areas.get(&id).copied()).unwrap_or("")
    }

    /// "西部荒野 56, 47", "死亡矿井", or "".
    fn place(&self, place: &str) -> String {
        if let Some(dungeon) = place.strip_prefix('d') {
            return self.dungeons.get(&number(dungeon)).map_or(String::new(), |d| d.zh.to_string());
        }
        let mut parts = place.split(',');
        let (Some(area), Some(x), Some(y)) = (parts.next(), parts.next(), parts.next()) else {
            return String::new();
        };
        let rounded = |v: &str| v.parse::<f64>().map_or(0, |v| v.round() as i32);
        format!("{} {}, {}", self.area(number(area)), rounded(x), rounded(y))
    }

    /// A name with where it is: "格里安·斯托曼（西部荒野 56, 47）".
    fn whereabouts(&self, what: Ref) -> String {
        let place = match what {
            Ref::Unit(id) => self.units.get(&id).map_or(String::new(), |u| self.place(u.place)),
            Ref::Object(id) => self.objects.get(&id).map_or(String::new(), |o| self.place(o.place)),
            _ => String::new(),
        };
        let name = self.names(what).map_or("", |n| n.0);
        match (what, place.is_empty()) {
            (Ref::Item(_), _) => format!("物品「{name}」"),
            (_, true) => name.to_string(),
            (_, false) => format!("{name}（{place}）"),
        }
    }

    /// Where an item comes from, the best `most` sources.
    fn sources(&self, item: &Item, most: usize) -> String {
        let mut parts = Vec::new();
        for source in item.sources.split(',').filter(|s| !s.is_empty()) {
            if parts.len() >= most {
                break;
            }
            let (kind, rest) = source.split_at(1);
            let (id, chance) = rest.split_once(':').unwrap_or((rest, ""));
            let id = number(id);
            // 0: drops, but the data does not say how often.
            let chance = match chance.parse::<f64>() {
                Ok(c) if c >= 10.0 => format!("，约 {c:.0}%"),
                Ok(c) if c > 0.0 => format!("，约 {c}%"),
                _ => String::new(),
            };
            let what = if kind == "o" { Ref::Object(id) } else { Ref::Unit(id) };
            parts.push(match kind {
                "w" => format!("很多怪都会掉（{id} 种）"),
                "u" => format!("{}掉落{chance}", self.whereabouts(what)),
                "o" => format!("从 {} 里得到{chance}", self.whereabouts(what)),
                "v" => format!("{}出售", self.whereabouts(what)),
                _ => continue,
            });
        }
        parts.join("；")
    }

    fn quest_line(&self, id: u32) -> String {
        self.quests.get(&id).map_or(String::new(), |q| {
            let side = q.side.map_or(String::new(), |s| format!("，{}", side_name(s)));
            format!("「{}」（{} 级{side}）", q.zh, q.level)
        })
    }

    fn quest_list(&self, ids: &[u32], most: usize) -> String {
        let mut text = ids.iter().take(most).map(|id| self.quest_line(*id)).collect::<Vec<_>>().join("、");
        if ids.len() > most {
            let _ = write!(text, " 等 {} 个", ids.len());
        }
        text
    }

    fn describe(&self, what: Ref) -> Option<String> {
        let mut text = String::new();
        match what {
            Ref::Quest(id) => {
                let q = self.quests.get(&id)?;
                let _ = write!(text, "{} 级任务", q.level);
                if q.min > 0 {
                    let _ = write!(text, "，{} 级可接", q.min);
                }
                if let Some(side) = q.side {
                    let _ = write!(text, "，{}", side_name(side));
                }
                let races: Vec<&str> = RACES.iter().filter(|r| r.3 != 0 && q.races & r.3 != 0).map(|r| r.1).collect();
                if !races.is_empty() && races.len() < 4 {
                    let _ = write!(text, "，限{}", races.join("、"));
                }
                let classes: Vec<&str> = CLASSES.iter().filter(|c| q.classes & c.2 != 0).map(|c| c.1).collect();
                if !classes.is_empty() {
                    let _ = write!(text, "，{}职业任务", classes.join("、"));
                }
                if q.skill > 0 {
                    text.push_str("，要有相应的专业");
                }
                if q.event {
                    text.push_str("，节日或活动期间才有");
                }
                text.push('。');
                if !q.text.is_empty() {
                    let _ = write!(text, "\n目标：{}", q.text);
                }
                let list = |list: &str| refs(list).take(3).map(|r| self.whereabouts(r)).collect::<Vec<_>>().join("；或 ");
                if !q.start.is_empty() {
                    let _ = write!(text, "\n接任务：{}", list(q.start));
                }
                if !q.end.is_empty() {
                    let _ = write!(text, "\n交任务：{}", list(q.end));
                }
                for need in refs(q.needs).take(6) {
                    match need {
                        Ref::Item(item) => {
                            if let Some(item) = self.items.get(&item) {
                                let sources = self.sources(item, 3);
                                let _ = write!(text, "\n要拿：{}{}", item.zh, if sources.is_empty() { String::new() } else { format!("（{sources}）") });
                            }
                        }
                        Ref::Unit(unit) => {
                            let level = self.units.get(&unit).map_or(String::new(), level_of);
                            let _ = write!(text, "\n目标怪或人：{}{level}", self.whereabouts(need));
                        }
                        _ => {
                            let _ = write!(text, "\n要用：{}", self.whereabouts(need));
                        }
                    }
                }
                let chain = |list: &str| list.split(',').filter(|s| !s.is_empty()).map(number).collect::<Vec<_>>();
                let (before, after) = (chain(q.before), chain(q.after));
                if !before.is_empty() {
                    let _ = write!(text, "\n前置任务：{}", self.quest_list(&before, 4));
                }
                if !after.is_empty() {
                    let _ = write!(text, "\n后续任务：{}", self.quest_list(&after, 4));
                }
            }
            Ref::Item(id) => {
                let item = self.items.get(&id)?;
                text.push_str(QUALITY.get(item.quality as usize).copied().unwrap_or(""));
                if let Some(slot) = slot_name(item.slot) {
                    let _ = write!(text, "，{slot}");
                }
                if item.level > 0 {
                    let _ = write!(text, "，需要 {} 级", item.level);
                }
                text.push('。');
                let sources = self.sources(item, 6);
                let _ = write!(text, "\n来源：{}", if sources.is_empty() { "资料里没有（可能是任务奖励或制造）" } else { &sources });
                if let Some(quests) = self.wanted.get(&what) {
                    let _ = write!(text, "\n哪些任务要：{}", self.quest_list(quests, 4));
                }
                if let Some(quests) = self.gives.get(&what) {
                    let _ = write!(text, "\n点它会开始任务：{}", self.quest_list(quests, 2));
                }
            }
            Ref::Unit(id) => {
                let unit = self.units.get(&id)?;
                text.push_str(level_of(unit).trim_start_matches('（').trim_end_matches('）'));
                if let Some(side) = unit.side {
                    let _ = write!(text, "，{}", side_name(side));
                }
                text.push('。');
                let place = self.place(unit.place);
                let _ = write!(text, "\n位置：{}", if place.is_empty() { "资料里没有" } else { &place });
                if let Some(drops) = self.drops.get(&id) {
                    let good: Vec<String> = drops.iter().filter(|(i, _)| self.items[i].quality >= 2).take(10).map(|d| self.drop(d)).collect();
                    if !good.is_empty() {
                        let _ = write!(text, "\n掉落（绿色以上）：{}", good.join("、"));
                    }
                }
                if let Some(quests) = self.wanted.get(&what) {
                    let _ = write!(text, "\n相关任务：{}", self.quest_list(quests, 4));
                }
                if let Some(quests) = self.gives.get(&what) {
                    let _ = write!(text, "\n给的任务：{}", self.quest_list(quests, 6));
                }
            }
            Ref::Object(id) => {
                let object = self.objects.get(&id)?;
                let place = self.place(object.place);
                let _ = write!(text, "位置：{}", if place.is_empty() { "资料里没有" } else { &place });
                if let Some(quests) = self.wanted.get(&what).or_else(|| self.gives.get(&what)) {
                    let _ = write!(text, "\n相关任务：{}", self.quest_list(quests, 4));
                }
            }
            Ref::Zone(id) => {
                let zone = self.zones.get(&id)?;
                text.push_str(&zone_levels(zone));
                if let Some(side) = zone.side {
                    let _ = write!(text, "，{}的地盘", side_name(side));
                } else if !zone.city && zone.high > 0 {
                    text.push_str("，两边都能去");
                }
                text.push('。');
                if !zone.note.is_empty() {
                    let _ = write!(text, "{}。", zone.note);
                }
                let mut inside: Vec<&Dungeon> = self.dungeons.values().filter(|d| d.area == id).collect();
                inside.sort_by_key(|d| (d.low, d.en));
                if !inside.is_empty() {
                    let list: Vec<String> = inside.iter().map(|d| format!("{}（{}）", d.zh, dungeon_levels(d))).collect();
                    let _ = write!(text, "\n副本：{}", list.join("、"));
                }
                if let Some(quests) = self.quests_in.get(&id) {
                    let count = |s: char| quests.iter().filter(|q| self.quests[q].side.is_none_or(|x| x == s) && !self.quests[q].event).count();
                    let _ = write!(text, "\n能接的老任务：联盟 {} 个，部落 {} 个", count('A'), count('H'));
                }
            }
            Ref::Dungeon(id) => {
                let d = self.dungeons.get(&id)?;
                let _ = write!(text, "{}{}，{}。", if d.new { "无限新加的 " } else { "" }, if d.raid { "团队副本" } else { "5 人副本" }, dungeon_levels(d));
                let _ = write!(text, "\n位置：{}。{}。", self.area(d.area), d.note.trim_end_matches('。'));
                if !d.bosses.is_empty() {
                    // The new ones with their English names, to look them
                    // up by: the data has no more on them.
                    let name = |b: &Boss| if d.new { format!("{}（{}）", b.zh, b.en) } else { b.zh.to_string() };
                    let names: Vec<String> = d.bosses.iter().map(name).collect();
                    let _ = write!(text, "\n首领：{}", names.join("、"));
                }
                let mut loot = Vec::new();
                for boss in &d.bosses {
                    let good = self.drops.get(&boss.unit).into_iter().flatten().filter(|(i, _)| self.items[i].quality >= 3).take(3);
                    let good: Vec<&str> = good.map(|(i, _)| self.items[i].zh).collect();
                    if !good.is_empty() && loot.len() < 12 {
                        loot.push(format!("{}：{}", boss.zh, good.join("、")));
                    }
                }
                if !loot.is_empty() {
                    let _ = write!(text, "\n好装备（蓝色以上）：{}", loot.join("；"));
                }
                let quests = self.dungeon_quests(id);
                if !quests.is_empty() {
                    let _ = write!(text, "\n副本任务：{}", self.quest_list(&quests, 8));
                }
                if d.new {
                    text.push_str("\n掉落和任务还没有资料。");
                }
            }
        }
        Some(text)
    }

    fn drop(&self, (item, chance): &(u32, f64)) -> String {
        let name = self.items[item].zh;
        if *chance >= 1.0 {
            format!("{name}（约 {chance:.0}%）")
        } else {
            name.to_string()
        }
    }

    /// Quests with something to kill or fetch in a dungeon.
    fn dungeon_quests(&self, id: u32) -> Vec<u32> {
        let place = format!("d{id}");
        let inside = |unit: u32| self.units.get(&unit).is_some_and(|u| u.place == place);
        let mut found: Vec<u32> = self
            .quests
            .iter()
            .filter(|(_, q)| {
                refs(q.needs).any(|need| match need {
                    Ref::Unit(unit) => inside(unit),
                    Ref::Item(item) => self
                        .items
                        .get(&item)
                        .and_then(|i| i.sources.split(',').next())
                        .and_then(|s| s.strip_prefix('u'))
                        .is_some_and(|s| inside(number(s.split(':').next().unwrap_or("")))),
                    _ => false,
                })
            })
            .map(|(id, _)| *id)
            .collect();
        found.sort_unstable_by_key(|id| (self.quests[id].level, *id));
        found
    }

    fn fact(&self, what: Ref) -> Option<Fact> {
        let (zh, en) = self.names(what)?;
        let kind = match what {
            Ref::Quest(_) => "quest",
            Ref::Item(_) => "item",
            Ref::Unit(_) => "npc",
            Ref::Object(_) => "object",
            Ref::Zone(_) => "zone",
            Ref::Dungeon(_) => "dungeon",
        };
        let new = match what {
            Ref::Zone(_) => true,
            Ref::Dungeon(id) => self.dungeons[&id].new,
            _ => false,
        };
        Some(Fact {
            key: what.key(),
            kind,
            zh: zh.to_string(),
            en: en.to_string(),
            text: self.describe(what)?,
            source: if new { SOURCE_NEW } else { SOURCE_OLD }.to_string(),
            url: String::new(),
        })
    }

    /// How well something fits the character: smaller is better. Of quests
    /// that share a name, the ones they can do.
    fn fit(&self, what: Ref, who: &Character) -> (u8, u32) {
        let Ref::Quest(id) = what else { return (0, 0) };
        let q = &self.quests[&id];
        let wrong_side = matches!((q.side, who.side()), (Some(a), Some(b)) if a != b);
        let wrong_class = q.classes != 0 && who.class_bit() != 0 && q.classes & who.class_bit() == 0;
        let away = if who.level == 0 { q.level } else { q.level.abs_diff(who.level) };
        (u8::from(wrong_side || wrong_class), away)
    }
}

const QUALITY: [&str; 6] = ["灰色物品", "白色物品", "绿色物品", "蓝色物品", "紫色物品", "橙色物品"];

fn slot_name(slot: u8) -> Option<&'static str> {
    Some(match slot {
        1 => "头部",
        2 => "颈部",
        3 => "肩部",
        4 => "衬衣",
        5 | 20 => "胸部",
        6 => "腰部",
        7 => "腿部",
        8 => "脚",
        9 => "手腕",
        10 => "手",
        11 => "手指",
        12 => "饰品",
        13 => "单手武器",
        14 => "盾牌",
        15 | 26 => "远程武器",
        16 => "背部",
        17 => "双手武器",
        18 => "背包",
        21 => "主手武器",
        22 => "副手武器",
        23 => "副手物品",
        25 => "投掷武器",
        28 => "圣物",
        _ => return None,
    })
}

fn level_of(unit: &Unit) -> String {
    let rank = match unit.rank {
        // Where a unit's place is a dungeon, it is one of its bosses.
        _ if unit.place.starts_with('d') => "首领",
        1 => "精英",
        2 => "稀有精英",
        3 => "首领",
        4 => "稀有",
        _ => "",
    };
    if unit.low == unit.high {
        format!("（{} 级{rank}）", unit.low)
    } else {
        format!("（{}–{} 级{rank}）", unit.low, unit.high)
    }
}

fn zone_levels(zone: &Zone) -> String {
    match (zone.city, zone.low, zone.high) {
        (true, _, _) => "主城".to_string(),
        (_, _, 0) => "等级没有官方数据".to_string(),
        (_, low, high) if low == high => format!("{low} 级"),
        (_, low, high) => format!("{low}–{high} 级"),
    }
}

fn dungeon_levels(d: &Dungeon) -> String {
    if d.low == d.high {
        format!("{} 级", d.low)
    } else {
        format!("{}–{} 级", d.low, d.high)
    }
}

pub fn fact(what: Ref) -> Option<Fact> {
    guide().fact(what)
}

/// What in the guide a text names, best first: the player's question, or
/// what is on their screen. At most `limit`, and at most two that share a
/// name.
pub fn named_in(text: &str, who: &Character, limit: usize) -> Vec<Ref> {
    let guide = guide();
    let short = text.chars().count() <= 6;
    let mut hits: Vec<(usize, &Vec<Ref>)> = Vec::new();
    let mut seen = HashSet::new();
    for found in guide.in_chinese.find_iter(text) {
        let name = &text[found.start()..found.end()];
        let Some(refs) = guide.by_zh.get(name) else { continue };
        let length = name.chars().count();
        // Two characters are too often part of an ordinary word, unless it
        // is a place or dungeon, or nearly all that was asked.
        if length == 2 && !short && !matches!(refs[0], Ref::Dungeon(_) | Ref::Zone(_)) {
            continue;
        }
        if seen.insert(name.to_string()) {
            hits.push((length, refs));
        }
    }
    let lower = text.to_lowercase();
    // Lowercasing may change lengths in other scripts; only then skip this.
    let edge = |at: Option<char>| at.is_none_or(|c| !c.is_ascii_alphanumeric());
    for found in guide.in_english.find_iter(&lower) {
        let before = lower[..found.start()].chars().next_back();
        let after = lower[found.end()..].chars().next();
        if !edge(before) || !edge(after) {
            continue;
        }
        let name = &guide.english[found.pattern().as_usize()];
        let refs = &guide.by_en[name];
        let dungeon = matches!(refs[0], Ref::Dungeon(_) | Ref::Zone(_));
        // One-word English names ("Arrow") are often just the word.
        if !dungeon && !name.contains(' ') && !short && lower.len() > name.len() + 6 {
            continue;
        }
        if seen.insert(name.clone()) {
            hits.push((name.split(' ').count() * 3, refs));
        }
    }
    // Longer names say more; places and dungeons first among equals.
    hits.sort_by_key(|(length, refs)| (std::cmp::Reverse(*length), rank_of_kind(refs[0]).0));
    let mut picked = Vec::new();
    for (_, refs) in hits {
        let mut refs: Vec<Ref> = refs.clone();
        // The best of each name, by kind and then by fit.
        refs.sort_by_key(|r| (rank_of_kind(*r).0, guide.fit(*r, who), rank_of_kind(*r).1));
        let quests = matches!(refs[0], Ref::Quest(_));
        for what in refs.into_iter().take(if quests { 2 } else { 1 }) {
            if !picked.contains(&what) {
                picked.push(what);
            }
        }
        if picked.len() >= limit {
            break;
        }
    }
    picked.truncate(limit);
    picked
}

/// Looks one name up, as the AI asks for it: exact names first, then names
/// that hold it, then names that share most of its characters (a quest the
/// screen reader misread by a character or two). `kind` as in Fact, or ""
/// for any.
pub fn search(kind: &str, query: &str, who: &Character, limit: usize) -> Vec<Ref> {
    let guide = guide();
    let query = query.trim().trim_matches(|c| "「」[]【】《》\"".contains(c)).trim();
    if query.is_empty() {
        return Vec::new();
    }
    let lower = query.to_lowercase();
    let fits_kind = |what: &Ref| match kind {
        "quest" => matches!(what, Ref::Quest(_)),
        "item" => matches!(what, Ref::Item(_)),
        "npc" => matches!(what, Ref::Unit(_) | Ref::Object(_)),
        "zone" => matches!(what, Ref::Zone(_)),
        "dungeon" => matches!(what, Ref::Dungeon(_)),
        _ => true,
    };
    let mut found: Vec<Ref> = Vec::new();
    for list in [guide.by_zh.get(query), guide.by_en.get(&lower)].into_iter().flatten() {
        found.extend(list.iter().filter(|r| fits_kind(r)));
    }
    if found.is_empty() {
        let wanted: Vec<char> = lower.chars().filter(|c| !c.is_whitespace()).collect();
        let pairs: HashSet<(char, char)> = wanted.windows(2).map(|w| (w[0], w[1])).collect();
        let mut scored: Vec<(u32, Ref)> = Vec::new();
        let mut score = |name: &str, refs: &[Ref]| {
            if !refs.iter().any(&fits_kind) {
                return;
            }
            let points = if wanted.len() >= 2 && name.contains(&lower) {
                // The shorter the name around it, the closer.
                1000 - (name.chars().count() as u32).min(900)
            } else if pairs.len() >= 2 {
                let other: Vec<char> = name.chars().filter(|c| !c.is_whitespace()).collect();
                let shared = other.windows(2).filter(|w| pairs.contains(&(w[0], w[1]))).count();
                let of = pairs.len().max(other.len().saturating_sub(1)).max(1);
                let share = 100 * shared / of;
                if share < 50 {
                    return;
                }
                share as u32
            } else {
                return;
            };
            scored.extend(refs.iter().filter(|r| fits_kind(r)).map(|r| (points, *r)));
        };
        if lower.is_ascii() {
            for (name, refs) in &guide.by_en {
                score(name, refs);
            }
        } else {
            for (name, refs) in &guide.by_zh {
                score(name, refs);
            }
        }
        scored.sort_by_key(|(points, r)| (std::cmp::Reverse(*points), rank_of_kind(*r)));
        found = scored.into_iter().map(|(_, r)| r).take(limit * 3).collect();
    } else {
        found.sort_by_key(|r| rank_of_kind(*r));
    }
    let mut seen = HashSet::new();
    found.retain(|r| seen.insert(*r));
    // Among quests of one name, those the character can do; stable, so the
    // order above holds otherwise.
    found.sort_by_key(|r| (rank_of_kind(*r).0, guide.fit(*r, who).0));
    found.truncate(limit);
    found
}

/// One thing to do, with why.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tip {
    pub key: String,
    pub zh: String,
    pub en: String,
    pub levels: String,
    pub why: String,
}

/// What suits the character now, from the data alone.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Advice {
    pub zones: Vec<Tip>,
    pub dungeons: Vec<Tip>,
    pub quests: Vec<Tip>,
}

impl Advice {
    /// For a prompt, with the entries' keys.
    pub fn prompt(&self) -> String {
        let mut text = String::new();
        for (title, tips) in [("Zones that suit the character's level", &self.zones), ("Dungeons and raids that suit it", &self.dungeons), ("Class quests within reach", &self.quests)] {
            if tips.is_empty() {
                continue;
            }
            let _ = writeln!(text, "{title}:");
            for tip in tips {
                let _ = writeln!(text, "[{}] {} ({}) {}; {}", tip.key, tip.zh, tip.en, tip.levels, tip.why);
            }
        }
        text
    }

    /// One line for the overlay, after a level-up.
    pub fn line(&self) -> String {
        let list = |tips: &[Tip]| tips.iter().take(2).map(|t| format!("{}（{}）", t.zh, t.levels)).collect::<Vec<_>>().join("、");
        let mut parts = Vec::new();
        if !self.zones.is_empty() {
            parts.push(format!("练级可以去：{}", list(&self.zones)));
        }
        if !self.dungeons.is_empty() {
            parts.push(format!("副本：{}", list(&self.dungeons)));
        }
        if let Some(quest) = self.quests.first() {
            parts.push(format!("职业任务：「{}」", quest.zh));
        }
        parts.join("；")
    }
}

/// What to do now, at the character's level and on their side. Empty while
/// the level is not known.
pub fn advice(who: &Character) -> Advice {
    let guide = guide();
    let level = who.level;
    if level == 0 {
        return Advice::default();
    }
    let ours = |side: Option<char>| match (side, who.side()) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    };
    let mut zones: Vec<(i64, Tip)> = Vec::new();
    for (&id, zone) in &guide.zones {
        if zone.city || zone.high == 0 || !ours(zone.side) || level + 1 < zone.low || level > zone.high {
            continue;
        }
        // The Skyborne start on their island; others are not sent there.
        if id == 16593 && !who.race.is_empty() && !who.race.starts_with("skyborne") {
            continue;
        }
        let now = guide
            .quests_in
            .get(&id)
            .into_iter()
            .flatten()
            .filter(|q| {
                let q = &guide.quests[*q];
                ours(q.side)
                    && !q.event
                    && q.skill == 0
                    && (q.classes == 0 || q.classes & who.class_bit() != 0)
                    && q.min <= level
                    && q.level + 5 > level
                    && q.level <= level + 2
            })
            .count();
        let middle = (zone.low + zone.high) as i64 / 2;
        let home = HOMES.iter().any(|(race, zone, _)| *race == who.race && *zone == id);
        let mut score = now.min(20) as i64 * 2 - (level as i64 - middle).abs() * 2;
        if !zone.note.is_empty() {
            score += 12;
        }
        if home {
            score += 20;
        }
        let mut why = if now > 0 { format!("有 {now} 个老任务正合适") } else { String::new() };
        if !zone.note.is_empty() {
            why = if why.is_empty() { zone.note.to_string() } else { format!("{}，{why}", zone.note) };
        }
        if why.is_empty() {
            why = "等级合适".into();
        }
        zones.push((score, Tip { key: Ref::Zone(id).key(), zh: zone.zh.into(), en: zone.en.into(), levels: zone_levels(zone), why }));
    }
    zones.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.key.cmp(&b.1.key)));
    // Places the other side quests in, only when there is little else.
    let worth: Vec<bool> = zones.iter().map(|(score, _)| *score > 0).collect();
    if worth.iter().filter(|w| **w).count() >= 2 {
        zones.retain(|(score, _)| *score > 0);
    }

    let mut dungeons: Vec<(i64, Tip)> = Vec::new();
    for (&id, d) in &guide.dungeons {
        let fits = if d.raid { level >= d.low } else { level + 1 >= d.low && level <= d.high + 1 };
        if !fits {
            continue;
        }
        let quests = guide.dungeon_quests(id).into_iter().filter(|q| ours(guide.quests[q].side) && guide.quests[q].min <= level).count();
        let away = !ours(d.side);
        let mut why = vec![format!("在{}", guide.area(d.area))];
        if d.new {
            why.push("无限新副本".into());
        }
        if quests > 0 {
            why.push(format!("能带 {quests} 个任务进去"));
        }
        if away {
            why.push("在对方地盘，路上小心".into());
        }
        // The middle of its levels is easiest to find a group for.
        let ideal = (d.low + d.high) as i64 / 2;
        let score = quests.min(6) as i64 - (level as i64 - ideal).abs() - if away { 6 } else { 0 } - if d.raid { 3 } else { 0 } + if d.new { 6 } else { 0 };
        dungeons.push((score, Tip { key: Ref::Dungeon(id).key(), zh: d.zh.into(), en: d.en.into(), levels: dungeon_levels(d), why: why.join("，") }));
    }
    dungeons.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.key.cmp(&b.1.key)));

    let mut quests: Vec<(u32, u32)> = guide
        .quests
        .iter()
        .filter(|(_, q)| {
            who.class_bit() != 0
                && q.classes & who.class_bit() != 0
                && q.classes.count_ones() == 1
                && ours(q.side)
                && (q.races == 0 || who.race_bit() == 0 || q.races & who.race_bit() != 0)
                && !q.event
                && q.skill == 0
                && q.before.is_empty()
                && q.min <= level
                && q.min + 5 > level
        })
        .map(|(id, q)| (q.level, *id))
        .collect();
    quests.sort_unstable();
    let mut names = HashSet::new();
    let quests = quests
        .into_iter()
        .filter(|(_, id)| names.insert(guide.quests[id].zh))
        .take(3)
        .map(|(_, id)| {
            let q = &guide.quests[&id];
            // Class quests start with each city's trainer: the nearest one.
            let at_home = |r: &Ref| {
                let area = match r {
                    Ref::Unit(unit) => guide.units.get(unit).and_then(|u| u.place.split_once(',')).map(|(a, _)| number(a)),
                    _ => None,
                };
                HOMES.iter().any(|(race, zone, city)| *race == who.race && (area == Some(*zone) || area == Some(*city)))
            };
            let giver = refs(q.start).find(at_home).or_else(|| refs(q.start).next());
            let from = giver.map_or(String::new(), |r| format!("找 {}", guide.whereabouts(r)));
            Tip { key: Ref::Quest(id).key(), zh: q.zh.into(), en: q.en.into(), levels: format!("{} 级", q.level), why: from }
        })
        .collect();
    Advice {
        zones: zones.into_iter().take(4).map(|z| z.1).collect(),
        dungeons: dungeons.into_iter().take(if level == MAX_LEVEL { 6 } else { 4 }).map(|d| d.1).collect(),
        quests,
    }
}

/// The level in the game's own message when the player levels up:
/// 「祝贺你，你升到了[23级]！」, "Congratulations, you have reached [Level 23]!".
pub fn level_up(line: &str) -> Option<u32> {
    // After a timestamp, the message starts the line: said by a player, a
    // name comes first.
    let text = line.trim_start_matches(|c: char| c.is_ascii_digit() || c == ':' || c == '：' || c.is_whitespace());
    let rest = if let Some(rest) = text.strip_prefix("祝贺你").or_else(|| text.strip_prefix("恭喜你")) {
        let at = rest.find("升到了").or_else(|| rest.find("升至"))?;
        &rest[at..]
    } else {
        let lower_start = text.get(..15)?;
        if !lower_start.eq_ignore_ascii_case("congratulations") {
            return None;
        }
        &text[text.to_ascii_lowercase().find("level")?..]
    };
    let digits: String = rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|l| (2..=MAX_LEVEL).contains(l))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(level: u32, race: &str, class: &str) -> Character {
        Character { level, race: race.into(), class: class.into(), about: String::new() }
    }

    fn names(refs: &[Ref]) -> Vec<&'static str> {
        refs.iter().map(|r| guide().names(*r).unwrap().0).collect()
    }

    #[test]
    fn data_is_whole() {
        let g = guide();
        assert!(g.build.starts_with("1.60."));
        assert!(g.quests.len() > 3000 && g.items.len() > 9000 && g.units.len() > 4500);
        // Everything a row points at is there.
        for q in g.quests.values() {
            for list in [q.start, q.end, q.needs] {
                assert_eq!(refs(list).count(), list.split(',').filter(|s| !s.is_empty()).count());
                assert!(refs(list).all(|r| g.names(r).is_some() || matches!(r, Ref::Item(_))), "{} {list}", q.en);
            }
        }
        for u in g.units.values() {
            let place = g.place(u.place);
            assert!(u.place.is_empty() || !place.is_empty() && !place.starts_with(' '), "{} {}", u.en, u.place);
        }
        for d in g.dungeons.values() {
            assert!(!g.area(d.area).is_empty() && d.low > 0 && d.low <= d.high && !d.bosses.is_empty(), "{}", d.en);
        }
    }

    #[test]
    fn a_quest_says_where_to_go() {
        // The Defias Brotherhood, the last part.
        let text = fact(Ref::Quest(166)).unwrap().text;
        assert!(text.contains("22 级任务，14 级可接，联盟"), "{text}");
        assert!(text.contains("接任务：格里安·斯托曼（西部荒野 56, 4"), "{text}");
        assert!(text.contains("艾德温·范克里夫（死亡矿井）掉落"), "{text}");
        assert!(text.contains("前置任务：「迪菲亚兄弟会」"), "{text}");
    }

    #[test]
    fn items_and_dungeons_say_what_drops() {
        let text = fact(Ref::Item(5191)).unwrap().text;
        assert!(text.contains("蓝色物品") && text.contains("艾德温·范克里夫（死亡矿井）掉落，约 20%"), "{text}");
        let text = fact(Ref::Dungeon(36)).unwrap().text;
        assert!(text.contains("16–20 级") && text.contains("残酷倒钩") && text.contains("副本任务"), "{text}");
        // A new one: bosses are known, the rest is not, and it says so.
        let hall = fact(Ref::Dungeon(3065)).unwrap();
        assert!(hall.text.contains("无限新加的 5 人副本，13–18 级") && hall.text.contains("法德林·安威玛尔") && hall.text.contains("还没有资料"), "{}", hall.text);
        assert_eq!(hall.source, SOURCE_NEW);
    }

    #[test]
    fn names_are_found_in_a_question() {
        let who = who(20, "human", "warrior");
        assert_eq!(names(&named_in("迪菲亚兄弟会这个任务怎么做", &who, 4)), ["迪菲亚兄弟会", "迪菲亚兄弟会"]);
        assert_eq!(names(&named_in("黑上怎么去？要钥匙吗", &who, 4)), ["黑石塔"]);
        assert_eq!(names(&named_in("UBRS要带什么", &who, 4)), ["黑石塔"]);
        assert_eq!(names(&named_in("残酷倒钩哪里掉", &who, 4)), ["残酷倒钩"]);
        assert_eq!(names(&named_in("去西部荒野还是暮色森林好", &who, 4)), ["西部荒野", "暮色森林"]);
        assert_eq!(names(&named_in("where does Cruel Barb drop", &who, 4)), ["残酷倒钩"]);
        // Ordinary sentences name nothing.
        assert!(named_in("我现在该干嘛", &who, 4).is_empty(), "{:?}", names(&named_in("我现在该干嘛", &who, 4)));
        assert!(named_in("怎么赚钱比较快", &who, 4).is_empty());
        // The quest of that name nearest the player's level comes first.
        let first = named_in("迪菲亚兄弟会", &Character { level: 22, ..who.clone() }, 1);
        assert_eq!(guide().quests[&166].level, 22);
        assert_eq!(first, [Ref::Quest(166)]);
    }

    #[test]
    fn search_forgives_a_misread_character() {
        let who = Character::default();
        assert_eq!(search("item", "残酷倒钩", &who, 3), [Ref::Item(5191)]);
        assert_eq!(names(&search("quest", "熔火之心的传送", &who, 1)), ["熔火之心的传送门"]);
        assert_eq!(names(&search("quest", "熔火之心的转送门", &who, 1)), ["熔火之心的传送门"]);
        assert_eq!(search("dungeon", "Hall of Thanes", &who, 1), [Ref::Dungeon(3065)]);
        assert_eq!(search("dungeon", "死矿", &who, 1), [Ref::Dungeon(36)]);
        assert!(search("quest", "根本没有这个任务名字", &who, 3).is_empty());
        assert!(search("", " ", &who, 3).is_empty());
    }

    #[test]
    fn advice_fits_level_and_side() {
        let alliance = advice(&who(19, "human", "warrior"));
        let zones: Vec<&str> = alliance.zones.iter().map(|t| t.zh.as_str()).collect();
        assert!(!zones.is_empty() && !zones.contains(&"贫瘠之地") && !zones.contains(&"银松森林"), "{zones:?}");
        let dungeons: Vec<&str> = alliance.dungeons.iter().map(|t| t.zh.as_str()).collect();
        assert!(dungeons.contains(&"死亡矿井"), "{dungeons:?}");
        let horde = advice(&who(19, "orc", "warrior"));
        assert!(horde.zones.iter().any(|t| t.zh == "贫瘠之地"), "{:?}", horde.zones);
        assert!(horde.dungeons.iter().any(|t| t.zh == "哀嚎洞穴"), "{:?}", horde.dungeons);
        // Every level has somewhere to go.
        for level in 1..=60 {
            for race in ["human", "orc", "skyborne_alliance", ""] {
                let found = advice(&who(level, race, "mage"));
                assert!(!found.zones.is_empty(), "{level} {race}");
                assert!(level < 13 || !found.dungeons.is_empty(), "{level} {race}");
            }
        }
        assert_eq!(advice(&Character::default()), Advice::default());
    }

    #[test]
    fn class_quests_are_the_characters_own() {
        let found = advice(&who(10, "human", "warrior"));
        assert!(!found.quests.is_empty());
        for tip in &found.quests {
            let Some(Ref::Quest(id)) = Ref::from_key(&tip.key) else { panic!() };
            let q = &guide().quests[&id];
            assert!(q.classes == 1 && q.side != Some('H'), "{}", tip.zh);
        }
        // From the trainer of their own city, where every city has one.
        let of = |race: &str| advice(&who(20, race, "warrior")).quests[0].why.clone();
        assert!(of("human").contains("暴风城"), "{}", of("human"));
        assert!(of("nightelf").contains("达纳苏斯") || of("nightelf").contains("泰达希尔"), "{}", of("nightelf"));
    }

    #[test]
    fn level_ups_are_read() {
        assert_eq!(level_up("祝贺你，你升到了[23级]！"), Some(23));
        assert_eq!(level_up("21:05:33 祝贺你，你升到了 [24 级]！"), Some(24));
        assert_eq!(level_up("Congratulations, you have reached [Level 25]!"), Some(25));
        assert_eq!(level_up("恭喜你，你已经升至60级！"), Some(60));
        // Not when a player says it, nor anything else with a number.
        assert_eq!(level_up("[公会] [Bob]：祝贺你，你升到了[23级]！"), None);
        assert_eq!(level_up("祝贺你完成了 12 个任务"), None);
        assert_eq!(level_up("Congratulations"), None);
        assert_eq!(level_up("祝贺你，你升到了[230级]！"), None);
    }

    #[test]
    fn characters_are_described() {
        let mut c = who(23, "human", "warrior");
        c.about = "防护天赋，喜欢打副本".into();
        assert_eq!(c.describe(), "23 级 人类 战士，联盟。防护天赋，喜欢打副本");
        assert_eq!(Character::default().describe(), "");
        let mut odd = Character { level: 99, race: "elf".into(), class: "monk".into(), about: " x ".into() };
        odd.normalize();
        assert_eq!(odd, Character { level: 60, about: "x".into(), ..Character::default() });
    }

    /// Not a check: prints samples to read (cargo test show_samples -- --ignored --nocapture).
    #[test]
    #[ignore]
    fn show_samples() {
        let memory = || std::fs::read_to_string("/proc/self/statm").map_or(0, |s| number(s.split(' ').nth(1).unwrap_or("")) / 256);
        let (started, before) = (std::time::Instant::now(), memory());
        guide();
        println!("built in {:?}, {} MB", started.elapsed(), memory() - before);
        for key in ["q914", "q7848", "i872", "i2589", "u639", "u3616", "z40", "z16591", "d36", "d429", "d3065", "d2981"] {
            let f = fact(Ref::from_key(key).unwrap()).unwrap();
            println!("== {key} {} / {}\n{}\n", f.zh, f.en, f.text);
        }
        for c in [who(8, "human", "warrior"), who(20, "orc", "warlock"), who(37, "nightelf", "druid"), who(60, "undead", "mage"), who(30, "", "")] {
            let a = advice(&c);
            println!("## {}\n{}{}\n", c.describe(), a.prompt(), a.line());
        }
    }
}
