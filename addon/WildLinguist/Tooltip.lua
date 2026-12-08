-- Tooltips: the official English name, in light blue, right under the
-- Chinese name of an item or spell.
local _, ns = ...

-- Tooltip infos whose English line was added in the current build of the
-- tooltip. Weak keys: Blizzard drops the infos, and this table must not keep
-- them alive. A tooltip that rebuilds (TOOLTIP_DATA_UPDATE) reuses its info,
-- so the mark is cleared at the end of each build.
local done = setmetatable({}, { __mode = "k" })

local function KindOf(tooltipType)
	local types = Enum and Enum.TooltipDataType
	if not types then
		return nil
	end
	if tooltipType == types.Item then
		return "item"
	elseif tooltipType == types.Spell then
		return "spell"
	end
	return nil
end

-- Adds the English line; returns true if it did.
local function AddEnglish(tooltip, info)
	if not ns.db.tooltip then
		return false
	end
	local data = info.tooltipData
	if not data or not ns.IsUsable(data.type) or not ns.IsUsable(data.id) then
		return false
	end
	local kind = KindOf(data.type)
	if not kind then
		return false
	end
	local english = ns.GetNames(kind, data.id)
	if not english then
		return false
	end
	local color = ns.COLOR
	tooltip:AddLine(english, color.r, color.g, color.b, true)
	return true
end

local function ProcessingInfo(tooltip)
	if tooltip and tooltip.GetProcessingTooltipInfo then
		return tooltip:GetProcessingTooltipInfo()
	end
	return nil
end

-- Runs right after the name line is added, so the English line lands under it.
local function OnNameLine(tooltip)
	local info = ProcessingInfo(tooltip)
	if info and not done[info] and AddEnglish(tooltip, info) then
		done[info] = true
	end
end

-- End of the build: a tooltip without a name line gets the English line at
-- the end instead.
local function OnTooltipDone(tooltip)
	local info = ProcessingInfo(tooltip)
	if not info then
		return
	end
	if done[info] then
		done[info] = nil
		return
	end
	AddEnglish(tooltip, info)
end

ns.TooltipOnNameLine = OnNameLine
ns.TooltipOnDone = OnTooltipDone

ns.OnLogin(function()
	if not TooltipDataProcessor or not Enum or not Enum.TooltipDataType then
		return
	end
	local lineTypes = Enum.TooltipDataLineType or {}
	if lineTypes.ItemName then
		TooltipDataProcessor.AddLinePostCall(lineTypes.ItemName, OnNameLine)
	end
	if lineTypes.SpellName then
		TooltipDataProcessor.AddLinePostCall(lineTypes.SpellName, OnNameLine)
	end
	TooltipDataProcessor.AddTooltipPostCall(Enum.TooltipDataType.Item, OnTooltipDone)
	TooltipDataProcessor.AddTooltipPostCall(Enum.TooltipDataType.Spell, OnTooltipDone)
end)
