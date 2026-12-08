-- Slang: abbreviations and chat shorthand (UBRS, LF2M, WTS, oom, ty ...)
-- get their meaning in Chinese after them, e.g. "UBRS(黑上)". The
-- glossary is glossary/slang.txt, turned into Data/Slang.lua.
local _, ns = ...

local entries = (ns.data and ns.data.slang) or {}

local byExactCase = {}  -- "IF" -> entry; only this exact spelling
local byWord = {}       -- "ubrs" -> entry; any case
local numbered = {}     -- { pattern = "^lf(%d+)m$", entry = entry }

-- How a form from the glossary is written for people: no "=", and a number
-- in place of "#".
function ns.SlangDisplay(form)
	form = form:gsub("^=", "")
	return (form:gsub("#", "1"))
end

local function PatternFor(form)
	local escaped = form:lower():gsub("[%^%$%(%)%%%.%[%]%*%+%-%?]", "%%%0")
	return "^" .. escaped:gsub("#", "(%%d+)") .. "$"
end

-- Lower-case names to match /wl queries against.
local function SearchNames(entry)
	local english, chinese = {}, {}
	for _, form in ipairs(entry.en) do
		english[#english + 1] = ns.SlangDisplay(form):lower()
	end
	if entry.full ~= "" then
		english[#english + 1] = entry.full:lower()
	end
	local shown = entry.zh:gsub("#", "1")
	chinese[#chinese + 1] = shown
	for part in shown:gmatch("[^/]+") do
		chinese[#chinese + 1] = part
	end
	for _, alias in ipairs(entry.alias) do
		chinese[#chinese + 1] = alias
		-- Chinese players' own shorthand is often in Latin letters (OT, TAQ).
		english[#english + 1] = alias:lower()
	end
	return english, chinese
end

for _, entry in ipairs(entries) do
	for _, form in ipairs(entry.en) do
		if form:sub(1, 1) == "=" then
			byExactCase[form:sub(2)] = entry
		elseif form:find("#", 1, true) then
			numbered[#numbered + 1] = { pattern = PatternFor(form), entry = entry }
		else
			byWord[form:lower()] = entry
		end
	end
	entry.searchEnglish, entry.searchChinese = SearchNames(entry)
end

-- Returns the entry for a single word and the Chinese to show for it, or nil.
function ns.LookupSlang(word)
	local entry = byExactCase[word] or byWord[word:lower()]
	if entry then
		return entry, entry.zh
	end
	local lower = word:lower()
	for _, item in ipairs(numbered) do
		local number = lower:match(item.pattern)
		if number then
			return item.entry, (item.entry.zh:gsub("#", number))
		end
	end
	return nil
end

-- Adds the Chinese after each slang word of a piece of plain chat text (no
-- links or colour codes in it). seen keeps one note per entry per message.
function ns.AnnotateSlang(text, seen)
	seen = seen or {}
	return (text:gsub("%w+", function(word)
		local entry, chinese = ns.LookupSlang(word)
		if entry and not seen[entry] then
			seen[entry] = true
			return word .. ns.NOTE_CODE .. "(" .. chinese .. ")|r"
		end
	end))
end
