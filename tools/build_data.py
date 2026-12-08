#!/usr/bin/env python3
"""Generate the WildLinguist name tables.

Item, spell and zone names come from the game's own DB2 tables as published by
wago.tools, in the enUS and zhCN locales, for the WoW: Forever product
(``wowf``). Forever's client data lacks the names of some 10,000 old items that
are in the game (the server sends them); those come from Classic Era
(``wow_classic_era``), where they have the same IDs.

NPC names are mostly not in the game's DB2 tables (the server sends them), so
they come from pfQuest's database of level 60 NPCs (MIT licence, pinned
commit), corrected with the NPC and dungeon boss names that the Forever data
does have. The script uses only the Python standard library.

    python3 tools/build_data.py                 # latest wowf build
    python3 tools/build_data.py --build 1.60.1.71309
    python3 tools/build_data.py --cache /tmp/db2  # keep/reuse the CSV downloads

Output: addon/WildLinguist/Data/*.lua (overwritten).
"""

import argparse
import csv
import io
import json
import os
import re
import sys
import urllib.request

PRODUCT = "wowf"
ERA_PRODUCT = "wow_classic_era"
LOCALES = ("enUS", "zhCN")
API = "https://wago.tools"
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_OUT = os.path.join(ROOT, "addon", "WildLinguist", "Data")

# (table, name column)
TABLES = {
    "ItemSparse": "Display_lang",
    "ItemNameDescription": "Description_lang",
    "SpellName": "Name_lang",
    "Map": "MapName_lang",
    "AreaTable": "AreaName_lang",
    "Creature": "Name_lang",
    "DungeonEncounter": "Name_lang",
}

PFQUEST_COMMIT = "104f35678ca39ab1fb78b655f815cc7016f5e0c8"
PFQUEST_URL = "https://raw.githubusercontent.com/shagu/pfQuest/%s/%s"
# Dungeon encounters whose name matches no NPC are listed under these IDs.
ENCOUNTER_ID_BASE = 100000000
# Chat matching (Data/Mentions.lua). Ordinary English words that are also
# one-word boss, NPC or place names: never matched whatever their case.
COMMON_WORDS = {"Beastmaster", "Bolt", "Cinder", "Cookie", "Glutton", "Landslide",
                "Mason", "Phalanx", "Plunder", "Weaver",
                "Blacksmith", "Brill", "Camp", "City", "Crafting", "Farm", "Lighthouse",
                "Mine", "Mines", "Prison", "Ruins", "Stables", "Waterworks"}
# Words that start an NPC's name and can be left out when people talk about it.
TITLES = {
    "Ambassador", "Apothecary", "Archbishop", "Archmage", "Archdruid", "Baron", "Baroness",
    "Bloodlord", "Brother", "Captain", "Chief", "Chieftain", "Commander", "Corporal",
    "Councilman", "Count", "Countess", "Deathstalker", "Doctor", "Duke", "Elder", "Emperor",
    "Father", "Field", "Foreman", "General", "Grand", "High", "Highlord", "Innkeeper", "Keeper",
    "King", "Lady", "Lieutenant", "Lord", "Magister", "Majordomo", "Marshal", "Master",
    "Mayor", "Mistress", "Mother", "Overlord", "Priest", "Priestess", "Prince", "Princess",
    "Prospector", "Queen", "Ranger", "Sergeant", "Sir", "Sister", "Warchief", "Warden",
    "Watcher",
}

csv.field_size_limit(1 << 30)


def fetch(url):
    req = urllib.request.Request(url, headers={"User-Agent": "WildLinguist-build-data"})
    with urllib.request.urlopen(req, timeout=300) as resp:
        return resp.read()


def latest_build(product=PRODUCT):
    builds = json.loads(fetch(API + "/api/builds"))
    entries = builds.get(product) or []
    if not entries:
        sys.exit("wago.tools lists no builds for product %r" % product)
    return entries[0]["version"]


def load_table(table, column, locale, build, cache):
    raw = None
    path = None
    if cache:
        path = os.path.join(cache, "%s_%s_%s.csv" % (table, locale, build))
        if os.path.exists(path):
            with open(path, "rb") as f:
                raw = f.read()
    if raw is None:
        url = "%s/db2/%s/csv?build=%s&locale=%s" % (API, table, build, locale)
        print("  fetching", url, file=sys.stderr)
        raw = fetch(url)
        if raw.lstrip().startswith(b"{"):
            sys.exit("wago.tools error for %s %s: %s" % (table, locale, raw[:200]))
        if path:
            os.makedirs(cache, exist_ok=True)
            with open(path, "wb") as f:
                f.write(raw)
    reader = csv.DictReader(io.StringIO(raw.decode("utf-8")))
    return {int(row["ID"]): (row[column] or "").strip() for row in reader}


def cached_fetch(url, cache, name):
    path = os.path.join(cache, name) if cache else None
    if path and os.path.exists(path):
        with open(path, "rb") as f:
            return f.read()
    print("  fetching", url, file=sys.stderr)
    raw = fetch(url)
    if path:
        os.makedirs(cache, exist_ok=True)
        with open(path, "wb") as f:
            f.write(raw)
    return raw


PF_LINE = re.compile(r'^\s*\[(\d+)\]\s*=\s*"((?:[^"\\]|\\.)*)",?\s*$')


def load_pfquest_units(locale, cache):
    url = PFQUEST_URL % (PFQUEST_COMMIT, "db/%s/units.lua" % locale)
    raw = cached_fetch(url, cache, "pfquest_%s_units_%s.lua" % (PFQUEST_COMMIT[:12], locale))
    out = {}
    for line in raw.decode("utf-8").splitlines():
        m = PF_LINE.match(line)
        if m:
            out[int(m.group(1))] = re.sub(r"\\(.)", r"\1", m.group(2))
    if len(out) < 1000:
        sys.exit("pfQuest %s units: only %d names parsed" % (locale, len(out)))
    return out


def pfquest_license(cache):
    url = PFQUEST_URL % (PFQUEST_COMMIT, "LICENSE")
    return cached_fetch(url, cache, "pfquest_%s_LICENSE" % PFQUEST_COMMIT[:12]).decode("utf-8").strip()


def word_count(name):
    return len(re.findall(r"[A-Za-z0-9']+", name))


def load_pair(table, build, cache):
    column = TABLES[table]
    en = load_table(table, column, "enUS", build, cache)
    zh = load_table(table, column, "zhCN", build, cache)
    return en, zh


def lua_string(s):
    out = ['"']
    for ch in s:
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\r":
            out.append("\\r")
        elif ch == "\t":
            out.append("\\t")
        elif ord(ch) < 32:
            out.append("\\%03d" % ord(ch))
        else:
            out.append(ch)
    out.append('"')
    return "".join(out)


def clean(name):
    # The separator inside an entry is a tab; game names never contain one.
    return name.replace("\t", " ").strip()


# Internal and retired rows that players never see.
INTERNAL = re.compile(r"deprecated|depricated|\bunused\b|^monster - |\b(dnd|dnt|dnr)\b"
                      r"|only gm can see|\btrigger\b|\binvisible\b|no longer in use", re.IGNORECASE)
NON_ASCII = re.compile(r"[^\x00-\x7f]")


def pairs_by_id(en, zh):
    """id -> (en, zh) for rows players can meet: both names present, the
    Chinese one actually translated, and not an internal row."""
    out = {}
    for rid, en_name in en.items():
        zh_name = zh.get(rid, "")
        en_name, zh_name = clean(en_name), clean(zh_name)
        if not en_name or not zh_name or en_name == zh_name:
            continue
        if not NON_ASCII.search(zh_name) or INTERNAL.search(en_name):
            continue
        out[rid] = (en_name, zh_name)
    return out


HEADER = """-- WildLinguist name data: {what}.
-- Generated by tools/build_data.py from the game's DB2 tables ({tables}),
-- {product} build {build}, locales enUS and zhCN, via wago.tools.
-- Do not edit by hand: run the script again.
-- Each entry is "English<TAB>Chinese". Item and spell names are game data
-- belonging to Blizzard Entertainment.
local _, ns = ...
ns.data = ns.data or {{}}
"""


def write_by_id(path, key, what, tables, rows, build):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(HEADER.format(what=what, tables=tables, product=PRODUCT, build=build))
        f.write("ns.data.%s = {\n" % key)
        for rid in sorted(rows):
            en_name, zh_name = rows[rid]
            f.write("[%d]=%s,\n" % (rid, lua_string(en_name + "\t" + zh_name)))
        f.write("}\n")


def write_list(path, key, what, tables, rows, build):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(HEADER.format(what=what, tables=tables, product=PRODUCT, build=build))
        f.write("ns.data.%s = {\n" % key)
        for en_name, zh_name in rows:
            f.write("%s,\n" % lua_string(en_name + "\t" + zh_name))
        f.write("}\n")


def build_items(build, era_build, cache):
    """id -> (en, zh) for items; how many of them are from Classic Era."""
    en, zh = load_pair("ItemSparse", build, cache)
    items = pairs_by_id(en, zh)
    exists = load_table("Item", "ID", "enUS", build, cache)
    era = pairs_by_id(*load_pair("ItemSparse", era_build, cache))
    extra = {rid: names for rid, names in era.items() if rid in exists and rid not in en}
    items.update(extra)
    return items, len(extra)


def build_suffixes(build, cache):
    """(en, zh) of the endings of random items: "of the Bear", 野熊之, which
    the Chinese client puts before the name."""
    rows = pairs_by_id(*load_pair("ItemNameDescription", build, cache)).values()
    return sorted({(en, zh) for en, zh in rows if en.startswith("of ") and zh.endswith("之")})


def build_npcs(build, cache):
    """id -> (en, zh) for NPCs; the English names of dungeon bosses; how many
    encounter-only entries were added."""
    npcs = pairs_by_id(load_pfquest_units("enUS", cache), load_pfquest_units("zhCN", cache))
    # The few NPCs in Forever's own tables are authoritative.
    npcs.update(pairs_by_id(*load_pair("Creature", build, cache)))
    # So are Forever's dungeon boss names: newer translations replace older
    # ones (Captain Greenskin is 绿皮船长 now, not 绿皮队长).
    encounters = pairs_by_id(*load_pair("DungeonEncounter", build, cache))
    boss_zh = {}
    for eid in sorted(encounters):
        en_name, zh_name = encounters[eid]
        boss_zh.setdefault(en_name, zh_name)
    for nid, (en_name, zh_name) in list(npcs.items()):
        if en_name in boss_zh:
            npcs[nid] = (en_name, boss_zh[en_name])
    known = {en_name for en_name, _ in npcs.values()}
    extra = 0
    for eid in sorted(encounters):
        en_name, zh_name = encounters[eid]
        if en_name not in known:
            known.add(en_name)
            npcs[ENCOUNTER_ID_BASE + eid] = (en_name, zh_name)
            extra += 1
    return npcs, set(boss_zh), extra


def words_of(name):
    return re.findall(r"[A-Za-z0-9']+", name)


def build_mentions(npcs, bosses, zones):
    """Keys to look English names up in chat by, and their Chinese.

    "rend blackhand"  a name of several words, any case
    "onyxia"          a one-word name matched in any case
    "=Hogger"         a one-word name matched only in this case
    """
    full = {}       # key -> zh, for real names
    aliases = {}    # key -> set of zh, for shortened names

    def key_for(words, anycase):
        if len(words) > 1:
            return " ".join(w.lower() for w in words)
        word = words[0]
        if len(word) < 3 or word in COMMON_WORDS:
            return None
        return word.lower() if anycase else "=" + word

    def add_alias(words, zh, anycase):
        if not words or (len(words) == 1 and len(words[0]) < 4):
            return
        key = key_for(words, anycase)
        if key:
            aliases.setdefault(key, set()).add(zh)

    for nid in sorted(npcs):
        en, zh = npcs[nid]
        words = words_of(en)
        if not words:
            continue
        boss = en in bosses
        key = key_for(words, boss)
        if key and key not in full:
            full[key] = zh
        # "General Drakkisath" -> "Drakkisath"
        rest = list(words)
        while len(rest) > 1 and rest[0] in TITLES:
            rest.pop(0)
        if len(rest) < len(words):
            add_alias(rest, zh, boss)
        # "Edwin VanCleef" (艾德温·范克里夫) -> "VanCleef"
        if len(rest) == 2 and "·" in zh:
            add_alias(rest[1:], zh, boss)

    for en, zh in zones:
        words = words_of(en)
        if not words:
            continue
        key = key_for(words, True)
        if key and key not in full:
            full[key] = zh
        # "Stormwind City" -> "Stormwind", "The Barrens" -> "Barrens"
        if len(words) == 2 and words[1] == "City":
            add_alias(words[:1], zh, True)
        if len(words) == 2 and words[0] == "The":
            add_alias(words[1:], zh, True)

    mentions = dict(full)
    for key, zhs in aliases.items():
        if key not in mentions and len(zhs) == 1:
            mentions[key] = next(iter(zhs))
    longest = {}
    for key in mentions:
        if not key.startswith("=") and " " in key:
            first = key.split(" ", 1)[0]
            longest[first] = max(longest.get(first, 0), key.count(" ") + 1)
    return mentions, longest


def write_mentions(path, mentions, longest, build):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("""-- WildLinguist chat matching: English NPC and place names -> Chinese.
-- Generated by tools/build_data.py from Npcs.lua and Zones.lua ({product}
-- build {build}). Do not edit by hand: run the script again.
-- Keys: "rend blackhand" (several words, any case), "onyxia" (one word, any
-- case), "=Hogger" (one word, this case only).
local _, ns = ...
ns.data = ns.data or {{}}
""".format(product=PRODUCT, build=build))
        f.write("ns.data.mention = {\n")
        for key in sorted(mentions):
            f.write("[%s]=%s,\n" % (lua_string(key), lua_string(mentions[key])))
        f.write("}\n")
        f.write("-- First word of a name of several words -> most words in such a name.\n")
        f.write("ns.data.mentionLength = {\n")
        for first in sorted(longest):
            f.write("[%s]=%d,\n" % (lua_string(first), longest[first]))
        f.write("}\n")


def write_npcs(path, npcs, build, licence):
    notice = "\n".join(("--   " + line).rstrip() for line in licence.splitlines())
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("""-- WildLinguist name data: NPC names by NPC ID.
-- Generated by tools/build_data.py. Do not edit by hand: run the script again.
-- Each entry is "English<TAB>Chinese". NPC names are game data belonging to
-- Blizzard Entertainment.
--
-- The NPC list and most names come from pfQuest (https://github.com/shagu/pfQuest,
-- commit {commit}), corrected with the Creature and DungeonEncounter tables of
-- {product} build {build}. IDs from {base} up are dungeon encounters that
-- match no NPC (encounter ID + {base}). pfQuest's licence:
--
{notice}
local _, ns = ...
ns.data = ns.data or {{}}
""".format(commit=PFQUEST_COMMIT, product=PRODUCT, build=build, base=ENCOUNTER_ID_BASE, notice=notice))
        f.write("ns.data.npc = {\n")
        for nid in sorted(npcs):
            en_name, zh_name = npcs[nid]
            f.write("[%d]=%s,\n" % (nid, lua_string(en_name + "\t" + zh_name)))
        f.write("}\n")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--build", help="game build, e.g. 1.60.1.71309 (default: latest %s build)" % PRODUCT)
    ap.add_argument("--era-build", help="Classic Era build (default: latest %s build)" % ERA_PRODUCT)
    ap.add_argument("--out", default=DEFAULT_OUT, help="output folder (default: %(default)s)")
    ap.add_argument("--cache", help="folder to keep downloaded CSVs in and reuse them from")
    args = ap.parse_args()

    build = args.build or latest_build()
    era_build = args.era_build or latest_build(ERA_PRODUCT)
    print("build", build, "and", era_build, file=sys.stderr)
    os.makedirs(args.out, exist_ok=True)

    items, era_items = build_items(build, era_build, args.cache)
    write_by_id(os.path.join(args.out, "Items.lua"), "item", "item names by item ID",
                "ItemSparse; missing names from %s %s" % (ERA_PRODUCT, era_build), items, build)
    suffixes = build_suffixes(build, args.cache)
    write_list(os.path.join(args.out, "Suffixes.lua"), "suffix", "endings of random items' names",
               "ItemNameDescription", suffixes, build)

    spells = pairs_by_id(*load_pair("SpellName", build, args.cache))
    write_by_id(os.path.join(args.out, "Spells.lua"), "spell", "spell names by spell ID",
                "SpellName", spells, build)

    # Zones are only searched, never looked up by ID: merge both tables and
    # keep each English/Chinese pair once.
    zones = []
    seen = set()
    for table in ("Map", "AreaTable"):
        rows = pairs_by_id(*load_pair(table, build, args.cache))
        for rid in sorted(rows):
            if rows[rid] not in seen:
                seen.add(rows[rid])
                zones.append(rows[rid])
    write_list(os.path.join(args.out, "Zones.lua"), "zone", "zone and instance names",
               "Map, AreaTable", zones, build)

    npcs, bosses, extra = build_npcs(build, args.cache)
    write_npcs(os.path.join(args.out, "Npcs.lua"), npcs, build, pfquest_license(args.cache))
    mentions, longest = build_mentions(npcs, bosses, zones)
    write_mentions(os.path.join(args.out, "Mentions.lua"), mentions, longest, build)

    with open(os.path.join(args.out, "Meta.lua"), "w", encoding="utf-8", newline="\n") as f:
        f.write("-- Generated by tools/build_data.py. Do not edit by hand.\n")
        f.write("local _, ns = ...\n")
        f.write("ns.data = ns.data or {}\n")
        f.write("ns.data.build = %s\n" % lua_string(build))

    print("items %d (%d from Classic Era), suffixes %d, spells %d, zones %d, npcs %d (+%d encounters), chat names %d" % (
        len(items), era_items, len(suffixes), len(spells), len(zones), len(npcs), extra, len(mentions)), file=sys.stderr)


if __name__ == "__main__":
    main()
