-- Unit tests for the WildLinguist addon, outside the game.
-- Run from the repository root:  lua5.1 tests/run.lua
-- The game API is replaced by small stand-ins (tests/wow_stubs.lua); the
-- addon files are loaded in the order of the .toc, with the real data.

package.path = "tests/?.lua;" .. package.path
local wow = require("wow_stubs")

local ADDON_DIR = "addon/WildLinguist/"
local ns = {}

local function LoadAddon()
	local toc = assert(io.open(ADDON_DIR .. "WildLinguist.toc"))
	for line in toc:lines() do
		line = line:gsub("\r$", "")
		if line ~= "" and not line:find("^#") then
			local path = ADDON_DIR .. line:gsub("\\", "/")
			local chunk = assert(loadfile(path))
			chunk("WildLinguist", ns)
		end
	end
	toc:close()
end

LoadAddon()
wow.Fire("PLAYER_LOGIN")

-- Test runner ---------------------------------------------------------------

local passed, failed = 0, 0

local function Test(name, fn)
	wow.ResetCapture()
	local ok, err = pcall(fn)
	if ok then
		passed = passed + 1
	else
		failed = failed + 1
		print("FAIL  " .. name .. "\n      " .. tostring(err))
	end
end

local function Eq(actual, expected, what)
	if actual ~= expected then
		error(("%s\n      expected: %s\n      actual:   %s"):format(what or "value", tostring(expected), tostring(actual)), 2)
	end
end

local function Has(text, part, what)
	if type(text) ~= "string" or not text:find(part, 1, true) then
		error(("%s: %q not found in %q"):format(what or "text", part, tostring(text)), 2)
	end
end

local function ItemLink(id, name, quality)
	return ("|cnIQ%d:|Hitem:%d::::::::60:::::|h[%s]|h|r"):format(quality or 1, id, name)
end

local function SpellLink(id, name)
	return ("|cff71d5ff|Hspell:%d:0|h[%s]|h|r"):format(id, name)
end

-- Data ----------------------------------------------------------------------

Test("data is loaded with names in both languages", function()
	Eq(ns.data.build ~= nil, true, "build")
	local en, zh = ns.GetNames("item", 19019)
	Eq(en, "Thunderfury, Blessed Blade of the Windseeker", "item en")
	Eq(zh, "雷霆之怒，逐风者的祝福之剑", "item zh")
	en, zh = ns.GetNames("spell", 133)
	Eq(en, "Fireball", "spell en")
	Eq(zh, "火球术", "spell zh")
	en, zh = ns.GetNames("npc", 448)
	Eq(en, "Hogger", "npc en")
	Eq(zh, "霍格", "npc zh")
	Eq(ns.GetNames("item", 99999999), nil, "unknown id")
	Eq(ns.GetNames("zone", 1), nil, "zones are not looked up by id")
end)

-- Outgoing links ------------------------------------------------------------

Test("a Chinese item link is sent in English", function()
	local text = "要 " .. ItemLink(19019, "雷霆之怒，逐风者的祝福之剑", 5) .. " 吗"
	Eq(ns.ConvertOutgoing(text), "要 " .. ItemLink(19019, "Thunderfury, Blessed Blade of the Windseeker", 5) .. " 吗")
end)

Test("spell links and several links in one message are converted", function()
	local text = SpellLink(133, "火球术") .. " and " .. ItemLink(2589, "亚麻布")
	Eq(ns.ConvertOutgoing(text), SpellLink(133, "Fireball") .. " and " .. ItemLink(2589, "Linen Cloth"))
end)

Test("random items and items missing from Forever's data", function()
	local zh, en = "野熊之公正护腰", "Righteous Waistguard of the Bear"
	Eq(ns.GetNames("item", 10067), "Righteous Waistguard", "base name")
	Eq(ns.ConvertOutgoing(ItemLink(10067, zh)), ItemLink(10067, en), "sent")
	Eq(ns.ConvertOutgoing(ItemLink(10067, "公正护腰")), ItemLink(10067, "Righteous Waistguard"), "sent without ending")
	Eq(ns.OtherLanguageName("item", 10067, zh), en, "Chinese link")
	Eq(ns.OtherLanguageName("item", 10067, en), zh, "English link")
	local tooltip = wow.Tooltip({ type = Enum.TooltipDataType.Item, id = 10067, lines = { { leftText = zh } } })
	tooltip:AddLine(zh)
	wow.RunLinePostCalls(Enum.TooltipDataLineType.ItemName, tooltip)
	Eq(tooltip.lines[2], en, "tooltip")
	local row = wow.LootRow(1, wow.FontString(150, 30, "TOP", 13))
	wow.lootLinks[1] = ItemLink(10067, zh)
	wow.InitLootRow(row)
	Eq(row.fontStrings[1].text, en, "loot")
	wow.lootLinks[1] = nil
	local odd = ItemLink(10067, "野熊之别的")
	Eq(ns.ConvertOutgoing(odd), odd, "another name")
end)

Test("a spell's rank is sent in English", function()
	for _, rank in ipairs({ "（等级 3）", "(等级 3)", " (等级3)", "（等级\194\1603）" }) do
		Eq(ns.ConvertOutgoing(SpellLink(133, "火球术" .. rank)), SpellLink(133, "Fireball (Rank 3)"), "in the link")
		Eq(ns.ConvertOutgoing(SpellLink(133, "火球术") .. rank .. " ok"), SpellLink(133, "Fireball") .. " (Rank 3) ok", "after it")
	end
	Eq(ns.ConvertOutgoing(SpellLink(133, "火球术 等级 12")), SpellLink(133, "Fireball Rank 12"), "no brackets")
	Eq(ns.ConvertOutgoing(SpellLink(133, "火球术") .. " 要等级 3"), SpellLink(133, "Fireball") .. " 要等级 3", "elsewhere")
	Eq(ns.ConvertOutgoing(ItemLink(2589, "亚麻布") .. " 等级 3"), ItemLink(2589, "Linen Cloth") .. " 等级 3", "items")
end)

Test("English, unknown and non-item links are left alone", function()
	local english = ItemLink(6948, "Hearthstone")
	Eq(ns.ConvertOutgoing(english), english, "english link")
	local unknown = ItemLink(99999999, "神秘物品")
	Eq(ns.ConvertOutgoing(unknown), unknown, "unknown id")
	local player = "|Hplayer:Bob-Realm|h[Bob]|h hi"
	Eq(ns.ConvertOutgoing(player), player, "player link")
	Eq(ns.ConvertOutgoing("no links at all"), "no links at all", "plain text")
end)

Test("a link whose text differs from the data is left alone", function()
	local odd = ItemLink(19019, "别的名字")
	Eq(ns.ConvertOutgoing(odd), odd)
end)

Test("the client's own name counts when the data is older", function()
	wow.clientItemNames[19019] = "雷霆之怒（新）"
	local text = ItemLink(19019, "雷霆之怒（新）")
	Eq(ns.ConvertOutgoing(text), ItemLink(19019, "Thunderfury, Blessed Blade of the Windseeker"))
	wow.clientItemNames[19019] = nil
end)

Test("an icon after the name in the link text is kept", function()
	local icon = " |A:Professions-ChatIcon-Quality-Tier3:17:15::1|a"
	local text = ItemLink(2589, "亚麻布" .. icon)
	Eq(ns.ConvertOutgoing(text), ItemLink(2589, "Linen Cloth" .. icon))
end)

Test("a message too long in English is sent unchanged", function()
	local text = string.rep("啊", 70) .. ItemLink(19019, "雷霆之怒，逐风者的祝福之剑")
	local out, tooLong = ns.ConvertOutgoing(text)
	Eq(out, text, "text")
	Eq(tooLong, true, "flag")
end)

Test("the pre-send event rewrites the chat box text", function()
	local box = wow.EditBox(SpellLink(116, "寒冰箭") .. " 打它")
	wow.TriggerEvent("ChatFrame.OnEditBoxPreSendText", box)
	Eq(box:GetText(), SpellLink(116, "Frostbolt") .. " 打它")
end)

Test("the pre-send event does nothing when switched off or text is secret", function()
	ns.db.outgoing = false
	local box = wow.EditBox(SpellLink(116, "寒冰箭"))
	wow.TriggerEvent("ChatFrame.OnEditBoxPreSendText", box)
	Eq(box:GetText(), SpellLink(116, "寒冰箭"), "switched off")
	ns.db.outgoing = true
	local secret = wow.EditBox(SpellLink(116, "寒冰箭"))
	wow.secret[secret:GetText()] = true
	wow.TriggerEvent("ChatFrame.OnEditBoxPreSendText", secret)
	Eq(secret.setTextCalls, 0, "secret text untouched")
	wow.secret = {}
end)

-- Incoming links ------------------------------------------------------------

Test("an English link in chat gets the Chinese name after it", function()
	local message = "need " .. ItemLink(19019, "Thunderfury, Blessed Blade of the Windseeker") .. "?"
	Eq(ns.AnnotateIncoming(message),
		"need " .. ItemLink(19019, "Thunderfury, Blessed Blade of the Windseeker")
		.. "|cff9d9d9d(雷霆之怒，逐风者的祝福之剑)|r?")
end)

Test("a Chinese link in chat gets the English name after it", function()
	local message = "你获得了物品：" .. ItemLink(2589, "亚麻布") .. "x2。"
	Eq(ns.AnnotateIncoming(message), "你获得了物品：" .. ItemLink(2589, "亚麻布") .. "|cff9d9d9d(Linen Cloth)|r" .. "x2。")
end)

Test("messages without known links or slang are returned as they are", function()
	local plain = "anyone want to go there tonight"
	Eq(ns.AnnotateIncoming(plain), plain, "plain")
	local unknown = ItemLink(99999999, "Mystery")
	Eq(ns.AnnotateIncoming(unknown), unknown, "unknown")
	ns.db.slang = false
	Eq(ns.AnnotateIncoming("LFM UBRS"), "LFM UBRS", "slang switched off")
	ns.db.slang = true
end)

Test("the chat filter returns the annotated message with the other arguments", function()
	local filter = wow.chatFilters.CHAT_MSG_PARTY
	Eq(type(filter), "function", "filter registered")
	local message = SpellLink(133, "Fireball")
	local discard, newMessage, author = filter({}, "CHAT_MSG_PARTY", message, "Bob-Realm")
	Eq(discard, false, "discard")
	Has(newMessage, "(火球术)", "annotated")
	Eq(author, "Bob-Realm", "author kept")
	local same = { filter({}, "CHAT_MSG_PARTY", "hello", "Bob") }
	Eq(#same, 1, "unchanged message returns only false")
	ns.db.incoming = false
	Eq(select(2, filter({}, "CHAT_MSG_PARTY", message, "Bob")), nil, "switched off")
	ns.db.incoming = true
end)

-- Slang ---------------------------------------------------------------------

local function Note(text)
	return "|cff9d9d9d(" .. text .. ")|r"
end

Test("the glossary file and the addon's slang data agree", function()
	local ok = os.execute("python3 tools/build_glossary.py --check > /dev/null")
	Eq(ok == 0 or ok == true, true, "run python3 tools/build_glossary.py")
end)

Test("the companion's name table matches the addon's data", function()
	local ok = os.execute("python3 tools/build_companion_data.py --check > /dev/null")
	Eq(ok == 0 or ok == true, true, "run python3 tools/build_companion_data.py")
end)

Test("slang words get their Chinese meaning after them", function()
	Eq(ns.AnnotateIncoming("LF2M UBRS need heals, pst"),
		"LF2M" .. Note("缺2人") .. " UBRS" .. Note("黑上") .. " need heals" .. Note("治疗") .. ", pst" .. Note("私聊我"))
end)

Test("slang matching ignores case, except for words marked exact", function()
	Eq(ns.AnnotateIncoming("wts ony bag"), "wts" .. Note("出售") .. " ony" .. Note("黑龙") .. " bag")
	Eq(ns.AnnotateIncoming("meet at IF"), "meet at IF" .. Note("铁炉堡"), "IF is Ironforge")
	Eq(ns.AnnotateIncoming("what if we wait"), "what if we wait", "if is just if")
	Eq(ns.AnnotateIncoming("ah ok"), "ah ok", "ah is not the auction house")
end)

Test("a slang word is explained once per message", function()
	Eq(ns.AnnotateIncoming("ty ty ty"), "ty" .. Note("谢谢") .. " ty ty")
end)

Test("slang inside links, colours and words is left alone", function()
	local link = ItemLink(19019, "Thunderfury, Blessed Blade of the Windseeker")
	local out = ns.AnnotateIncoming("WTS " .. link)
	Eq(out, "WTS" .. Note("出售") .. " " .. link .. Note("雷霆之怒，逐风者的祝福之剑"), "link and slang")
	Eq(ns.AnnotateIncoming("|cffff0000inc|r"), "|cffff0000inc" .. Note("来了") .. "|r", "inside a colour")
	Eq(ns.AnnotateIncoming("ubrsrun lfmore"), "ubrsrun lfmore", "parts of words")
end)

Test("slang next to Chinese text is found", function()
	Eq(ns.AnnotateIncoming("UBRS来个T"), "UBRS" .. Note("黑上") .. "来个T")
end)

Test("/wl finds slang both ways and a click puts the abbreviation in chat", function()
	local results = ns.Search("黑上")
	Eq(results[1].kind, "slang", "kind")
	Eq(results[1].en, "UBRS", "english")
	results = ns.Search("ubrs")
	Eq(results[1].zh, "黑上", "chinese")
	Eq(ns.Search("出售")[1].en, "WTS", "reply help")
	Eq(ns.Search("lf1m")[1].zh, "缺1人", "numbered form")
	SlashCmdList.WILDLINGUIST("黑上")
	Has(wow.printed[2], "黑话  黑上 / ", "line")
	Has(wow.printed[2], "Upper Blackrock Spire", "full name")
	local id = results[1].id
	wow.TriggerEvent("SetItemRef", "addon:WildLinguist:slang:" .. id, "[UBRS]", "LeftButton")
	Eq(wow.chatInserted[1], "UBRS", "inserted")
end)

-- NPC and place names in chat ------------------------------------------------

Test("English NPC names in chat get the Chinese name", function()
	Eq(ns.AnnotateIncoming("anyone seen Hogger?"), "anyone seen Hogger" .. Note("霍格") .. "?")
	Eq(ns.AnnotateIncoming("kill Cairne Bloodhoof"), "kill Cairne Bloodhoof" .. Note("凯恩·血蹄"), "two words")
	Eq(ns.AnnotateIncoming("kill cairne bloodhoof"), "kill cairne bloodhoof" .. Note("凯恩·血蹄"), "any case")
end)

Test("shortened names, titles left out and possessives are found", function()
	Eq(ns.AnnotateIncoming("Rend Blackhand first"), "Rend Blackhand" .. Note("大酋长雷德·黑手") .. " first",
		"title left out; the name beats the slang word rend")
	Eq(ns.AnnotateIncoming("drakkisath down"), "drakkisath" .. Note("达基萨斯将军") .. " down", "boss, any case")
	Eq(ns.AnnotateIncoming("VanCleef drops it"), "VanCleef" .. Note("艾德温·范克里夫") .. " drops it", "family name")
	Eq(ns.AnnotateIncoming("Mankrik's wife"), "Mankrik's" .. Note("曼科里克") .. " wife", "possessive")
end)

Test("one-word NPC names must be written as the game writes them", function()
	Eq(ns.AnnotateIncoming("anyone seen hogger"), "anyone seen hogger", "lower case")
	Eq(ns.AnnotateIncoming("Mine is better"), "Mine is better", "common words are never names")
end)

Test("place names are found, with City and The left out", function()
	Eq(ns.AnnotateIncoming("in stormwind now"), "in stormwind" .. Note("暴风城") .. " now")
	Eq(ns.AnnotateIncoming("going to tanaris"), "going to tanaris" .. Note("塔纳利斯"))
	Eq(ns.AnnotateIncoming("lost in the barrens"), "lost in the barrens" .. Note("贫瘠之地"))
end)

Test("a name is explained once per message, and only when its words are together", function()
	Eq(ns.AnnotateIncoming("VanCleef, Edwin VanCleef"), "VanCleef" .. Note("艾德温·范克里夫") .. ", Edwin VanCleef")
	Eq(ns.AnnotateIncoming("Cairne, Bloodhoof"), "Cairne, Bloodhoof", "comma between")
end)

Test("names in chat can be switched off", function()
	ns.db.names = false
	Eq(ns.AnnotateIncoming("anyone seen Hogger?"), "anyone seen Hogger?")
	ns.db.names = true
end)

Test("/wl finds NPCs both ways", function()
	local results = ns.Search("霍格")
	Eq(results[1].kind, "npc", "kind")
	Eq(results[1].en, "Hogger", "english")
	Eq(ns.Search("hogger")[1].zh, "霍格", "chinese")
end)

-- Where in chat notes are added ---------------------------------------------

-- The chat filter's arguments after the message: author, language, channel
-- name, target, flags, zone channel ID, channel number, channel base name.
local function ChannelArgs(number, name, zoneChannelID)
	return "Bob-Realm", "", number .. ". " .. name, "", "", zoneChannelID, number, name
end

local function Annotated(event, message, ...)
	local filter = wow.chatFilters[event]
	assert(filter, "no filter for " .. event)
	return select(2, filter({}, event, message, ...)) ~= nil
end

local function PrintedLine(part)
	for _, line in ipairs(wow.printed) do
		if line:find(part, 1, true) then
			return line
		end
	end
	error(("%q not printed"):format(part), 2)
end

local CHANNELS = { { 1, "综合", 1 }, { 2, "交易", 2 }, { 5, "World", 0 } }

Test("/wl chat lists kinds of chat and the channels joined, all on at first", function()
	wow.channels = CHANNELS
	SlashCmdList.WILDLINGUIST("chat")
	Has(PrintedLine("私聊"), "|Haddon:WildLinguist:chat:whisper|h[开]|h", "whispers")
	Has(PrintedLine("频道 2. 交易"), "|Haddon:WildLinguist:chat:zone:2|h[开]|h", "trade")
	Has(PrintedLine("频道 5. World"), "|Haddon:WildLinguist:chat:custom:world|h[开]|h", "custom channel")
	for _, event in ipairs(ns.CHAT_EVENTS) do
		Eq(type(wow.chatFilters[event]), "function", event)
	end
end)

Test("a channel switched off by number gets no notes, wherever it is", function()
	wow.channels = CHANNELS
	SlashCmdList.WILDLINGUIST("chat 2 off")
	Eq(ns.db.chat["zone:2"], false, "saved")
	Has(wow.printed[1], "交易", "confirmed")
	Eq(Annotated("CHAT_MSG_CHANNEL", "LFM UBRS", ChannelArgs(2, "交易 - 奥格瑞玛", 2)), false, "trade")
	Eq(Annotated("CHAT_MSG_CHANNEL", "LFM UBRS", ChannelArgs(2, "交易 - 暴风城", 2)), false, "trade in another city")
	Eq(Annotated("CHAT_MSG_CHANNEL", "LFM UBRS", ChannelArgs(1, "综合 - 杜隆塔尔", 1)), true, "general")
	Eq(Annotated("CHAT_MSG_PARTY", "LFM UBRS", "Bob"), true, "party")
	SlashCmdList.WILDLINGUIST("chat 交易 on")
	Eq(ns.db.chat["zone:2"], nil, "back to the default")
	Eq(Annotated("CHAT_MSG_CHANNEL", "LFM UBRS", ChannelArgs(2, "交易 - 奥格瑞玛", 2)), true, "trade again")
	ns.db.chat = {}
end)

Test("custom channels go by name, in any case", function()
	wow.channels = CHANNELS
	SlashCmdList.WILDLINGUIST("chat world 关")
	Eq(ns.db.chat["custom:world"], false, "saved")
	Eq(Annotated("CHAT_MSG_CHANNEL", "LFM UBRS", ChannelArgs(5, "World", 0)), false, "world")
	Eq(Annotated("CHAT_MSG_CHANNEL", "LFM UBRS", ChannelArgs(6, "LFGWorld", 0)), true, "another custom channel")
	ns.db.chat = {}
end)

Test("kinds of chat switch by English or Chinese name", function()
	SlashCmdList.WILDLINGUIST("chat 公会 off")
	Eq(Annotated("CHAT_MSG_GUILD", "LFM UBRS", "Bob"), false, "guild")
	Eq(Annotated("CHAT_MSG_OFFICER", "LFM UBRS", "Bob"), false, "officer")
	Eq(Annotated("CHAT_MSG_WHISPER", "LFM UBRS", "Bob"), true, "whisper")
	SlashCmdList.WILDLINGUIST("chat say off")
	Eq(Annotated("CHAT_MSG_YELL", "LFM UBRS", "Bob"), false, "yell")
	SlashCmdList.WILDLINGUIST("chat guild")
	Eq(Annotated("CHAT_MSG_GUILD", "LFM UBRS", "Bob"), true, "toggled back")
	ns.db.chat = {}
end)

Test("a click on [开]/[关] switches and shows the list again", function()
	wow.channels = CHANNELS
	wow.TriggerEvent("SetItemRef", "addon:WildLinguist:chat:zone:2", "[开]", "LeftButton")
	Eq(ns.db.chat["zone:2"], false, "off")
	Has(PrintedLine("频道 2. 交易"), "[关]", "list shows it off")
	wow.ResetCapture()
	wow.TriggerEvent("SetItemRef", "addon:WildLinguist:chat:zone:2", "[关]", "LeftButton")
	Has(PrintedLine("频道 2. 交易"), "[开]", "and on again")
	Eq(#wow.chatInserted, 0, "nothing put in the chat box")
	ns.db.chat = {}
end)

Test("a channel switched off stays listed after leaving it", function()
	wow.channels = CHANNELS
	SlashCmdList.WILDLINGUIST("chat 2 off")
	wow.channels = { { 1, "综合", 1 } }
	wow.ResetCapture()
	SlashCmdList.WILDLINGUIST("chat")
	Has(PrintedLine("交易（现在不在这个频道）"), "[关]", "listed")
	SlashCmdList.WILDLINGUIST("chat 交易 on")
	Eq(ns.db.chat["zone:2"], nil, "switched by name while away")
	ns.db.chat = {}
end)

Test("all off, then only what is wanted back on", function()
	wow.channels = CHANNELS
	SlashCmdList.WILDLINGUIST("chat all off")
	SlashCmdList.WILDLINGUIST("chat whisper on")
	Eq(Annotated("CHAT_MSG_WHISPER", "LFM UBRS", "Bob"), true, "whisper")
	Eq(Annotated("CHAT_MSG_PARTY", "LFM UBRS", "Bob"), false, "party")
	Eq(Annotated("CHAT_MSG_CHANNEL", "LFM UBRS", ChannelArgs(7, "NewChannel", 0)), false, "a channel joined later")
	SlashCmdList.WILDLINGUIST("chat all on")
	Eq(Annotated("CHAT_MSG_PARTY", "LFM UBRS", "Bob"), true, "all on again")
	Eq(next(ns.db.chat), nil, "nothing stored")
end)

Test("an unknown name changes nothing", function()
	wow.channels = CHANNELS
	SlashCmdList.WILDLINGUIST("chat nosuchchannel off")
	Has(wow.printed[1], "找不到", "told")
	Eq(next(ns.db.chat), nil, "nothing stored")
	SlashCmdList.WILDLINGUIST("chat all")
	Eq(next(ns.db.chat), nil, "all needs on or off")
end)

Test("the scope is kept in the saved settings", function()
	Eq(type(WildLinguistDB.chat), "table", "saved table")
	Eq(ns.db.chat, WildLinguistDB.chat, "same table")
end)

-- Tooltips ------------------------------------------------------------------

Test("item tooltips get the English name right after the name line", function()
	local tooltip = wow.Tooltip({ type = Enum.TooltipDataType.Item, id = 19019 })
	tooltip:AddLine("雷霆之怒，逐风者的祝福之剑")
	wow.RunLinePostCalls(Enum.TooltipDataLineType.ItemName, tooltip)
	tooltip:AddLine("拾取后绑定")
	wow.RunTooltipPostCalls(Enum.TooltipDataType.Item, tooltip)
	Eq(tooltip.lines[2], "Thunderfury, Blessed Blade of the Windseeker", "line 2")
	Eq(#tooltip.lines, 3, "added once")
end)

Test("a rebuilt tooltip gets the English line again", function()
	local tooltip = wow.Tooltip({ type = Enum.TooltipDataType.Item, id = 2589 })
	for _ = 1, 2 do
		tooltip.lines = {}
		tooltip:AddLine("亚麻布")
		wow.RunLinePostCalls(Enum.TooltipDataLineType.ItemName, tooltip)
		wow.RunTooltipPostCalls(Enum.TooltipDataType.Item, tooltip)
		Eq(tooltip.lines[2], "Linen Cloth", "rebuild")
		Eq(#tooltip.lines, 2, "once per build")
	end
end)

Test("spell tooltips without a name line get the English name at the end", function()
	local tooltip = wow.Tooltip({ type = Enum.TooltipDataType.Spell, id = 133 })
	tooltip:AddLine("火球术")
	wow.RunTooltipPostCalls(Enum.TooltipDataType.Spell, tooltip)
	Eq(tooltip.lines[2], "Fireball")
end)

Test("NPC tooltips get the English name under the Chinese one", function()
	local tooltip = wow.Tooltip({ type = Enum.TooltipDataType.Unit, guid = "Creature-0-1465-0-2105-448-000043F59F" })
	tooltip:AddLine("霍格")
	wow.RunLinePostCalls(Enum.TooltipDataLineType.UnitName, tooltip)
	tooltip:AddLine("等级 11 精英")
	wow.RunTooltipPostCalls(Enum.TooltipDataType.Unit, tooltip)
	Eq(tooltip.lines[2], "Hogger", "line 2")
	Eq(#tooltip.lines, 3, "added once")
end)

Test("player and secret unit tooltips are left alone", function()
	local player = wow.Tooltip({ type = Enum.TooltipDataType.Unit, guid = "Player-1234-0ABCDEF0" })
	player:AddLine("某人")
	wow.RunLinePostCalls(Enum.TooltipDataLineType.UnitName, player)
	wow.RunTooltipPostCalls(Enum.TooltipDataType.Unit, player)
	Eq(#player.lines, 1, "player")
	local guid = "Creature-0-1465-0-2105-448-000043F59F"
	wow.secret[guid] = true
	local secret = wow.Tooltip({ type = Enum.TooltipDataType.Unit, guid = guid })
	secret:AddLine("霍格")
	wow.RunLinePostCalls(Enum.TooltipDataLineType.UnitName, secret)
	wow.RunTooltipPostCalls(Enum.TooltipDataType.Unit, secret)
	Eq(#secret.lines, 1, "secret guid")
	wow.secret = {}
end)

Test("tooltips are left alone when switched off", function()
	ns.db.tooltip = false
	local tooltip = wow.Tooltip({ type = Enum.TooltipDataType.Item, id = 19019 })
	tooltip:AddLine("x")
	wow.RunLinePostCalls(Enum.TooltipDataLineType.ItemName, tooltip)
	wow.RunTooltipPostCalls(Enum.TooltipDataType.Item, tooltip)
	Eq(#tooltip.lines, 1)
	ns.db.tooltip = true
end)

-- Loot ----------------------------------------------------------------------

Test("roll frames show the English name under the Chinese one", function()
	local frame = wow.Frame()
	frame.Name = wow.FontString(125, 30, "MIDDLE", 13)
	frame.rollID = 7
	wow.rollLinks[7] = ItemLink(19019, "雷霆之怒，逐风者的祝福之剑", 5)
	wow.CallHooks("GroupLootFrame_SetupItemDisplay", frame)
	local label = frame.fontStrings[1]
	Eq(label.text, "Thunderfury, Blessed Blade of the Windseeker", "text")
	Eq(label.shown, true, "shown")
	-- 30 high, 13 of text in the middle: text ends 21.5 down; label 1 below it.
	Eq(label.point[5], -22.5, "y offset")
end)

Test("loot rows show the English name and hide it for money", function()
	local row = wow.LootRow(1, wow.FontString(150, 30, "TOP", 13))
	wow.lootLinks[1] = ItemLink(2589, "亚麻布")
	wow.InitLootRow(row)
	local label = row.fontStrings[1]
	Eq(label.text, "Linen Cloth", "text")
	Eq(label.point[5], -14, "y offset")
	wow.lootLinks[1] = nil
	wow.InitLootRow(row)
	Eq(label.shown, false, "hidden for money")
end)

-- Lookup --------------------------------------------------------------------

Test("Chinese search finds the English name, exact match first", function()
	local results = ns.Search("炉石")
	Eq(results[1].zh, "炉石", "exact first")
	Eq(results[1].en, "Hearthstone", "english")
	Eq(results[1].kind, "item", "items before spells")
end)

Test("English search ignores case and finds zones", function()
	local results = ns.Search("stranglethorn vale")
	Eq(results[1].kind, "slang", "the abbreviation first")
	Eq(results[1].en, "STV", "abbreviation")
	Eq(results[2].kind, "zone", "then the zone")
	Eq(results[2].zh, "荆棘谷", "chinese")
end)

Test("identical spell names are listed once", function()
	local count = 0
	for _, result in ipairs(ns.Search("Fireball")) do
		if result.kind == "spell" and result.en == "Fireball" then
			count = count + 1
		end
	end
	Eq(count, 1)
end)

Test("/wl prints clickable results, and a click puts the English in chat", function()
	SlashCmdList.WILDLINGUIST("雷霆之怒，逐风者")
	Has(wow.printed[1], "雷霆之怒", "header")
	Has(wow.printed[2], "|Haddon:WildLinguist:item:19019|h[Thunderfury, Blessed Blade of the Windseeker]|h", "link")
	wow.TriggerEvent("SetItemRef", "addon:WildLinguist:item:19019", "[x]", "LeftButton")
	Eq(wow.chatInserted[1], "Thunderfury, Blessed Blade of the Windseeker", "inserted")
end)

Test("shift-click puts the game's item link in chat", function()
	wow.shift = true
	wow.TriggerEvent("SetItemRef", "addon:WildLinguist:item:19019", "[x]", "LeftButton")
	Has(wow.chatInserted[1], "|Hitem:19019", "game link")
	wow.shift = false
end)

Test("a click on [开]/[关] in /wl opt switches the option", function()
	SlashCmdList.WILDLINGUIST("opt")
	Has(PrintedLine("黑话"), "|Haddon:WildLinguist:opt:slang|h[开]|h", "clickable")
	wow.ResetCapture()
	wow.TriggerEvent("SetItemRef", "addon:WildLinguist:opt:slang", "[开]", "LeftButton")
	Eq(ns.db.slang, false, "off")
	Has(PrintedLine("黑话"), "[关]", "list shows it off")
	wow.TriggerEvent("SetItemRef", "addon:WildLinguist:opt:slang", "[关]", "LeftButton")
	Eq(ns.db.slang, true, "on again")
	Eq(#wow.chatInserted, 0, "nothing put in the chat box")
end)

Test("/wl opt switches settings", function()
	SlashCmdList.WILDLINGUIST("opt slang off")
	Eq(ns.db.slang, false, "slang off")
	SlashCmdList.WILDLINGUIST("opt slang on")
	Eq(ns.db.slang, true, "slang on")
	SlashCmdList.WILDLINGUIST("opt loot off")
	Eq(ns.db.loot, false, "off")
	SlashCmdList.WILDLINGUIST("opt loot")
	Eq(ns.db.loot, true, "toggled back")
	Eq(WildLinguistDB, ns.db, "saved variable")
end)

-- Settings panel ---------------------------------------------------------------

local panel = ns.optionsPanel

local function OpenPanel()
	panel:Hide()
	SlashCmdList.WILDLINGUIST("")
end

local function Control(label, frameType)
	for _, child in ipairs(panel.children) do
		local text = child.frameType == "CheckButton" and child.Text:GetText() or child.text
		if child.frameType == (frameType or "CheckButton") and child.shown and text == label then
			return child
		end
	end
	error(("no %s labelled %q"):format(frameType or "check box", label), 2)
end

local function ScopeBoxes()
	local boxes = {}
	for _, child in ipairs(panel.children) do
		if child.frameType == "CheckButton" and child.shown and child.key then
			boxes[#boxes + 1] = child
		end
	end
	return boxes
end

Test("the settings panel is listed under add-ons", function()
	Eq(#wow.addonCategories, 1, "one category")
	Eq(wow.addonCategories[1].name, "WildLinguist 中英对照", "name")
	Eq(wow.addonCategories[1].frame, panel, "panel")
end)

Test("/wl opens the settings panel, /wl help prints the commands", function()
	wow.openedCategory = nil
	OpenPanel()
	Eq(wow.openedCategory, wow.addonCategories[1].id, "opened")
	Eq(panel:IsShown(), true, "shown")
	Eq(#wow.printed, 0, "nothing printed")
	SlashCmdList.WILDLINGUIST("help")
	Has(wow.printed[2], "设置面板", "help mentions the panel")
end)

Test("in combat, /wl says it cannot open the panel", function()
	wow.inCombat = true
	wow.openedCategory = nil
	SlashCmdList.WILDLINGUIST("")
	Eq(wow.openedCategory, nil, "not opened")
	Has(wow.printed[1], "战斗中", "told")
	wow.inCombat = false
end)

Test("the add-on button by the minimap opens the panel", function()
	wow.openedCategory = nil
	panel:Hide()
	WildLinguist_OnAddonCompartmentClick("WildLinguist", "LeftButton")
	Eq(wow.openedCategory, wow.addonCategories[1].id, "opened")
end)

Test("panel check boxes show and switch the six settings", function()
	OpenPanel()
	local slang = Control("黑话、缩写后面加中文")
	Eq(slang:GetChecked(), true, "on at first")
	slang:Click()
	Eq(ns.db.slang, false, "switched off")
	slang:Click()
	Eq(ns.db.slang, true, "on again")
	local loot = Control("拾取窗口、Roll 点框")
	loot:Click()
	Eq(ns.db.loot, false, "loot off")
	loot:Click()
	Eq(ns.db.loot, true, "loot on")
end)

Test("the panel lists kinds of chat and the channels joined, and switches them", function()
	wow.channels = CHANNELS
	OpenPanel()
	Eq(Control("私聊"):GetChecked(), true, "whispers")
	local trade = Control("2. 交易")
	Eq(trade:GetChecked(), true, "trade on")
	Control("5. World")
	trade:Click()
	Eq(ns.db.chat["zone:2"], false, "trade off")
	Eq(Annotated("CHAT_MSG_CHANNEL", "LFM UBRS", ChannelArgs(2, "交易 - 奥格瑞玛", 2)), false, "no notes in trade")
	Control("全部取消", "Button"):Click()
	Eq(ns.db.chat["*"], false, "all off")
	for _, box in ipairs(ScopeBoxes()) do
		Eq(box:GetChecked(), false, box.Text:GetText())
	end
	Control("全部勾选", "Button"):Click()
	Eq(next(ns.db.chat), nil, "all on, nothing stored")
	for _, box in ipairs(ScopeBoxes()) do
		Eq(box:GetChecked(), true, box.Text:GetText())
	end
end)

Test("chat boxes are greyed out while all chat notes are off", function()
	wow.channels = CHANNELS
	OpenPanel()
	for _, key in ipairs({ "incoming", "names", "slang" }) do
		ns.db[key] = false
	end
	ns.RefreshOptions()
	Eq(Control("私聊"):IsEnabled(), false, "greyed out")
	Eq(Control("全部取消", "Button"):IsEnabled(), false, "button too")
	Control("链接后面加另一种语言"):Click()
	Eq(Control("私聊"):IsEnabled(), true, "back once one is on")
	ns.db.names, ns.db.slang = true, true
	ns.RefreshOptions()
end)

Test("/wl chat and /wl opt update the open panel", function()
	wow.channels = CHANNELS
	OpenPanel()
	SlashCmdList.WILDLINGUIST("chat guild off")
	Eq(Control("公会"):GetChecked(), false, "guild")
	SlashCmdList.WILDLINGUIST("opt tooltip off")
	Eq(Control("鼠标提示（物品、法术、NPC）"):GetChecked(), false, "tooltip")
	SlashCmdList.WILDLINGUIST("opt tooltip on")
	ns.SetChatScopeAll(true)
end)

Test("the panel's defaults button turns everything back on", function()
	OpenPanel()
	ns.db.outgoing = false
	SlashCmdList.WILDLINGUIST("chat all off")
	panel:OnDefault()
	Eq(ns.db.outgoing, true, "option")
	Eq(next(ns.db.chat), nil, "chat scope")
	Eq(Control("发出的物品、法术链接换成英文"):GetChecked(), true, "shown on")
end)

Test("channels that do not fit are left to /wl chat", function()
	local many = {}
	for i = 1, 20 do
		many[i] = { i, "Channel" .. i, 0 }
	end
	wow.channels = many
	OpenPanel()
	local lowest = 0
	for _, box in ipairs(ScopeBoxes()) do
		lowest = math.min(lowest, box.point[3])
	end
	Eq(lowest >= -560, true, "rows stay on the panel")
	local told = false
	for _, fs in ipairs(panel.fontStrings) do
		if fs.shown and (fs.text or ""):find("放不下", 1, true) then
			told = true
		end
	end
	Eq(told, true, "says some are left out")
	wow.channels = CHANNELS
	panel:Hide()
end)

Test("nothing went wrong at start-up", function()
	Eq(#wow.startupErrors, 0, "start-up errors")
end)

print(("%d passed, %d failed"):format(passed, failed))
os.exit(failed == 0 and 0 or 1)
