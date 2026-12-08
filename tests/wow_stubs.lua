-- Minimal stand-ins for the parts of the WoW: Forever UI API that the addon
-- uses, recording what the addon does with them.
local wow = {
	printed = {},
	startupErrors = {},
	chatInserted = {},
	chatFilters = {},
	clientItemNames = {},
	rollLinks = {},
	lootLinks = {},
	secret = {},
	channels = {},
	addonCategories = {},
	openedCategory = nil,
	inCombat = false,
	shift = false,
}

local eventFrames = {}
local callbacks = {}
local hooks = {}
local linePostCalls = {}
local tooltipPostCalls = {}
local lootRowCallbacks = {}

function wow.ResetCapture()
	wow.printed = {}
	wow.chatInserted = {}
end

-- Frames and font strings -----------------------------------------------------

function wow.FontString(width, height, justifyV, stringHeight)
	local fs = { width = width or 100, height = height or 12, justifyV = justifyV or "MIDDLE",
		stringHeight = stringHeight or 12, shown = true }
	function fs:SetJustifyH() end
	function fs:SetFontObject(font) self.font = font end
	function fs:GetStringWidth() return 6 * #(self.text or "") end
	function fs:SetShown(shown) self.shown = shown and true or false end
	function fs:IsShown() return self.shown end
	function fs:SetJustifyV(v) self.justifyV = v end
	function fs:GetJustifyV() return self.justifyV end
	function fs:SetWordWrap() end
	function fs:SetTextColor() end
	function fs:SetText(text) self.text = text end
	function fs:GetText() return self.text end
	function fs:GetStringHeight() return self.stringHeight end
	function fs:GetHeight() return self.height end
	function fs:GetWidth() return self.width end
	function fs:SetWidth(w) self.width = w end
	function fs:ClearAllPoints() self.point = nil end
	function fs:SetPoint(...) self.point = { ... } end
	function fs:Show() self.shown = true end
	function fs:Hide() self.shown = false end
	return fs
end

function wow.Frame(frameType, parent)
	local frame = { frameType = frameType or "Frame", parent = parent, events = {}, scripts = {},
		fontStrings = {}, children = {}, shown = true, enabled = true }
	function frame:RegisterEvent(event) self.events[event] = true end
	function frame:UnregisterEvent(event) self.events[event] = nil end
	function frame:SetScript(name, fn) self.scripts[name] = fn end
	function frame:CreateFontString(_, _, font)
		local fs = wow.FontString()
		fs.font = font
		self.fontStrings[#self.fontStrings + 1] = fs
		return fs
	end
	function frame:Show()
		if not self.shown then
			self.shown = true
			if self.scripts.OnShow then
				self.scripts.OnShow(self)
			end
		end
	end
	function frame:Hide() self.shown = false end
	function frame:IsShown() return self.shown end
	function frame:SetShown(shown)
		if shown then self:Show() else self:Hide() end
	end
	function frame:SetSize(w, h) self.width, self.height = w, h end
	function frame:SetPoint(...) self.point = { ... } end
	function frame:ClearAllPoints() self.point = nil end
	function frame:SetHitRectInsets(...) self.hitRectInsets = { ... } end
	function frame:Enable() self.enabled = true end
	function frame:Disable() self.enabled = false end
	function frame:SetEnabled(enabled) self.enabled = enabled and true or false end
	function frame:IsEnabled() return self.enabled end
	if frame.frameType == "CheckButton" then
		frame.checked = false
		frame.Text = wow.FontString()
		function frame:SetChecked(checked) self.checked = checked and true or false end
		function frame:GetChecked() return self.checked end
	elseif frame.frameType == "Button" then
		function frame:SetText(text) self.text = text end
		function frame:GetText() return self.text end
	end
	-- What a mouse click does: check buttons change state first.
	function frame:Click()
		assert(self.enabled, "clicked a disabled control")
		if self.frameType == "CheckButton" then
			self.checked = not self.checked
		end
		if self.scripts.OnClick then
			self.scripts.OnClick(self, "LeftButton")
		end
	end
	if parent and parent.children then
		parent.children[#parent.children + 1] = frame
	end
	return frame
end

function CreateFrame(frameType, _, parent)
	local frame = wow.Frame(frameType, parent)
	eventFrames[#eventFrames + 1] = frame
	return frame
end

GameTooltip = {
	SetOwner = function() end,
	SetText = function() end,
	AddLine = function() end,
	Show = function() end,
	Hide = function() end,
}

function InCombatLockdown()
	return wow.inCombat
end

-- Settings panel ------------------------------------------------------------------

Settings = {
	RegisterCanvasLayoutCategory = function(frame, name)
		local category = { frame = frame, name = name, id = 1000 + #wow.addonCategories }
		function category:GetID() return self.id end
		return category, {}
	end,
	RegisterAddOnCategory = function(category)
		wow.addonCategories[#wow.addonCategories + 1] = category
	end,
	OpenToCategory = function(id)
		wow.openedCategory = id
		for _, category in ipairs(wow.addonCategories) do
			if category.id == id then
				category.frame:Show()
				if category.frame.OnRefresh then
					category.frame:OnRefresh()
				end
			end
		end
	end,
}

function wow.Fire(event, ...)
	for _, frame in ipairs(eventFrames) do
		if frame.events[event] and frame.scripts.OnEvent then
			frame.scripts.OnEvent(frame, event, ...)
		end
	end
end

DEFAULT_CHAT_FRAME = {
	AddMessage = function(_, text)
		wow.printed[#wow.printed + 1] = text
		if text:find("start-up error", 1, true) then
			wow.startupErrors[#wow.startupErrors + 1] = text
		end
	end,
}

-- Secret values ---------------------------------------------------------------

function issecretvalue(value)
	return wow.secret[value] == true
end

-- Callback registry -----------------------------------------------------------

EventRegistry = {
	RegisterCallback = function(_, event, fn, owner)
		callbacks[event] = callbacks[event] or {}
		callbacks[event][owner] = fn
	end,
}

function wow.TriggerEvent(event, ...)
	for owner, fn in pairs(callbacks[event] or {}) do
		fn(owner, ...)
	end
end

function hooksecurefunc(name, hook)
	assert(type(_G[name]) == "function", "hooking a missing function " .. tostring(name))
	hooks[name] = hooks[name] or {}
	table.insert(hooks[name], hook)
end

function wow.CallHooks(name, ...)
	_G[name](...)
	for _, hook in ipairs(hooks[name] or {}) do
		hook(...)
	end
end

-- Chat --------------------------------------------------------------------------

ChatFrameUtil = {
	AddMessageEventFilter = function(event, fn)
		wow.chatFilters[event] = fn
	end,
	InsertLink = function(text)
		wow.chatInserted[#wow.chatInserted + 1] = text
		return true
	end,
	OpenChat = function(text)
		wow.chatInserted[#wow.chatInserted + 1] = text
	end,
}

-- Channels the character is in: { number, name, zoneChannelID }.
function GetChannelList()
	local values = {}
	for _, channel in ipairs(wow.channels) do
		values[#values + 1] = channel[1]
		values[#values + 1] = channel[2]
		values[#values + 1] = false
	end
	return unpack(values)
end

local CHANNEL_SHORTCUTS = { [1] = "综合", [2] = "交易", [26] = "寻求组队" }

C_ChatInfo = {
	GetChannelInfoFromIdentifier = function(identifier)
		for _, channel in ipairs(wow.channels) do
			if tostring(channel[1]) == identifier or channel[2] == identifier then
				return { name = channel[2], localID = channel[1], zoneChannelID = channel[3] }
			end
		end
		return nil
	end,
	GetChannelShortcutForChannelID = function(id)
		return CHANNEL_SHORTCUTS[id] or ""
	end,
}

function wow.EditBox(text)
	local box = { text = text, setTextCalls = 0 }
	function box:GetText() return self.text end
	function box:SetText(t)
		self.text = t
		self.setTextCalls = self.setTextCalls + 1
	end
	return box
end

SlashCmdList = {}

function IsShiftKeyDown()
	return wow.shift
end

-- Items and spells --------------------------------------------------------------

C_Item = {
	GetItemNameByID = function(id) return wow.clientItemNames[id] end,
	GetItemInfo = function(id)
		return "name", ("|cnIQ1:|Hitem:%d::::::::60:::::|h[name]|h|r"):format(id)
	end,
	RequestLoadItemDataByID = function() end,
}

C_Spell = {
	GetSpellName = function() return nil end,
	GetSpellLink = function(id) return ("|cff71d5ff|Hspell:%d:0|h[name]|h|r"):format(id) end,
}

-- Tooltips ----------------------------------------------------------------------

Enum = {
	TooltipDataType = { Item = 0, Spell = 1, Unit = 2 },
	TooltipDataLineType = { UnitName = 2, SpellName = 13, ItemName = 22 },
}

TooltipDataProcessor = {
	AddLinePostCall = function(lineType, fn)
		linePostCalls[lineType] = linePostCalls[lineType] or {}
		table.insert(linePostCalls[lineType], fn)
	end,
	AddTooltipPostCall = function(tooltipType, fn)
		tooltipPostCalls[tooltipType] = tooltipPostCalls[tooltipType] or {}
		table.insert(tooltipPostCalls[tooltipType], fn)
	end,
}

function wow.Tooltip(tooltipData)
	local info = { tooltipData = tooltipData }
	local tooltip = { lines = {} }
	function tooltip:AddLine(text) self.lines[#self.lines + 1] = text end
	function tooltip:GetProcessingTooltipInfo() return info end
	return tooltip
end

function wow.RunLinePostCalls(lineType, tooltip)
	for _, fn in ipairs(linePostCalls[lineType] or {}) do
		fn(tooltip, {})
	end
end

function wow.RunTooltipPostCalls(tooltipType, tooltip)
	for _, fn in ipairs(tooltipPostCalls[tooltipType] or {}) do
		fn(tooltip, tooltip:GetProcessingTooltipInfo().tooltipData)
	end
end

-- Loot ----------------------------------------------------------------------------

function GroupLootFrame_SetupItemDisplay() end

function GetLootRollItemLink(rollID)
	return wow.rollLinks[rollID]
end

function GetLootSlotLink(slot)
	return wow.lootLinks[slot]
end

LootFrame = { ScrollBox = {} }

ScrollUtil = {
	AddInitializedFrameCallback = function(scrollBox, fn, owner)
		assert(scrollBox == LootFrame.ScrollBox)
		lootRowCallbacks[#lootRowCallbacks + 1] = { fn = fn, owner = owner }
	end,
}

function wow.LootRow(slot, text)
	local row = wow.Frame()
	row.Text = text
	function row:GetSlotIndex() return slot end
	return row
end

function wow.InitLootRow(row)
	for _, cb in ipairs(lootRowCallbacks) do
		cb.fn(cb.owner, row, {})
	end
end

return wow
