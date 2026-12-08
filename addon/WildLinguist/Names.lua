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

-- For a link of kind/id whose text is shown in Chinese, the same text in
-- English; nil if it is not Chinese or not known.
function ns.EnglishText(kind, id, shown)
	local english, chinese = ns.GetNames(kind, id)
	if not english or shown == english then
		return nil
	end
	local rest = Remainder(shown, chinese) or Remainder(shown, ns.GetClientName(kind, id))
	if rest then
		return english .. rest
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
	if Remainder(shown, english) then
		return client or chinese
	end
	if Remainder(shown, chinese) or Remainder(shown, client) then
		return english
	end
	return nil
end
