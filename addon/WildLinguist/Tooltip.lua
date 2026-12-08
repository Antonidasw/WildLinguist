-- Tooltips: the English name, in light blue, right under the Chinese name of
-- an item, a spell or an NPC.
local _, ns = ...

-- Tooltip infos whose English line was added in the current build of the
-- tooltip. Weak keys: Blizzard drops the infos, and this table must not keep
-- them alive. A tooltip that rebuilds (TOOLTIP_DATA_UPDATE) reuses its info,
-- so the mark is cleared at the end of each build.
local done = setmetatable({}, { __mode = "k" })

-- The NPC ID inside a creature GUID: Creature-0-<server>-<instance>-<zone>-<npc ID>-<spawn>.
function ns.NpcIDFromGUID(guid)
	if type(guid) ~= "string" or not ns.IsUsable(guid) then
		return nil
	end
	local unitType, id = guid:match("^(%a+)%-.-%-.-%-.-%-.-%-(%d+)%-")
	if unitType == "Creature" or unitType == "Vehicle" then
		return tonumber(id)
	end
	return nil
end

-- What the tooltip shows, as a kind and an ID of the bundled data.
local function Subject(tooltip, data)
	local types = Enum and Enum.TooltipDataType
	if not types or not ns.IsUsable(data.type) then
		return nil
	end
	if data.type == types.Item or data.type == types.Spell then
		if not ns.IsUsable(data.id) then
			return nil
		end
		return data.type == types.Item and "item" or "spell", data.id
	end
	if data.type == types.Unit then
		local guid = data.guid
		if not guid and tooltip.GetUnit then
			local _, unit = tooltip:GetUnit()
			if unit and ns.IsUsable(unit) and UnitGUID then
				guid = UnitGUID(unit)
			end
		end
		local id = ns.NpcIDFromGUID(guid)
		if id then
			return "npc", id
		end
	end
	return nil
end

-- Adds the English line; returns true if it did.
local function AddEnglish(tooltip, info)
	if not ns.db.tooltip then
		return false
	end
	local data = info.tooltipData
	if not data then
		return false
	end
	local kind, id = Subject(tooltip, data)
	if not kind then
		return false
	end
	local english
	if kind == "item" then
		local first = type(data.lines) == "table" and data.lines[1]
		english = ns.EnglishItem(id, first and first.leftText)
	else
		english = ns.GetNames(kind, id)
	end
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
	if lineTypes.UnitName then
		TooltipDataProcessor.AddLinePostCall(lineTypes.UnitName, OnNameLine)
	end
	TooltipDataProcessor.AddTooltipPostCall(Enum.TooltipDataType.Item, OnTooltipDone)
	TooltipDataProcessor.AddTooltipPostCall(Enum.TooltipDataType.Spell, OnTooltipDone)
	if Enum.TooltipDataType.Unit then
		TooltipDataProcessor.AddTooltipPostCall(Enum.TooltipDataType.Unit, OnTooltipDone)
	end
end)
