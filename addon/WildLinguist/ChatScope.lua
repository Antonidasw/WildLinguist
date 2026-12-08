-- Where in chat the addon adds notes. Each kind of chat (whispers, party,
-- guild...) and each chat channel (General, Trade, custom channels) can be
-- switched off on its own: /wl chat lists them, and a click on [开]/[关] in
-- that list switches one.
local addonName, ns = ...

local GROUPS = {
	{ key = "whisper", label = "私聊", names = { "密语" },
		events = { "CHAT_MSG_WHISPER", "CHAT_MSG_WHISPER_INFORM", "CHAT_MSG_BN_WHISPER", "CHAT_MSG_BN_WHISPER_INFORM" } },
	{ key = "party", label = "小队", names = { "队伍" },
		events = { "CHAT_MSG_PARTY", "CHAT_MSG_PARTY_LEADER", "CHAT_MSG_INSTANCE_CHAT", "CHAT_MSG_INSTANCE_CHAT_LEADER" } },
	{ key = "raid", label = "团队", names = { "团队通知" },
		events = { "CHAT_MSG_RAID", "CHAT_MSG_RAID_LEADER", "CHAT_MSG_RAID_WARNING" } },
	{ key = "guild", label = "公会", names = { "官员" },
		events = { "CHAT_MSG_GUILD", "CHAT_MSG_OFFICER" } },
	{ key = "say", label = "说话、喊话", names = { "说话", "喊话", "表情" },
		events = { "CHAT_MSG_SAY", "CHAT_MSG_YELL", "CHAT_MSG_EMOTE" } },
	{ key = "loot", label = "拾取消息", names = { "拾取" },
		events = { "CHAT_MSG_LOOT" } },
}

-- Chat events the addon reads, by the group they belong to. Channels are
-- told apart further below.
local groupOfEvent = {}
local CHAT_EVENTS = {}
for _, group in ipairs(GROUPS) do
	for _, event in ipairs(group.events) do
		groupOfEvent[event] = group
		CHAT_EVENTS[#CHAT_EVENTS + 1] = event
	end
end
CHAT_EVENTS[#CHAT_EVENTS + 1] = "CHAT_MSG_CHANNEL"
ns.CHAT_EVENTS = CHAT_EVENTS

-- Blizzard's channels (General, Trade, LookingForGroup...) have an ID that is
-- the same in every zone and every client language, so General in Elwynn
-- and General in Durotar are one setting. Custom channels go by name.
local function ChannelKey(zoneChannelID, name)
	if type(zoneChannelID) == "number" and zoneChannelID > 0 then
		return "zone:" .. zoneChannelID
	end
	if type(name) == "string" and name ~= "" then
		return "custom:" .. name:lower()
	end
	return nil
end

-- Settings are stored as key = true/false; "*" holds the state of every key
-- not set on its own, so "all off" also covers channels joined later.
local function IsOn(key)
	local scope = ns.db.chat
	if type(scope) ~= "table" then
		return true
	end
	local value = scope[key]
	if value == nil then
		value = scope["*"]
	end
	return value ~= false
end

-- Whether a chat message should get notes. The arguments are the ones the
-- chat filter gets after the message text.
function ns.ChatEnabled(event, ...)
	if event == "CHAT_MSG_CHANNEL" then
		local zoneChannelID, _, baseName = select(6, ...)
		if not (ns.IsUsable(zoneChannelID) and ns.IsUsable(baseName)) then
			return true
		end
		local key = ChannelKey(zoneChannelID, baseName)
		return key == nil or IsOn(key)
	end
	local group = groupOfEvent[event]
	return group == nil or IsOn(group.key)
end

-- The channels the character is in now, by number: { key, number, name }.
local function JoinedChannels()
	local list = {}
	if not GetChannelList then
		return list
	end
	local function Add(...)
		for i = 1, select("#", ...), 3 do
			local number, name = select(i, ...)
			if type(number) == "number" and type(name) == "string" then
				local zoneChannelID = 0
				if C_ChatInfo and C_ChatInfo.GetChannelInfoFromIdentifier then
					local info = C_ChatInfo.GetChannelInfoFromIdentifier(tostring(number))
					if info and type(info.zoneChannelID) == "number" then
						zoneChannelID = info.zoneChannelID
					end
				end
				local key = ChannelKey(zoneChannelID, name)
				if key then
					list[#list + 1] = { key = key, number = number, name = name }
				end
			end
		end
	end
	Add(GetChannelList())
	return list
end

-- A name for a channel that was set but the character is not in now.
local function StoredChannelName(key)
	local zoneChannelID = tonumber(key:match("^zone:(%d+)$"))
	if zoneChannelID then
		local shortcut = C_ChatInfo and C_ChatInfo.GetChannelShortcutForChannelID
			and C_ChatInfo.GetChannelShortcutForChannelID(zoneChannelID)
		if type(shortcut) == "string" and shortcut ~= "" then
			return shortcut
		end
		return "#" .. zoneChannelID
	end
	return key:match("^custom:(.+)$")
end

-- Everything that can be switched, in the order it is listed.
local function Entries()
	local entries, listed = {}, {}
	for _, group in ipairs(GROUPS) do
		entries[#entries + 1] = { key = group.key, name = group.label, label = ("%s (%s)"):format(group.label, group.key) }
		listed[group.key] = true
	end
	for _, channel in ipairs(JoinedChannels()) do
		if not listed[channel.key] then
			local name = ("%d. %s"):format(channel.number, channel.name)
			entries[#entries + 1] = { key = channel.key, channel = true, name = name, label = "频道 " .. name }
			listed[channel.key] = true
		end
	end
	local stored = {}
	for key in pairs(ns.db.chat or {}) do
		if key ~= "*" and not listed[key] and StoredChannelName(key) then
			stored[#stored + 1] = key
		end
	end
	table.sort(stored)
	for _, key in ipairs(stored) do
		local name = ("%s（现在不在这个频道）"):format(StoredChannelName(key))
		entries[#entries + 1] = { key = key, channel = true, name = name, label = "频道 " .. name }
	end
	return entries
end

local function LabelOf(key)
	for _, entry in ipairs(Entries()) do
		if entry.key == key then
			return entry.label
		end
	end
	return key
end

-- A clickable [开]/[关] that switches the setting.
local function SwitchLink(key, on)
	return ("%s|Haddon:%s:chat:%s|h[%s]|h|r"):format(on and "|cff40ff40" or "|cffff4040", addonName, key,
		on and "开" or "关")
end

local function PrintScope()
	ns.Print("聊天里哪些地方加注释（点 [开]/[关] 切换，或 /wl chat 名字 off）：")
	for _, entry in ipairs(Entries()) do
		ns.Print(("  %s %s"):format(SwitchLink(entry.key, IsOn(entry.key)), entry.label))
	end
	ns.Print("  /wl chat all off 全部关掉，再单独打开想要的；/wl chat all on 恢复全部。")
end

ns.PrintChatScope = PrintScope

local function Changed()
	if ns.RefreshOptions then
		ns.RefreshOptions()
	end
end

local function Set(key, on)
	if type(ns.db.chat) ~= "table" then
		ns.db.chat = {}
	end
	local scope = ns.db.chat
	if on and scope["*"] ~= false then
		-- Back to the default: keeps channels left long ago out of the list.
		scope[key] = nil
	else
		scope[key] = on
	end
end

-- What "/wl chat <name>" means: a kind of chat, a channel number, or the
-- name of a channel the character is in (or set before).
local function FindKey(target)
	local lower = target:lower()
	for _, group in ipairs(GROUPS) do
		if lower == group.key or target == group.label then
			return group.key
		end
		for _, name in ipairs(group.names) do
			if target == name then
				return group.key
			end
		end
	end
	local number = tonumber(target)
	for _, channel in ipairs(JoinedChannels()) do
		if number then
			if channel.number == number then
				return channel.key
			end
		else
			local name = channel.name:lower()
			if name == lower or name:match("^(.-) %- ") == lower then
				return channel.key
			end
		end
	end
	if not number then
		for key in pairs(ns.db.chat or {}) do
			local name = key ~= "*" and StoredChannelName(key)
			if name and name:lower() == lower then
				return key
			end
		end
	end
	return nil
end

-- "on"/"开" → true, "off"/"关" → false, anything else → nil.
function ns.ParseSwitch(value)
	value = (value or ""):lower()
	if value == "on" or value == "开" then
		return true
	elseif value == "off" or value == "关" then
		return false
	end
	return nil
end

function ns.ChatScopeCommand(args)
	local target, value = (args or ""):match("^(%S*)%s*(%S*)$")
	if not target or target == "" then
		PrintScope()
		return
	end
	local on = ns.ParseSwitch(value)
	if target:lower() == "all" or target == "全部" then
		if on == nil then
			ns.Print("请写 /wl chat all on 或 /wl chat all off")
			return
		end
		ns.SetChatScopeAll(on)
		ns.Print(on and "聊天注释：全部打开。" or "聊天注释：全部关掉。用 /wl chat 名字 on 单独打开想要的。")
		return
	end
	local key = FindKey(target)
	if not key then
		ns.Print(("找不到 “%s”。可以写聊天类型（私聊、小队、团队、公会、说话、拾取），或者频道的编号和名字："):format(target))
		PrintScope()
		return
	end
	if on == nil then
		on = not IsOn(key)
	end
	Set(key, on)
	Changed()
	ns.Print(("%s：%s"):format(LabelOf(key), on and "开 on" or "关 off"))
end

-- A click on [开]/[关] in the list switches that entry and shows the list again.
function ns.OnChatScopeClicked(key)
	if type(key) ~= "string" or key == "" or key == "*" then
		return
	end
	Set(key, not IsOn(key))
	Changed()
	PrintScope()
end

-- For the settings panel: everything that can be switched, in list order,
-- as { key, name, on, channel }.
function ns.ChatScopeEntries()
	local entries = Entries()
	for _, entry in ipairs(entries) do
		entry.on = IsOn(entry.key)
	end
	return entries
end

function ns.SetChatScope(key, on)
	Set(key, on)
end

-- All on clears every setting; all off also covers channels joined later.
function ns.SetChatScopeAll(on)
	ns.db.chat = on and {} or { ["*"] = false }
	Changed()
end
