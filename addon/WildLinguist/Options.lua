-- The settings panel, so nothing needs typing: Esc → 选项 → 插件 →
-- WildLinguist, /wl, or the add-on button by the minimap. It switches the
-- same settings as /wl opt and /wl chat.
local addonName, ns = ...

local PANEL_NAME = "WildLinguist 中英对照"
local LEFT, RIGHT = 16, 340
local COLUMN_WIDTH = 300
local ROW = 26
local LOWEST = -560 -- rows below this would run off the panel

local SECTIONS = {
	{ title = "显示英文名", keys = { "tooltip", "loot", "outgoing" } },
	{ title = "聊天里加注释", keys = { "incoming", "names", "slang" } },
}

local panel = CreateFrame("Frame")
panel:Hide()

local optionChecks = {} -- by option key
local scopeChecks = {}  -- one per chat scope row, reused
local Refresh

local function FontString(font, x, y, text)
	local fs = panel:CreateFontString(nil, "ARTWORK", font)
	fs:SetPoint("TOPLEFT", x, y)
	fs:SetJustifyH("LEFT")
	fs:SetText(text)
	return fs
end

local function Note(x, y, text)
	local fs = FontString("GameFontHighlightSmall", x, y, text)
	fs:SetWidth(COLUMN_WIDTH)
	return fs
end

local function ShowTip(check)
	if not check.tip then
		return
	end
	GameTooltip:SetOwner(check, "ANCHOR_RIGHT")
	GameTooltip:SetText(check.Text:GetText(), 1, 1, 1)
	GameTooltip:AddLine(check.tip, nil, nil, nil, true)
	GameTooltip:Show()
end

local function HideTip()
	GameTooltip:Hide()
end

-- The label is clickable too, not only the box.
local function SetLabel(check, text)
	check.Text:SetText(text)
	check:SetHitRectInsets(0, -(check.Text:GetStringWidth() + 4), 0, 0)
end

local function Checkbox(onClick)
	local check = CreateFrame("CheckButton", nil, panel, "UICheckButtonTemplate")
	check:SetSize(26, 26)
	check.Text:SetFontObject("GameFontHighlight")
	check:SetScript("OnClick", function(self)
		onClick(self, self:GetChecked() and true or false)
	end)
	check:SetScript("OnEnter", ShowTip)
	check:SetScript("OnLeave", HideTip)
	return check
end

local function SetEnabled(check, enabled)
	if enabled then
		check:Enable()
		check.Text:SetFontObject("GameFontHighlight")
	else
		check:Disable()
		check.Text:SetFontObject("GameFontDisable")
	end
end

local function Button(text, onClick)
	local button = CreateFrame("Button", nil, panel, "UIPanelButtonTemplate")
	button:SetSize(110, 22)
	button:SetText(text)
	button:SetScript("OnClick", onClick)
	return button
end

-- Left column: the six switches. -------------------------------------------

local optionsByKey = {}
for _, option in ipairs(ns.OPTIONS) do
	optionsByKey[option.key] = option
end

FontString("GameFontNormalLarge", LEFT, -16, PANEL_NAME)
Note(LEFT, -40, ("给简体中文客户端补官方英文名。游戏数据版本 %s。"):format(ns.data.build or "?"))

local y = -72
for _, section in ipairs(SECTIONS) do
	FontString("GameFontNormal", LEFT, y, section.title)
	y = y - ROW
	for _, key in ipairs(section.keys) do
		local option = optionsByKey[key]
		local check = Checkbox(function(_, on)
			ns.db[key] = on
			Refresh()
		end)
		check:SetPoint("TOPLEFT", LEFT, y + 4)
		SetLabel(check, option.short)
		check.tip = option.tip
		optionChecks[key] = check
		y = y - ROW
	end
	y = y - 12
end

Note(LEFT, y, "副本里的聊天暴雪不让插件读，聊天注释在副本里不起作用。")
y = y - 36
Note(LEFT, y, "查中英对照：在聊天框输入 /wl 加中文或英文，比如 /wl 炉石、/wl ubrs。点结果里的英文就填进聊天框。")

-- Right column: where in chat notes are added. --------------------------------

FontString("GameFontNormal", RIGHT, -72, "哪些聊天加注释")
local scopeNote = Note(RIGHT, -92, "左边「聊天里加注释」的三项只加在勾选的地方。")
local channelTitle = FontString("GameFontNormal", RIGHT, 0, "频道")
local moreNote = Note(RIGHT, 0, "")
local SCOPE_TOP = -114

local allOn = Button("全部勾选", function()
	ns.SetChatScopeAll(true)
	Refresh()
end)
local allOff = Button("全部取消", function()
	ns.SetChatScopeAll(false)
	Refresh()
end)
allOff.tip = "之后再加入的频道也不加注释。"
allOff:SetScript("OnEnter", function(self)
	GameTooltip:SetOwner(self, "ANCHOR_RIGHT")
	GameTooltip:SetText(self.tip, 1, 1, 1, 1, true)
	GameTooltip:Show()
end)
allOff:SetScript("OnLeave", HideTip)

local function ScopeCheck(index)
	local check = scopeChecks[index]
	if not check then
		check = Checkbox(function(self, on)
			ns.SetChatScope(self.key, on)
		end)
		scopeChecks[index] = check
	end
	return check
end

local function RefreshScope(chatNotes)
	local entries = ns.ChatScopeEntries()
	local rowY = SCOPE_TOP
	local shown, channelTitleShown = 0, false
	for _, entry in ipairs(entries) do
		if entry.channel and not channelTitleShown then
			if rowY - ROW < LOWEST then
				break
			end
			channelTitle:ClearAllPoints()
			channelTitle:SetPoint("TOPLEFT", RIGHT, rowY - 4)
			channelTitleShown = true
			rowY = rowY - ROW
		end
		if rowY < LOWEST then
			break
		end
		shown = shown + 1
		local check = ScopeCheck(shown)
		check.key = entry.key
		check:ClearAllPoints()
		check:SetPoint("TOPLEFT", RIGHT, rowY)
		SetLabel(check, entry.name)
		check:SetChecked(entry.on)
		SetEnabled(check, chatNotes)
		check:Show()
		rowY = rowY - ROW
	end
	for i = shown + 1, #scopeChecks do
		scopeChecks[i]:Hide()
	end
	channelTitle:SetShown(channelTitleShown)
	if shown < #entries then
		moreNote:SetText(("还有 %d 个频道放不下，用 /wl chat 设置。"):format(#entries - shown))
		moreNote:ClearAllPoints()
		moreNote:SetPoint("TOPLEFT", RIGHT, rowY - 4)
		moreNote:Show()
		rowY = rowY - ROW
	else
		moreNote:Hide()
	end
	allOn:ClearAllPoints()
	allOn:SetPoint("TOPLEFT", RIGHT, rowY - 8)
	allOff:ClearAllPoints()
	allOff:SetPoint("LEFT", allOn, "RIGHT", 8, 0)
	allOn:SetEnabled(chatNotes)
	allOff:SetEnabled(chatNotes)
end

function Refresh()
	for key, check in pairs(optionChecks) do
		check:SetChecked(ns.db[key] and true or false)
	end
	local chatNotes = (ns.db.incoming or ns.db.names or ns.db.slang) and true or false
	scopeNote:SetText(chatNotes and "左边「聊天里加注释」的三项只加在勾选的地方。"
		or "左边聊天注释的三项都关了，这里暂时不起作用。")
	RefreshScope(chatNotes)
end

panel:SetScript("OnShow", function()
	Refresh()
end)

-- Blizzard's settings panel calls these: on opening, and for its
-- "默认设置" button.
function panel:OnRefresh()
	Refresh()
end

function panel:OnDefault()
	for key, value in pairs(ns.defaults) do
		if type(value) ~= "table" then
			ns.db[key] = value
		end
	end
	ns.SetChatScopeAll(true)
	Refresh()
end

function panel:OnCommit()
end

-- Settings changed by /wl opt or /wl chat while the panel is open.
function ns.RefreshOptions()
	if panel:IsShown() then
		Refresh()
	end
end

ns.optionsPanel = panel

-- Opens the panel; false when this client has no settings panel for add-ons.
function ns.OpenOptions()
	local category = ns.optionsCategory
	if not category or not (Settings and Settings.OpenToCategory) then
		return false
	end
	if InCombatLockdown and InCombatLockdown() then
		ns.Print("战斗中打不开设置面板，脱战后再试。")
		return true
	end
	Settings.OpenToCategory(category:GetID())
	return true
end

ns.OnLogin(function()
	if Settings and Settings.RegisterCanvasLayoutCategory and Settings.RegisterAddOnCategory then
		local category = Settings.RegisterCanvasLayoutCategory(panel, PANEL_NAME)
		Settings.RegisterAddOnCategory(category)
		ns.optionsCategory = category
	end
end)

-- The add-on button by the minimap (## AddonCompartmentFunc in the .toc).
function WildLinguist_OnAddonCompartmentClick()
	if not ns.OpenOptions() then
		ns.SlashCommand("help")
	end
end

function WildLinguist_OnAddonCompartmentEnter(_, button)
	GameTooltip:SetOwner(button, "ANCHOR_LEFT")
	GameTooltip:SetText(PANEL_NAME, 1, 1, 1)
	GameTooltip:AddLine("点一下打开设置。查中英对照：/wl 炉石", nil, nil, nil, true)
	GameTooltip:Show()
end

function WildLinguist_OnAddonCompartmentLeave()
	GameTooltip:Hide()
end
