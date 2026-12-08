-- /wl: look up names in both directions, Chinese -> English and English ->
-- Chinese, over slang, items, spells, NPCs and zones. Click an English name in the
-- result to put it in the chat box; shift-click an item or spell to put its
-- link.
local addonName, ns = ...

local data = ns.data or {}
local Split = ns.Split

local MAX_SHOWN = 12
local KIND_ORDER = { slang = 0, item = 1, spell = 2, npc = 3, zone = 4 }
local KIND_LABEL = { slang = "黑话", item = "物品", spell = "法术", npc = "NPC", zone = "地区" }

-- Returns every match, best first: exact names, then names that start with
-- the query, then names that contain it; shorter names first. A query with
-- no Chinese in it is matched against the English names, without regard to
-- case; any other query against the Chinese names.
function ns.Search(query)
	query = ns.Trim(query or "")
	local results = {}
	if query == "" then
		return results
	end
	local english = not query:find("[\128-\255]")
	local needle = english and query:lower() or query
	local seen = {}

	local function Consider(kind, id, entry)
		-- Quick test on the whole entry before splitting it.
		local hay = english and entry:lower() or entry
		if not hay:find(needle, 1, true) then
			return
		end
		local en, zh = Split(entry)
		if not en or not zh then
			return
		end
		local name = english and en:lower() or zh
		local at = name:find(needle, 1, true)
		if not at then
			return
		end
		-- The same pair of names under several IDs (spell ranks, re-made
		-- items) is listed once, under the lowest ID.
		local key = kind .. "\0" .. entry
		local earlier = seen[key]
		if earlier then
			if id < earlier.id then
				earlier.id = id
			end
			return
		end
		local rank = (name == needle and 0) or (at == 1 and 1) or 2
		local result = { kind = kind, id = id, en = en, zh = zh, rank = rank, length = #name }
		seen[key] = result
		results[#results + 1] = result
	end

	for id, entry in pairs(data.item or {}) do
		Consider("item", id, entry)
	end
	for id, entry in pairs(data.spell or {}) do
		Consider("spell", id, entry)
	end
	for id, entry in pairs(data.npc or {}) do
		Consider("npc", id, entry)
	end
	for index, entry in ipairs(data.zone or {}) do
		Consider("zone", index, entry)
	end

	-- Slang: the best of its names decides its place.
	for index, entry in ipairs(data.slang or {}) do
		local best
		for _, name in ipairs(english and entry.searchEnglish or entry.searchChinese or {}) do
			local at = name:find(needle, 1, true)
			if at then
				local rank = (name == needle and 0) or (at == 1 and 1) or 2
				if not best or rank < best.rank or (rank == best.rank and #name < best.length) then
					best = { rank = rank, length = #name }
				end
			end
		end
		if best then
			results[#results + 1] = {
				kind = "slang", id = index, rank = best.rank, length = best.length,
				en = ns.SlangDisplay(entry.en[1]), zh = (entry.zh:gsub("#", "1")), full = entry.full,
			}
		end
	end

	table.sort(results, function(a, b)
		if a.rank ~= b.rank then
			return a.rank < b.rank
		end
		if a.length ~= b.length then
			return a.length < b.length
		end
		if a.kind ~= b.kind then
			return KIND_ORDER[a.kind] < KIND_ORDER[b.kind]
		end
		return a.id < b.id
	end)
	return results
end

-- A clickable chat link that only this addon handles.
local function ResultLink(result)
	return ("%s|Haddon:%s:%s:%d|h[%s]|h|r"):format(ns.COLOR_CODE, addonName, result.kind, result.id, result.en)
end

function ns.FormatResult(result)
	local line = ("%s  %s / %s"):format(KIND_LABEL[result.kind] or result.kind, result.zh, ResultLink(result))
	if result.full and result.full ~= "" and result.full:lower() ~= result.en:lower() then
		line = line .. " " .. ns.NOTE_CODE .. result.full .. "|r"
	end
	return line
end

function ns.PrintSearch(query)
	local results = ns.Search(query)
	if #results == 0 then
		ns.Print(("没有找到 “%s”。/ No match."):format(query))
		return
	end
	if #results > MAX_SHOWN then
		ns.Print(("“%s” 找到 %d 条，显示前 %d 条。点英文名放进聊天框，Shift+点放链接："):format(query, #results, MAX_SHOWN))
	else
		ns.Print(("“%s” 找到 %d 条。点英文名放进聊天框，Shift+点放链接："):format(query, #results))
	end
	for i = 1, math.min(#results, MAX_SHOWN) do
		ns.Print(ns.FormatResult(results[i]))
	end
end

-- Puts text into the open chat box, or opens one with it.
local function InsertIntoChat(text)
	if ChatFrameUtil and ChatFrameUtil.InsertLink and ChatFrameUtil.InsertLink(text) then
		return
	end
	if ChatFrameUtil and ChatFrameUtil.OpenChat then
		ChatFrameUtil.OpenChat(text)
	end
end

local function GameLink(kind, id)
	if kind == "item" and C_Item and C_Item.GetItemInfo then
		local _, link = C_Item.GetItemInfo(id)
		if not link and C_Item.RequestLoadItemDataByID then
			C_Item.RequestLoadItemDataByID(id)
		end
		return link
	elseif kind == "spell" and C_Spell and C_Spell.GetSpellLink then
		return C_Spell.GetSpellLink(id)
	end
	return nil
end

-- Click on one of the links ResultLink makes.
local function OnLinkClicked(_, link)
	if type(link) ~= "string" then
		return
	end
	local setting, key = link:match("^addon:" .. addonName .. ":(%a+):(.+)$")
	if setting == "chat" then
		ns.OnChatScopeClicked(key)
		return
	elseif setting == "opt" then
		ns.OnOptionClicked(key)
		return
	end
	local kind, id = link:match("^addon:" .. addonName .. ":(%a+):(%d+)$")
	id = tonumber(id)
	if not kind or not id then
		return
	end
	local en
	if kind == "slang" then
		local entry = data.slang and data.slang[id]
		en = entry and ns.SlangDisplay(entry.en[1])
	elseif kind == "zone" then
		en = Split(data.zone and data.zone[id])
	elseif data[kind] then
		en = Split(data[kind][id])
	end
	if not en then
		return
	end
	if IsShiftKeyDown and IsShiftKeyDown() and (kind == "item" or kind == "spell") then
		local gameLink = GameLink(kind, id)
		if gameLink then
			InsertIntoChat(gameLink)
		else
			ns.Print("游戏还没载入这件物品的信息，请再点一次。/ Item not loaded yet; click again.")
		end
		return
	end
	InsertIntoChat(en)
end

ns.OnLinkClicked = OnLinkClicked

-- Settings: /wl opt <name> on|off
-- label: in chat; short and tip: in the settings panel (Options.lua).
local OPTIONS = {
	{ key = "tooltip", label = "鼠标提示里显示英文名（物品、法术、NPC）",
		short = "鼠标提示（物品、法术、NPC）",
		tip = "鼠标指着物品、法术、NPC 时，中文名下面多一行英文名。" },
	{ key = "loot", label = "拾取窗口、Roll 点框显示英文名",
		short = "拾取窗口、Roll 点框",
		tip = "拾取窗口和需求/贪婪框里，中文名下面直接显示英文名，不用悬停。" },
	{ key = "outgoing", label = "发出的物品/法术链接换成英文",
		short = "发出的物品、法术链接换成英文",
		tip = "Shift+点击发到聊天里的物品、法术链接，队友看到的是英文名。" },
	{ key = "incoming", label = "聊天里的链接后面加另一种语言",
		short = "链接后面加另一种语言",
		tip = "英文链接后面加灰色的中文名，中文链接（比如拾取消息）后面加英文名。" },
	{ key = "names", label = "聊天里的英文 NPC 名、地名后面加中文",
		short = "英文 NPC 名、地名后面加中文",
		tip = "比如 anyone seen Hogger? 显示成 anyone seen Hogger(霍格)?" },
	{ key = "slang", label = "聊天里的黑话、缩写后面加中文",
		short = "黑话、缩写后面加中文",
		tip = "比如 LF1M UBRS 显示成 LF1M(缺1人) UBRS(黑上)。" },
}
ns.OPTIONS = OPTIONS

local function Changed()
	if ns.RefreshOptions then
		ns.RefreshOptions()
	end
end

-- A clickable [开]/[关] that switches the option.
local function SwitchLink(key, on)
	return ("%s|Haddon:%s:opt:%s|h[%s]|h|r"):format(on and "|cff40ff40" or "|cffff4040", addonName, key,
		on and "开" or "关")
end

local function OptionsStatus()
	for _, option in ipairs(OPTIONS) do
		ns.Print(("  %s %s  (/wl opt %s)"):format(SwitchLink(option.key, ns.db[option.key]), option.label, option.key))
	end
end

local function FindOption(key)
	for _, option in ipairs(OPTIONS) do
		if option.key == key then
			return option
		end
	end
	return nil
end

local function SetOption(key, value)
	local option = FindOption(key)
	if not option then
		return false
	end
	local on = ns.ParseSwitch(value)
	if on == nil then
		on = not ns.db[key]
	end
	ns.db[key] = on
	Changed()
	ns.Print(("%s：%s"):format(option.label, on and "开 on" or "关 off"))
	return true
end

-- A click on [开]/[关] in the list switches that option and shows the list again.
function ns.OnOptionClicked(key)
	if FindOption(key) then
		ns.db[key] = not ns.db[key]
		Changed()
		ns.Print("开关（点 [开]/[关] 切换）：")
		OptionsStatus()
	end
end

local function Help()
	ns.Print(("中英对照，数据来自游戏版本 %s。用法："):format(data.build or "?"))
	ns.Print("  /wl            打开设置面板（也在 Esc → 选项 → 插件里，或点小地图旁的插件按钮）")
	ns.Print("  /wl 雷霆之怒   查英文名（也可以输入英文查中文）")
	ns.Print("  /wl ubrs、/wl 黑上   查黑话缩写")
	ns.Print("  /wl chat       选哪些聊天加注释（比如只要私聊和小队，不要交易频道）")
	ns.Print("  /wl opt        查看开关；/wl opt loot off 关掉一项。下面点 [开]/[关] 也能切换：")
	OptionsStatus()
end

function ns.SlashCommand(message)
	message = ns.Trim(message or "")
	if message == "" and ns.OpenOptions and ns.OpenOptions() then
		return
	end
	if message == "" or message == "help" or message == "?" then
		Help()
		return
	end
	local command, rest = message:match("^(%S+)%s*(.-)$")
	if command == "opt" then
		local key, value = rest:match("^(%S+)%s*(%S*)$")
		if not key then
			OptionsStatus()
		elseif not SetOption(key, value) then
			ns.Print("没有这个开关：" .. key)
			OptionsStatus()
		end
		return
	elseif command == "chat" then
		ns.ChatScopeCommand(rest)
		return
	end
	ns.PrintSearch(message)
end

SLASH_WILDLINGUIST1 = "/wl"
SLASH_WILDLINGUIST2 = "/wildlinguist"
SlashCmdList.WILDLINGUIST = ns.SlashCommand

ns.OnLogin(function()
	if EventRegistry and EventRegistry.RegisterCallback then
		EventRegistry:RegisterCallback("SetItemRef", OnLinkClicked, ns)
	end
end)
