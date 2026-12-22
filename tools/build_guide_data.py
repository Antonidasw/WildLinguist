#!/usr/bin/env python3
"""Build the companion's guide data: quests, who gives them and where, where
items come from, dungeons and their bosses, and the level of each zone.

    python3 tools/build_guide_data.py                 # latest wowf build
    python3 tools/build_guide_data.py --cache /tmp/db2  # keep/reuse downloads

Writes companion/src-tauri/data/guide.tsv, which the companion builds into its
program and looks answers up in (companion/src-tauri/src/guide.rs), so that
the AI answers from data instead of from memory.

Two sources:

* The game's own tables for WoW: Forever, as published by wago.tools: which
  quests exist, zone and dungeon levels, dungeon bosses, item quality, level
  and slot, and the names of everything.
* pfQuest's database (MIT licence, the commit pinned in build_data.py): quest
  texts, givers, targets, spawn points and drops, all from the original level
  60 game. Forever keeps that world but changes some of it, and adds more than
  a thousand quests that no table lists by name. The companion says so
  wherever it shows this data.

Uses only the Python standard library.
"""

import argparse
import collections
import csv
import io
import os
import re
import sys

import build_data

ROOT = build_data.ROOT
OUT = os.path.join(ROOT, "companion", "src-tauri", "data", "guide.tsv")

# Race bits, as pfQuest's quests have them.
ALLIANCE = 1 | 4 | 8 | 64
HORDE = 2 | 16 | 32 | 128

# Dungeons and raids by map ID: where the entrance is (area ID), which side's
# land that is, and for the new ones the levels Blizzard announced
# (worldofwarcraft.blizzard.com/en-us/news/24301455). The other levels are the
# game's own (LFGDungeons), and the names and bosses all are.
# map: (area of the entrance, side, (lowest, highest) or None, LFGDungeons IDs, note)
DUNGEONS = {
    389: (1637, "H", None, (3,), "入口在奥格瑞玛暗影裂口"),
    43: (17, "", None, (1,), "入口在贫瘠之地十字路口西南的骷髅山洞里"),
    36: (40, "A", None, (5,), "入口在西部荒野月溪镇的矿洞里"),
    33: (130, "H", None, (7,), "入口在银松森林焚木村上方的城堡"),
    34: (1519, "A", None, (11,), "入口在暴风城运河区"),
    48: (331, "", None, (9,), "入口在灰谷西北海边的佐拉姆海岸"),
    90: (1, "A", None, (13,), "入口在丹莫罗；部落可以从藏宝海湾传送过去"),
    47: (17, "", None, (15,), "入口在贫瘠之地最南边"),
    189: (85, "H", None, (17,), "入口在提瑞斯法林地东北的修道院，分墓地、图书馆、军械库、大教堂四个区"),
    129: (17, "", None, (19,), "入口在贫瘠之地最南边，剃刀沼泽对面"),
    70: (3, "", None, (21,), "入口在荒芜之地北部"),
    209: (440, "", None, (23,), "入口在塔纳利斯西北"),
    349: (405, "", None, (25,), "入口在凄凉之地西南部"),
    109: (8, "", None, (27,), "入口在悲伤沼泽中央的湖底神庙"),
    230: (25, "", None, (29,), "入口在黑石山里面"),
    229: (25, "", None, (31, 43), "入口在黑石山里面；分黑下（5 人）和黑上，进黑上要有人有晋升印章"),
    429: (357, "", None, (33, 35, 37), "入口在菲拉斯的厄运之槌，分东、西、北三个区"),
    289: (28, "", None, (2,), "入口在西瘟疫之地的凯尔达隆岛，进门要有人有骷髅钥匙或会开锁"),
    329: (139, "", None, (39,), "入口在东瘟疫之地北部，分血色区和亡灵区"),
    3065: (1, "A", (13, 18), (), "入口在铁炉堡下面；部落要跑进联盟地盘"),
    2999: (85, "H", (15, 20), (), "入口在提瑞斯法林地"),
    2998: (11, "", (24, 29), (), "入口在湿地的维尔加挖掘场一带"),
    2959: (36, "", (28, 33), (), "入口在奥特兰克山脉的达拉然"),
    2970: (33, "", (35, 40), (), "入口在荆棘谷外海"),
    3039: (16591, "", (40, 45), (), "入口在新地区河林"),
    2994: (15, "", (48, 53), (), "入口在尘泥沼泽外海的奥卡兹岛"),
    2974: (16, "", (55, 60), (), "入口在艾萨拉"),
    3001: (490, "", (58, 60), (), "入口在安戈洛环形山"),
}
RAIDS = {
    249: (15, "入口在尘泥沼泽南部，要做钥匙任务"),
    409: (25, "从黑石深渊里进，做过「熔火之心的传送门」任务可以直接传进去"),
    469: (25, "从黑石塔上层进"),
    309: (33, "入口在荆棘谷北部"),
    2981: (616, "无限新团本，在海加尔山"),
    3052: (616, "无限新团本，在海加尔山"),
}
NEW_DUNGEONS = {3065, 2999, 2998, 2959, 2970, 3039, 2994, 2974, 3001, 2981, 3052}

# Zones players quest in, beside every outdoor one the game gives levels for.
ZONE_NOTES = {
    16593: "无限新地区，天裔的出生地",
    16591: "无限新地区",
    16651: "无限新地区；游戏数据里没有等级，玩家攻略说法不一，大约 40–53 级",
    616: "无限新开放的满级地区，两个新团本在这里",
}
ZONE_LEVELS = {616: (60, 60), 16593: (1, 12)}
CITIES = {1497, 1519, 1537, 1637, 1638, 1657}
# Zones left out: seas, unused and test ones, and places inside others.
NOT_ZONES = {25, 41, 269, 293, 377, 493}

QUEST_JUNK = re.compile(r"<|\[|UNUSED|DEPRECATED|NYI|TEST|\bOLD\b|REUSE|TXT|TODO", re.I)
CJK = re.compile("[\u4e00-\u9fff]")


# Reading pfQuest's Lua tables. ---------------------------------------------

TOKEN = re.compile(r'\s*(?:(--[^\n]*)|"((?:[^"\\]|\\.)*)"|(-?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?)'
                   r'|([A-Za-z_][\w.]*)|([{}\[\]=,;()]))')
ESCAPES = {"n": "\n", "t": "\t", "r": ""}


def parse_lua_table(text, name):
    """The one table a pfQuest data file assigns, as dicts."""
    tokens = []
    at = 0
    while True:
        match = TOKEN.match(text, at)
        if not match:
            if text[at:].strip():
                sys.exit("%s: cannot read %r" % (name, text[at:at + 40]))
            break
        at = match.end()
        comment, string, number, word, mark = match.groups()
        if comment is not None:
            continue
        if string is not None:
            tokens.append(("value", re.sub(r"\\(.)", lambda m: ESCAPES.get(m.group(1), m.group(1)), string)))
        elif number is not None:
            tokens.append(("value", float(number) if re.search(r"[.eE]", number) else int(number)))
        elif word is not None:
            tokens.append(("value", {"true": True, "false": False, "nil": None}.get(word, word)))
        else:
            tokens.append((mark, None))
    position = 0

    def value():
        nonlocal position
        kind, found = tokens[position]
        position += 1
        if kind == "value":
            return found
        if kind != "{":
            sys.exit("%s: unexpected %r" % (name, kind))
        table, index = {}, 1
        while tokens[position][0] != "}":
            if tokens[position][0] == "[":
                position += 1
                key = value()
                position += 2  # ] =
                table[key] = value()
            else:
                table[index] = value()
                index += 1
            if tokens[position][0] in ",;":
                position += 1
        position += 1
        return table

    while tokens[position][0] != "=":
        position += 1
    position += 1
    return value()


def pfquest(path, cache):
    url = build_data.PFQUEST_URL % (build_data.PFQUEST_COMMIT, path)
    name = "pfquest_%s_%s" % (build_data.PFQUEST_COMMIT[:12], path.replace("/", "_"))
    return parse_lua_table(build_data.cached_fetch(url, cache, name).decode("utf-8"), path)


def table_rows(table, locale, build, cache):
    url = "%s/db2/%s/csv?build=%s&locale=%s" % (build_data.API, table, build, locale)
    raw = build_data.cached_fetch(url, cache, "guide_%s_%s_%s.csv" % (table, locale, build))
    if raw.lstrip().startswith(b"{"):
        sys.exit("wago.tools error for %s %s: %s" % (table, locale, raw[:200]))
    return {int(row["ID"]): row for row in csv.DictReader(io.StringIO(raw.decode("utf-8")))}


def addon_items():
    """Item ID → (English, Chinese), as the addon has them."""
    path = os.path.join(build_data.DEFAULT_OUT, "Items.lua")
    names = {}
    for line in open(path, encoding="utf-8"):
        match = re.match(r'^\[(\d+)\]="((?:[^"\\]|\\.)*)",$', line.rstrip("\n"))
        if match:
            text = re.sub(r"\\(.)", lambda m: ESCAPES.get(m.group(1), m.group(1)), match.group(2))
            en, _, zh = text.partition("\t")
            names[int(match.group(1))] = (en, zh)
    if len(names) < 10000:
        sys.exit("%s: only %d item names" % (path, len(names)))
    return names


def addon_npcs():
    """English NPC name → Chinese, corrected for Forever by build_data.py."""
    path = os.path.join(build_data.DEFAULT_OUT, "Npcs.lua")
    names = {}
    for line in open(path, encoding="utf-8"):
        match = re.search(r'"((?:[^"\\]|\\.)*)",$', line.rstrip("\n"))
        if match and "\\t" in match.group(1):
            text = re.sub(r"\\(.)", lambda m: ESCAPES.get(m.group(1), m.group(1)), match.group(1))
            en, _, zh = text.partition("\t")
            names.setdefault(en, zh)
    return names


# Making the rows. -----------------------------------------------------------

def clean(text):
    """Quest text without the game's placeholders, on one line."""
    text = re.sub(r"\$[gG]([^:;]*):([^;]*);", r"\1", text)
    text = text.replace("$B", " ").replace("$b", " ")
    for placeholder, word in (("$N", "你"), ("$n", "你"), ("$C", "冒险者"), ("$c", "冒险者"), ("$R", "冒险者"), ("$r", "冒险者")):
        text = text.replace(placeholder, word)
    return re.sub(r"\s+", " ", text).strip()


def levels(text):
    """pfQuest's "24-25" or "63"."""
    numbers = [int(n) for n in re.findall(r"\d+", str(text or ""))]
    return (numbers[0], numbers[-1]) if numbers else (0, 0)


def place(coords, known):
    """Where most of the spawn points are: (area, x, y), or None. The point is
    the spawn nearest their middle, so it is one that exists."""
    by_area = collections.defaultdict(list)
    for point in (coords or {}).values():
        if point.get(3) in known:
            by_area[point[3]].append((point[1], point[2]))
    if not by_area:
        return None
    area, points = max(by_area.items(), key=lambda item: (len(item[1]), -item[0]))
    middle = (sorted(p[0] for p in points)[len(points) // 2], sorted(p[1] for p in points)[len(points) // 2])
    x, y = min(points, key=lambda p: ((p[0] - middle[0]) ** 2 + (p[1] - middle[1]) ** 2, p))
    return area, x, y


def side_of(race, giver_sides):
    if race:
        if race & ALLIANCE and not race & HORDE:
            return "A"
        if race & HORDE and not race & ALLIANCE:
            return "H"
        if race & HORDE and race & ALLIANCE:
            return ""
    sides = {s for s in giver_sides if s}
    if sides == {"A"}:
        return "A"
    if sides == {"H"}:
        return "H"
    return ""


def percentile(values, share):
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * share))]


def build(build_id, era_build, cache):
    get = lambda table, locale: table_rows(table, locale, build_id, cache)
    areas, areas_zh = get("AreaTable", "enUS"), get("AreaTable", "zhCN")
    maps, maps_zh = get("Map", "enUS"), get("Map", "zhCN")
    lfg, lfg_zh, tuning = get("LFGDungeons", "enUS"), get("LFGDungeons", "zhCN"), get("ContentTuning", "enUS")
    encounters, encounters_zh = get("DungeonEncounter", "enUS"), get("DungeonEncounter", "zhCN")
    sparse = get("ItemSparse", "enUS")
    era_sparse = table_rows("ItemSparse", "enUS", era_build, cache)
    exists = set(get("QuestV2", "enUS"))

    quests = pfquest("db/quests.lua", cache)
    quest_en, quest_zh = pfquest("db/enUS/quests.lua", cache), pfquest("db/zhCN/quests.lua", cache)
    units, objects, items = (pfquest("db/%s.lua" % n, cache) for n in ("units", "objects", "items"))
    shared_loot = pfquest("db/refloot.lua", cache)
    unit_en, unit_zh = pfquest("db/enUS/units.lua", cache), pfquest("db/zhCN/units.lua", cache)
    object_en, object_zh = pfquest("db/enUS/objects.lua", cache), pfquest("db/zhCN/objects.lua", cache)
    item_names, npc_zh = addon_items(), addon_npcs()

    rows = []
    known = {area for area in areas if CJK.search(areas_zh[area]["AreaName_lang"])}

    # Zones: the levels the game gives the places in them.
    inside = collections.defaultdict(list)
    for row in areas.values():
        level = int(row["ExplorationLevel"])
        if level > 0:
            inside[int(row["ParentAreaID"])].append(level)
    quest_levels = collections.defaultdict(list)
    for quest, row in quests.items():
        for unit in ((row.get("start") or {}).get("U") or {}).values():
            spot = place(units.get(unit, {}).get("coords"), known)
            if spot and not row.get("event") and quest in exists:
                quest_levels[spot[0]].append(row.get("lvl") or 0)
                break
    zones = {}
    for area, row in sorted(areas.items()):
        if row["ParentAreaID"] != "0" or row["ContinentID"] not in ("0", "1", "2991") or area in NOT_ZONES:
            continue
        if area not in known or not (inside[area] or area in ZONE_NOTES or area in CITIES):
            continue
        side = {"2": "A", "4": "H"}.get(row["FactionGroupMask"], "")
        if area in ZONE_LEVELS:
            low, high = ZONE_LEVELS[area]
        elif not inside[area]:
            low, high = 0, 0
        elif side and min(inside[area]) <= 5:
            # Where a race starts: its first places have no level.
            low, high = 1, min(12, max(inside[area]))
        else:
            # Without the odd place far above the rest (a raid's entrance).
            low, high = percentile(inside[area], 0.1), percentile(inside[area], 0.9)
            here = quest_levels.get(area)
            if here:
                high = max(low, min(high, percentile(here, 0.9)))
        kind = "city" if area in CITIES else "zone"
        zones[area] = row["AreaName_lang"]
        rows.append(("Z", area, row["AreaName_lang"], areas_zh[area]["AreaName_lang"], low, high, side, kind,
                     ZONE_NOTES.get(area, "")))

    # Dungeons and raids, with their bosses.
    unit_ids = {}
    # Leftovers of the original game's making.
    for unit in [u for u, name in unit_en.items() if re.search(r"UNUSED|TEST|\(\d+\)|DND", name)]:
        units.pop(unit, None)
    for unit, name in sorted(unit_en.items()):
        if unit in units:
            unit_ids.setdefault(name, unit)
    boss_place = {}
    kept_units = set()

    def boss_list(map_id):
        bosses, seen = [], set()
        rows_here = [(int(r["OrderIndex"]), i) for i, r in encounters.items() if int(r["MapID"]) == map_id]
        for _, encounter in sorted(rows_here):
            en, zh = encounters[encounter]["Name_lang"], encounters_zh[encounter]["Name_lang"]
            unit = unit_ids.get(en, 0)
            if en in seen or zh in seen or en == maps[map_id]["MapName_lang"]:
                continue
            seen.update((en, zh))
            if unit:
                kept_units.add(unit)
                boss_place.setdefault(unit, map_id)
            bosses.append("%d:%s:%s" % (unit, en.replace(":", " "), zh.replace(":", " ")))
        return ";".join(bosses)

    for map_id, (area, side, official, lfg_ids, note) in DUNGEONS.items():
        if official:
            low, high = official
        else:
            low = min(int(tuning[int(lfg[i]["ContentTuningID"])]["MinLevelSquish"]) for i in lfg_ids)
            found = [levels(units[int(b.split(":")[0])].get("lvl"))[1]
                     for b in boss_list(map_id).split(";") if int(b.split(":")[0] or 0)]
            # Bosses' own levels; summoned and optional ones far above do not count.
            high = min(60, percentile(found, 0.8)) if found else low
        rows.append(("D", map_id, maps[map_id]["MapName_lang"], maps_zh[map_id]["MapName_lang"], low, max(low, high),
                     side, area, "dungeon", int(map_id in NEW_DUNGEONS), boss_list(map_id), note))
    for map_id, (area, note) in RAIDS.items():
        en, zh = maps[map_id]["MapName_lang"], maps_zh[map_id]["MapName_lang"]
        rows.append(("D", map_id, en, zh, 60, 60, "", area, "raid", int(map_id in NEW_DUNGEONS), boss_list(map_id), note))

    # Quests that are still in the game.
    kept_quests, wanted_items, kept_objects = {}, set(), set()
    for quest, row in quests.items():
        text = quest_zh.get(quest, {})
        title, title_en = text.get("T", ""), quest_en.get(quest, {}).get("T", "")
        if quest not in exists or not CJK.search(title) or QUEST_JUNK.search(title_en) or not row.get("start"):
            continue
        kept_quests[quest] = row
    after = collections.defaultdict(list)
    for quest, row in kept_quests.items():
        for before in (row.get("pre") or {}).values():
            if before in kept_quests:
                after[before].append(quest)

    def refs(table, kinds="UOI"):
        found = []
        for kind in kinds:
            for one in dict.fromkeys((table.get(kind) or {}).values()):
                if kind == "U" and one in units and one in unit_zh:
                    kept_units.add(one)
                    found.append("u%d" % one)
                elif kind == "O" and one in objects and one in object_zh:
                    kept_objects.add(one)
                    found.append("o%d" % one)
                elif kind in ("I", "IR") and one in item_names:
                    wanted_items.add(one)
                    found.append("i%d" % one)
        return found

    quest_rows = []
    for quest, row in sorted(kept_quests.items()):
        start, end = refs(row.get("start") or {}), refs(row.get("end") or {}, "UO")
        needs = refs(row.get("obj") or {}, ("U", "O", "I"))
        givers = [units[u].get("fac", "") for u in ((row.get("start") or {}).get("U") or {}).values() if u in units]
        race = row.get("race") or 0
        quest_rows.append((
            "Q", quest, clean(quest_en.get(quest, {}).get("T", "")), clean(quest_zh[quest]["T"]),
            row.get("lvl") or 0, row.get("min") or 0, side_of(race, givers), 0 if race == 255 else race, row.get("class") or 0,
            row.get("skill") or 0, int(bool(row.get("event"))), ",".join(start), ",".join(end), ",".join(needs),
            ",".join(str(p) for p in (row.get("pre") or {}).values() if p in kept_quests),
            ",".join(str(n) for n in after[quest]), clean(quest_zh[quest].get("O", ""))))

    # Items that come from somewhere we know, or that a quest wants.
    item_rows = []
    for item, row in sorted(items.items()):
        if item not in item_names:
            continue
        drops = collections.defaultdict(float)
        for unit, chance in (row.get("U") or {}).items():
            drops[("u", unit)] = max(drops[("u", unit)], chance)
        for thing, chance in (row.get("O") or {}).items():
            drops[("o", thing)] = max(drops[("o", thing)], chance)
        for shared, chance in (row.get("R") or {}).items():
            for kind, letter in (("U", "u"), ("O", "o")):
                for one in (shared_loot.get(shared, {}).get(kind) or {}):
                    drops[(letter, one)] = max(drops[(letter, one)], chance)
        drops = {(k, i): c for (k, i), c in drops.items()
                 if (i in units and i in unit_zh if k == "u" else i in objects and i in object_zh)}
        vendors = sorted(u for u in (row.get("V") or {}) if u in units and u in unit_zh)
        if not drops and not vendors and item not in wanted_items:
            continue
        stats = sparse.get(item) or era_sparse.get(item) or {}
        quality = int(stats.get("OverallQualityID") or 0)
        # Grey drops nobody asks about.
        if quality == 0 and item not in wanted_items:
            continue
        sources = []
        many = len(drops) > 25
        if many:
            sources.append("w%d" % len(drops))
        # A boss of a dungeon first, then the likeliest.
        ranked = sorted(drops.items(), key=lambda d: (-(d[0][0] == "u" and d[0][1] in boss_place), -d[1], d[0]))
        for (kind, one), chance in ranked[:2 if many else 5]:
            (kept_units if kind == "u" else kept_objects).add(one)
            sources.append("%s%d:%g" % (kind, one, round(chance, 2)))
        for unit in vendors[:4]:
            kept_units.add(unit)
            sources.append("v%d" % unit)
        en, zh = item_names[item]
        item_rows.append(("I", item, en, zh, quality, int(stats.get("RequiredLevel") or 0),
                          int(stats.get("InventoryType") or 0), ",".join(sources)))

    def place_text(coords, unit=None):
        if unit in boss_place:
            return "d%d" % boss_place[unit]
        found = place(coords, known)
        return "%d,%g,%g" % found if found else ""

    for unit in sorted(kept_units):
        row = units[unit]
        low, high = levels(row.get("lvl"))
        en = unit_en.get(unit, "")
        rows.append(("U", unit, en, npc_zh.get(en) or unit_zh.get(unit) or en, low, high, int(row.get("rnk") or 0),
                     {"A": "A", "H": "H"}.get(row.get("fac"), ""), place_text(row.get("coords"), unit)))
    for thing in sorted(kept_objects):
        rows.append(("O", thing, object_en.get(thing, ""), object_zh.get(thing, ""), place_text(objects[thing].get("coords"))))
    rows += item_rows
    rows += quest_rows

    # Every place a row names must have a name itself.
    named = {row[1] for row in rows if row[0] == "Z"}
    used = set()
    for row in rows:
        if row[0] in "UO":
            text = row[-1]
            if text and text[0] != "d":
                used.add(int(text.split(",")[0]))
        elif row[0] == "D":
            used.add(row[7])
    for area in sorted(used - named):
        rows.append(("A", area, areas[area]["AreaName_lang"], areas_zh[area]["AreaName_lang"]))
    unnamed_new = len(exists - set(quests))
    return rows, unnamed_new


def render(rows, build_id, unnamed_new):
    lines = [
        "# WildLinguist companion guide data. Generated by tools/build_guide_data.py.",
        "# Do not edit by hand: run the script again.",
        "# Names, levels, bosses and which quests exist: game data belonging to Blizzard Entertainment",
        "# (WoW: Forever %s, from wago.tools). Quest texts, places and drops: pfQuest" % build_id,
        "# (MIT licence, commit %s; see addon/WildLinguist/Data/Npcs.lua)." % build_data.PFQUEST_COMMIT[:12],
        "\t".join(("V", build_id, str(unnamed_new))),
    ]
    for row in rows:
        fields = [str(f) for f in row]
        if any("\t" in f or "\n" in f for f in fields):
            sys.exit("unusable row %r" % (row,))
        lines.append("\t".join(fields))
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--build", help="wowf build, e.g. 1.60.1.71542 (default: latest)")
    parser.add_argument("--era-build", help="wow_classic_era build (default: latest)")
    parser.add_argument("--cache", help="folder for downloads, reused next time")
    parser.add_argument("--out", default=OUT)
    args = parser.parse_args()
    build_id = args.build or build_data.latest_build()
    era_build = args.era_build or build_data.latest_build(build_data.ERA_PRODUCT)
    rows, unnamed_new = build(build_id, era_build, args.cache)
    text = render(rows, build_id, unnamed_new)
    with open(args.out, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    counts = collections.Counter(row[0] for row in rows)
    print("wrote %s: %d KB, build %s, %s; %d quests of the game are not in pfQuest" % (
        os.path.relpath(args.out, ROOT), len(text.encode("utf-8")) // 1024, build_id,
        ", ".join("%s %d" % pair for pair in sorted(counts.items())), unnamed_new))


if __name__ == "__main__":
    main()
