-- Chat links.
--  * Outgoing: an item or spell link carries the sender's client language, so
--    on the Chinese client every link you send would read Chinese to the
--    other players. Just before a message is sent, the link text is switched
--    to the official English name.
--  * Incoming: after each link in chat, the name in the other language is
--    added in grey: Chinese after an English link, English after a Chinese one.
--    English NPC and place names and slang get their Chinese the same way
--    (see Mentions.lua).
local _, ns = ...

-- |H<kind>:<id><more link data>|h[<text>]|h
local LINK_PATTERN = "|H(%a+):(%d+)([^|]*)|h%[(.-)%]|h"

-- The chat edit box takes at most 255 bytes of visible text; link codes do
-- not count.
local VISIBLE_LIMIT = 255

function ns.VisibleBytes(text)
	text = text:gsub("|H.-|h", "")
	text = text:gsub("|h", "")
	text = text:gsub("|c%x%x%x%x%x%x%x%x", "")
	text = text:gsub("|cn.-:", "")
	text = text:gsub("|r", "")
	return #text
end

-- Returns the text with Chinese item and spell link text switched to English.
-- Text that would become too long to send is returned unchanged, with true as
-- a second value.
function ns.ConvertOutgoing(text)
	if type(text) ~= "string" or not text:find("|H", 1, true) then
		return text
	end
	local converted = text:gsub(LINK_PATTERN, function(kind, id, more, shown)
		local english = ns.EnglishText(kind, tonumber(id), shown)
		if english then
			return "|H" .. kind .. ":" .. id .. more .. "|h[" .. english .. "]|h"
		end
	end)
	if converted ~= text and ns.VisibleBytes(converted) > VISIBLE_LIMIT then
		return text, true
	end
	return converted
end

-- Splits a chat message into pieces: plain text, and escape sequences that
-- must be kept whole (links with their text, colours, textures, icons).
local function Pieces(message)
	local pieces = {}
	local position, length = 1, #message
	while position <= length do
		local bar = message:find("|", position, true)
		if not bar then
			pieces[#pieces + 1] = { plain = true, text = message:sub(position) }
			break
		end
		if bar > position then
			pieces[#pieces + 1] = { plain = true, text = message:sub(position, bar - 1) }
		end
		local code = message:sub(bar + 1, bar + 1)
		local last
		if code == "H" then
			-- |H<data>|h<text>|h
			local _, dataEnd = message:find("|h", bar + 2, true)
			if dataEnd then
				local _, textEnd = message:find("|h", dataEnd + 1, true)
				last = textEnd
			end
		elseif code == "c" then
			if message:sub(bar + 2, bar + 2) == "n" then
				local _, colonAt = message:find(":", bar + 3, true)
				last = colonAt
			else
				last = bar + 9
			end
		elseif code == "T" or code == "A" or code == "K" then
			local _, closeAt = message:find("|" .. code:lower(), bar + 2, true)
			last = closeAt
		else
			last = bar + 1 -- |r, |n, || ...
		end
		last = math.min(last or length, length)
		pieces[#pieces + 1] = { link = code == "H", text = message:sub(bar, last) }
		position = last + 1
	end
	return pieces
end

local function LinkNote(linkText)
	local kind, id, shown = linkText:match("^|H(%a+):(%d+)[^|]*|h%[(.-)%]|h$")
	if not kind then
		return nil
	end
	local other = ns.OtherLanguageName(kind, tonumber(id), shown)
	if other and other ~= shown then
		return ns.NOTE_CODE .. "(" .. other .. ")|r"
	end
	return nil
end

-- Returns the message with notes added: the other language's name after each
-- link it knows (setting "incoming"), the Chinese after English NPC and place
-- names (setting "names") and after slang words (setting "slang").
function ns.AnnotateIncoming(message)
	if type(message) ~= "string" then
		return message
	end
	local links, names, slang = ns.db.incoming, ns.db.names, ns.db.slang
	if not names and not slang and (not links or not message:find("|H", 1, true)) then
		return message
	end
	local pieces = Pieces(message)
	local out, changed, pending, seen = {}, false, nil, {}
	for i, piece in ipairs(pieces) do
		local text = piece.text
		if piece.plain and (names or slang) then
			text = ns.AnnotateWords(text, seen, names, slang)
		end
		out[#out + 1] = text
		if piece.link and links then
			pending = LinkNote(text)
		end
		-- A link's note goes after the |r that closes the link's colour.
		if pending and not (piece.link and pieces[i + 1] and pieces[i + 1].text == "|r") then
			out[#out + 1] = pending
			pending = nil
			changed = true
		end
		if text ~= piece.text then
			changed = true
		end
	end
	if not changed then
		return message
	end
	return table.concat(out)
end

-- Outgoing: Blizzard's chat edit box raises this event right before it reads
-- the text to send, for addons to make final edits.
local warnedTooLong = false

local function OnPreSendText(_, editBox)
	if not ns.db.outgoing or not editBox or not editBox.GetText then
		return
	end
	local text = editBox:GetText()
	if type(text) ~= "string" or not ns.IsUsable(text) then
		return
	end
	local converted, tooLong = ns.ConvertOutgoing(text)
	if tooLong then
		if not warnedTooLong then
			warnedTooLong = true
			ns.Print("这条消息换成英文后超过长度上限，链接保持中文发出。/ Too long in English; sent as is.")
		end
		return
	end
	if converted ~= text then
		editBox:SetText(converted)
	end
end

-- Incoming chat. Messages the client hides from addons (inside instances)
-- never reach this filter.
local CHAT_EVENTS = {
	"CHAT_MSG_SAY", "CHAT_MSG_YELL", "CHAT_MSG_EMOTE",
	"CHAT_MSG_WHISPER", "CHAT_MSG_WHISPER_INFORM",
	"CHAT_MSG_BN_WHISPER", "CHAT_MSG_BN_WHISPER_INFORM",
	"CHAT_MSG_PARTY", "CHAT_MSG_PARTY_LEADER",
	"CHAT_MSG_RAID", "CHAT_MSG_RAID_LEADER", "CHAT_MSG_RAID_WARNING",
	"CHAT_MSG_INSTANCE_CHAT", "CHAT_MSG_INSTANCE_CHAT_LEADER",
	"CHAT_MSG_GUILD", "CHAT_MSG_OFFICER",
	"CHAT_MSG_CHANNEL", "CHAT_MSG_LOOT",
}

-- The same message passes through the filter once per chat window.
local lastIn, lastOut

local function IncomingFilter(_, _, message, ...)
	if not (ns.db.incoming or ns.db.names or ns.db.slang) or type(message) ~= "string" or not ns.IsUsable(message) then
		return false
	end
	local annotated
	if message == lastIn then
		annotated = lastOut
	else
		annotated = ns.AnnotateIncoming(message)
		lastIn, lastOut = message, annotated
	end
	if annotated ~= message then
		return false, annotated, ...
	end
	return false
end

ns.IncomingFilter = IncomingFilter
ns.OnPreSendText = OnPreSendText

ns.OnLogin(function()
	if EventRegistry and EventRegistry.RegisterCallback then
		EventRegistry:RegisterCallback("ChatFrame.OnEditBoxPreSendText", OnPreSendText, ns)
	end
	local addFilter = (ChatFrameUtil and ChatFrameUtil.AddMessageEventFilter) or ChatFrame_AddMessageEventFilter
	if addFilter then
		for _, event in ipairs(CHAT_EVENTS) do
			addFilter(event, IncomingFilter)
		end
	end
end)
