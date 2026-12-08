-- WildLinguist: official English names for players on the Simplified Chinese
-- client. Core: settings, shared helpers and start-up.
local addonName, ns = ...

ns.name = addonName

ns.defaults = {
	tooltip = true,   -- English name under the Chinese one in item, spell and NPC tooltips
	loot = true,      -- English names on the loot window and the need/greed frames
	outgoing = true,  -- item and spell links you send are switched to English
	incoming = true,  -- links in chat get the other language's name after them
	names = true,     -- English NPC and place names in chat get their Chinese name
	slang = true,     -- slang and abbreviations in chat get their meaning in Chinese
	chat = {},        -- kinds of chat and channels switched off for the three above (ChatScope.lua)
}

local function DefaultValue(key)
	local value = ns.defaults[key]
	if type(value) == "table" then
		local copy = {}
		for k, v in pairs(value) do
			copy[k] = v
		end
		return copy
	end
	return value
end

-- Until the saved settings are loaded, the defaults apply.
ns.db = {}
for key in pairs(ns.defaults) do
	ns.db[key] = DefaultValue(key)
end

-- Colour for the English text the addon adds (light blue).
ns.COLOR = { r = 0.55, g = 0.78, b = 1.0 }
ns.COLOR_CODE = "|cff8cc7ff"
ns.NOTE_CODE = "|cff9d9d9d"

local PREFIX = "|cff66c0ffWildLinguist|r: "

function ns.Print(message)
	local frame = DEFAULT_CHAT_FRAME
	if frame then
		frame:AddMessage(PREFIX .. message)
	end
end

-- Values the client marks as secret (chat inside instances, for example) can
-- be neither read nor compared by addons: leave them alone.
function ns.IsUsable(value)
	if issecretvalue and issecretvalue(value) then
		return false
	end
	if canaccessvalue and not canaccessvalue(value) then
		return false
	end
	return true
end

function ns.Trim(text)
	return (text:gsub("^%s+", ""):gsub("%s+$", ""))
end

-- Data entries are "English<TAB>Chinese".
function ns.Split(entry)
	if not entry then
		return nil
	end
	local tab = entry:find("\t", 1, true)
	if not tab then
		return entry
	end
	return entry:sub(1, tab - 1), entry:sub(tab + 1)
end

-- Modules add their set-up here; it runs once the UI has loaded, when the
-- saved settings and Blizzard's frames are both there.
local loginHandlers = {}

function ns.OnLogin(handler)
	loginHandlers[#loginHandlers + 1] = handler
end

local function LoadSettings()
	if type(WildLinguistDB) ~= "table" then
		WildLinguistDB = {}
	end
	for key, value in pairs(ns.defaults) do
		if type(WildLinguistDB[key]) ~= type(value) then
			WildLinguistDB[key] = DefaultValue(key)
		end
	end
	ns.db = WildLinguistDB
end

local loaded = false

local eventFrame = CreateFrame("Frame")
eventFrame:RegisterEvent("PLAYER_LOGIN")
eventFrame:SetScript("OnEvent", function(self, event)
	if event ~= "PLAYER_LOGIN" or loaded then
		return
	end
	loaded = true
	LoadSettings()
	for _, handler in ipairs(loginHandlers) do
		local ok, err = pcall(handler)
		if not ok then
			ns.Print("启动出错，请把这行发给作者 / start-up error: " .. tostring(err))
		end
	end
end)
