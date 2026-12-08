-- Name lookups: the English and Chinese names of items, spells and NPCs.
local _, ns = ...

local data = ns.data or {}
local Split = ns.Split

local BY_ID = { item = true, spell = true, npc = true }

-- Returns english, chinese from the bundled data, or nil if unknown.
function ns.GetNames(kind, id)
	if not BY_ID[kind] or type(id) ~= "number" or not data[kind] then
		return nil
	end
	return Split(data[kind][id])
end

-- The name the game client itself shows (Chinese on the zhCN client), if it
-- knows it yet. It is the authority when the bundled data is from an older
-- build.
function ns.GetClientName(kind, id)
	local name
	if kind == "item" and C_Item and C_Item.GetItemNameByID then
		name = C_Item.GetItemNameByID(id)
	elseif kind == "spell" and C_Spell and C_Spell.GetSpellName then
		name = C_Spell.GetSpellName(id)
	end
	if type(name) == "string" and name ~= "" and ns.IsUsable(name) then
		return name
	end
	return nil
end

-- If shown equals name, or starts with it (link text can carry an icon after
-- the name), returns what follows name in shown ("" for an exact match).
local function Remainder(shown, name)
	if not name or name == "" then
		return nil
	end
	if shown == name then
		return ""
	end
	if #shown > #name and shown:sub(1, #name) == name then
		return shown:sub(#name + 1)
	end
	return nil
end

-- Random items: "of the Bear" after the English name, 野熊之 before the
-- Chinese one. If shown is name with such a beginning, returns what follows
-- name in shown, and the English ending.
local function ChineseSuffix(shown, name)
	for _, entry in ipairs(data.suffix or {}) do
		local en, zh = Split(entry)
		local base = Remainder(shown, zh)
		local rest = base and Remainder(base, name)
		if rest then
			return rest, " " .. en
		end
	end
	return nil
end

-- The Chinese for the ending that text starts with, or "".
local function EnglishSuffix(text)
	for _, entry in ipairs(data.suffix or {}) do
		local en, zh = Split(entry)
		local rest = Remainder(text, " " .. en)
		if rest and not rest:find("^%a") then
			return zh
		end
	end
	return ""
end

-- If text starts with a spell's rank in Chinese, such as "（等级 3）" or
-- " 等级 3", returns it with the rank in English: " (Rank 3)", " Rank 3".
function ns.EnglishRank(text)
	local spaced = text:gsub("\194\160", " ")
	local rank, after = spaced:match("^ *（ *等级 *(%d+) *）(.*)$")
	if not rank then
		rank, after = spaced:match("^ *%( *等级 *(%d+) *%)(.*)$")
	end
	if rank then
		return " (Rank " .. rank .. ")" .. after
	end
	rank, after = spaced:match("^ *等级 *(%d+)(.*)$")
	if rank then
		return " Rank " .. rank .. after
	end
	return text
end

-- For a link of kind/id whose text is shown in Chinese, the same text in
-- English; nil if it is not Chinese or not known.
function ns.EnglishText(kind, id, shown)
	local english, chinese = ns.GetNames(kind, id)
	if not english or shown == english then
		return nil
	end
	local rest = Remainder(shown, chinese) or Remainder(shown, ns.GetClientName(kind, id))
	local suffix = ""
	if not rest and kind == "item" then
		rest, suffix = ChineseSuffix(shown, chinese)
		if not rest then
			rest, suffix = ChineseSuffix(shown, ns.GetClientName(kind, id))
		end
	end
	if rest then
		if kind == "spell" then
			rest = ns.EnglishRank(rest)
		end
		return english .. suffix .. rest
	end
	return nil
end

-- For a link shown in one language, the name in the other one: Chinese for
-- an English link, English for a Chinese link. nil if neither matches.
function ns.OtherLanguageName(kind, id, shown)
	local english, chinese = ns.GetNames(kind, id)
	if not english then
		return nil
	end
	local client = ns.GetClientName(kind, id)
	local rest = Remainder(shown, english)
	if rest then
		local name = client or chinese
		if kind == "item" then
			name = EnglishSuffix(rest) .. name
		end
		return name
	end
	if Remainder(shown, chinese) or Remainder(shown, client) then
		return english
	end
	return kind == "item" and ns.EnglishText(kind, id, shown) or nil
end

-- The English name of an item, with its random ending if shown, the name the
-- game shows, has one.
function ns.EnglishItem(id, shown)
	local english = ns.GetNames("item", id)
	if english and type(shown) == "string" and ns.IsUsable(shown) then
		return ns.EnglishText("item", id, shown) or english
	end
	return english
end
