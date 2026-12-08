-- Words in chat: NPC and place names written in English, and slang, get
-- their Chinese after them: "Rend Blackhand(大酋长雷德·黑手)", "UBRS(黑上)".
--
-- The names to look for are in Data/Mentions.lua, made by tools/build_data.py,
-- which also decides how strictly each name is matched:
--   "rend blackhand"  names of several words, any case
--   "onyxia"          one-word names of bosses and places, any case
--   "=Hogger"         other one-word names, only as the game writes them,
--                     since many are ordinary English words too ("Burns")
-- Shortened names are in it as well: "Drakkisath" for General Drakkisath,
-- "VanCleef" for Edwin VanCleef, "Stormwind" for Stormwind City.
local _, ns = ...

local data = ns.data or {}
local mention = data.mention or {}
local longest = data.mentionLength or {}

local WORD = "[%w']+"

-- Only spaces, hyphens and dots may stand between the words of a name.
local function Joined(text, tokens, from, to)
	for k = from, to - 1 do
		local gap = text:sub(tokens[k].last + 1, tokens[k + 1].first - 1)
		if not gap:find("^[%s%-%.]*$") then
			return false
		end
	end
	return true
end

-- "Mankrik's" is Mankrik.
local function WithoutPossessive(word)
	local base = word:match("^(.-)'[sS]$")
	if base and base ~= "" then
		return base
	end
	return nil
end

-- A name of several words starting at token i: how many tokens, and its
-- Chinese.
local function MatchPhrase(text, tokens, i)
	local first = tokens[i].lower
	local most = longest[first]
	if not most then
		return 0
	end
	for count = math.min(most, #tokens - i + 1), 2, -1 do
		local words = { first }
		for k = 2, count do
			words[k] = tokens[i + k - 1].lower
		end
		local zh = mention[table.concat(words, " ")]
		if not zh then
			local base = WithoutPossessive(words[count])
			if base then
				words[count] = base
				zh = mention[table.concat(words, " ")]
			end
		end
		if zh and Joined(text, tokens, i, i + count - 1) then
			return count, zh
		end
	end
	return 0
end

local function MatchWord(word)
	local zh = mention["=" .. word] or mention[word:lower()]
	if not zh then
		local base = WithoutPossessive(word)
		if base then
			zh = mention["=" .. base] or mention[base:lower()]
		end
	end
	-- Numbers in mentionLength are not names.
	if type(zh) == "string" then
		return zh
	end
	return nil
end

-- Adds notes to a piece of plain chat text (no links or colour codes in it).
-- seen is shared by the pieces of one message, so that each name or slang
-- word is explained once per message.
function ns.AnnotateWords(text, seen, useNames, useSlang)
	local tokens = {}
	for first, word, after in text:gmatch("()(" .. WORD .. ")()") do
		local lead = #word:match("^'*")
		local trail = #word:match("'*$")
		if lead < #word then
			word = word:sub(lead + 1, #word - trail)
			tokens[#tokens + 1] = { word = word, lower = word:lower(), first = first + lead, last = after - 1 - trail }
		end
	end
	local out, position, i, changed = {}, 1, 1, false
	while i <= #tokens do
		local count, zh, key = 0, nil, nil
		-- A name of several words beats slang ("Rend Blackhand" over "rend"),
		-- and slang beats a name of one word.
		if useNames then
			count, zh = MatchPhrase(text, tokens, i)
			key = zh
		end
		if count == 0 and useSlang then
			local entry, chinese = ns.LookupSlang(tokens[i].word)
			if entry then
				count, zh, key = 1, chinese, entry
			end
		end
		if count == 0 and useNames then
			zh = MatchWord(tokens[i].word)
			if zh then
				count, key = 1, zh
			end
		end
		if count > 0 then
			local lastToken = tokens[i + count - 1]
			if not seen[key] then
				seen[key] = true
				out[#out + 1] = text:sub(position, lastToken.last) .. ns.NOTE_CODE .. "(" .. zh .. ")|r"
				position = lastToken.last + 1
				changed = true
			end
			i = i + count
		else
			i = i + 1
		end
	end
	if not changed then
		return text
	end
	out[#out + 1] = text:sub(position)
	return table.concat(out)
end
