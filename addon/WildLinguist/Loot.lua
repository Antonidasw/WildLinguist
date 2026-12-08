-- Loot: the official English name, small and light blue, under the Chinese
-- name on the loot window and on the need/greed roll frames, so it can be
-- read without hovering.
local _, ns = ...

local labels = setmetatable({}, { __mode = "k" })

local function GetLabel(frame)
	local label = labels[frame]
	if not label then
		label = frame:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
		label:SetJustifyH("LEFT")
		label:SetJustifyV("TOP")
		label:SetWordWrap(false)
		local color = ns.COLOR
		label:SetTextColor(color.r, color.g, color.b)
		labels[frame] = label
	end
	return label
end

local function HideLabel(frame)
	local label = labels[frame]
	if label then
		label:Hide()
	end
end

-- The item's ID and the name shown.
local function ItemIDFromLink(link)
	if type(link) ~= "string" or not ns.IsUsable(link) then
		return nil
	end
	return tonumber(link:match("|Hitem:(%d+)") or link:match("^item:(%d+)")), link:match("|h%[(.-)%]|h")
end

-- Puts label right under the text of the font string nameText, whatever its
-- vertical alignment.
local function PlaceUnder(label, nameText)
	local textHeight = nameText:GetStringHeight()
	if type(textHeight) ~= "number" or not ns.IsUsable(textHeight) then
		textHeight = 12
	end
	textHeight = math.ceil(textHeight)
	local boxHeight = nameText:GetHeight() or textHeight
	local top = 0
	local justify = nameText.GetJustifyV and nameText:GetJustifyV()
	if justify == "MIDDLE" then
		top = math.max(0, (boxHeight - textHeight) / 2)
	elseif justify == "BOTTOM" then
		top = math.max(0, boxHeight - textHeight)
	end
	label:ClearAllPoints()
	label:SetPoint("TOPLEFT", nameText, "TOPLEFT", 0, -(top + textHeight + 1))
	label:SetWidth(nameText:GetWidth())
end

local function ShowEnglish(frame, nameText, itemID, shown)
	local english = ns.db.loot and itemID and ns.EnglishItem(itemID, shown)
	if not english or not nameText then
		HideLabel(frame)
		return
	end
	local label = GetLabel(frame)
	label:SetText(english)
	PlaceUnder(label, nameText)
	label:Show()
end

-- Need/greed roll frames (GroupLootFrame1..4).
local function RollItemID(rollID)
	if GetLootRollItemLink then
		local id, shown = ItemIDFromLink(GetLootRollItemLink(rollID))
		if id then
			return id, shown
		end
	end
	if C_TooltipInfo and C_TooltipInfo.GetLootRollItem then
		local data = C_TooltipInfo.GetLootRollItem(rollID)
		if data and ns.IsUsable(data.id) and type(data.id) == "number" then
			return data.id
		end
	end
	return nil
end

local function OnRollFrameSetup(frame)
	if not frame or not frame.Name then
		return
	end
	local rollID = frame.rollID
	if not rollID or not ns.IsUsable(rollID) then
		HideLabel(frame)
		return
	end
	ShowEnglish(frame, frame.Name, RollItemID(rollID))
end

-- Loot window rows. They are recycled, so every row is set again each time.
local function OnLootRowInitialized(_, row)
	if not row or not row.Text or not row.GetSlotIndex then
		return
	end
	local itemID, shown
	local slot = row:GetSlotIndex()
	if slot and GetLootSlotLink then
		itemID, shown = ItemIDFromLink(GetLootSlotLink(slot))
	end
	ShowEnglish(row, row.Text, itemID, shown)
end

ns.OnRollFrameSetup = OnRollFrameSetup
ns.OnLootRowInitialized = OnLootRowInitialized

ns.OnLogin(function()
	if type(GroupLootFrame_SetupItemDisplay) == "function" then
		hooksecurefunc("GroupLootFrame_SetupItemDisplay", OnRollFrameSetup)
	end
	if LootFrame and LootFrame.ScrollBox and ScrollUtil and ScrollUtil.AddInitializedFrameCallback then
		ScrollUtil.AddInitializedFrameCallback(LootFrame.ScrollBox, OnLootRowInitialized, ns)
	end
end)
