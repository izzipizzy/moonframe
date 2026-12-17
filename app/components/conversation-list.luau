-- feature: messaging
-- The conversations of a messaging app, one row each: the contact's avatar
-- with a dot for online or offline, the name and the time of the last
-- message, a line of its preview, and how many are unread. The app feeds
-- the rows and opens the one a click picks.

local avatar = use "avatar"
local count_bubble = use "count-bubble"

local TIME_BELOW_MINIMUM = 0

type Conversation = {
	id: string,
	name: string,
	preview: string?,
	time: string?,
	unread: number?,
	online: boolean?,
	avatar: string?,
	color: string?,
	mine: boolean?,
	draft: boolean?,
	verified: boolean?,
}

type Props = {
	-- A bounded list owns scrolling. Without a list id, keep the inline column.
	list_id: string?,
	reuse_rows: boolean?,
	adaptive_time: boolean?,
	pane_width: number?,
	measured_width: number?,
	-- Explicitly opt into exposing stable conversation ids in the view tree.
	action: string?,
	conversations: { Conversation },
	selected: string?,
	event: string?,
	empty: string?,
	to: string?,
}

-- A key for the element of `id` among its siblings: the id itself when it
-- is plain and short enough for one (letters, digits, - and _, up to 64
-- with the prefix), else a hash of it. `seen` drops a second element with
-- the same key, which would make the two swap their state.
local function key_for(prefix: string, id: string, seen: { [string]: boolean }): string?
	local key: string
	if #id <= 62 - #prefix and string.match(id, "^[%w_-]+$") then
		key = `{prefix}-{id}`
	else
		local value = 5381
		for index = 1, #id do
			value = (value * 33 + string.byte(id, index)) % 4294967296
		end
		key = string.format("%s_%08x", prefix, value)
	end
	if seen[key] then
		return nil
	end
	seen[key] = true
	return key
end

type RowProps = { selected: string?, action: string?, event: string?, to: string? }

local function row(props: RowProps, item: Conversation, key: string?, layout: WidthDecision?, below: boolean): Element
	local unread = (item.unread or 0) > 0
	local selection = ui.selection("open_item", props.selected == item.id)
	local preview = item.preview
	if preview and item.draft then
		preview = "Draft: " .. preview
	elseif preview and item.mine then
		preview = "You: " .. preview
	end
	local time = if item.time then ui.text {
		item.time,
		class = if unread then { "conversation-list-time", "conversation-list-time-unread" } else "conversation-list-time",
	} else nil
	local preview_line = ui.row {
		align = "center",
		class = "conversation-list-line",
		ui.text {
			preview or "",
			class = if item.draft then "conversation-list-draft" else "conversation-list-preview",
			truncate = true,
		},
		ui.spacer(),
		unread and count_bubble { count = item.unread :: number },
	}
	return ui.row {
		key = key,
		layout = if time then layout else nil,
		class = "conversation-list-row",
		align = "center",
		selection = selection,
		semantic = if props.action then { action = props.action, id = item.id } else nil,
		msg = { [props.event or "select"] = item.id },
		to = props.to,
		ui.row {
			gap = "none",
			shrink = false,
			avatar { name = item.name, letters = 2, src = item.avatar, color = item.color, shape = "circle", size = "large" },
			ui.row {
				class = if item.online then { "conversation-list-presence", "conversation-list-online" } else "conversation-list-presence",
				width = 10,
				height = 10,
				float = { bottom = -1, right = -1 },
				tooltip = if item.online then "Online" else "Offline",
			},
		},
		ui.column {
			class = "conversation-list-body",
			grow = true,
			ui.row {
				align = "center",
				class = "conversation-list-line",
				ui.text {
					item.name,
					class = if unread then { "conversation-list-name", "conversation-list-name-unread" } else "conversation-list-name",
					truncate = true,
				},
				item.verified and ui.icon { name = "shield", size = "small", class = "conversation-list-verified", tooltip = "Verified" },
				ui.spacer(),
				if below then nil else time,
			},
			if below and time then time else preview_line,
			if below and time then preview_line else nil,
		},
	}
end

-- One pair of windows per component VM, shared by all its lists. Keep the
-- last window while filling the next so a prepend doesn't evict every hit.
local WINDOW = 64
local MAX_ROW_BYTES = 4096
type Dependencies = Conversation & RowProps & { below: boolean? }
type Entry = { deps: Dependencies, tree: Element?, list: string? }
local previous: { [string]: Entry } = {}
local current: { [string]: Entry } = {}
local calls = 0
local misses = 0

local function same(a: Dependencies, b: Dependencies): boolean
	-- An optional field can disappear in either direction.
	for key, value in a do
		if b[key] ~= value then
			return false
		end
	end
	for key in b do
		if a[key] == nil then
			return false
		end
	end
	return true
end

-- Never freeze caller-owned tables, even on malformed input.
local function cacheable(deps: Dependencies, list: string?): boolean
	if type(deps.id) ~= "string" or type(list) ~= "string" then
		return false
	end
	local bytes = #list
	for _, value in deps do
		local kind = type(value)
		if kind == "string" then
			bytes += #(value :: string)
		elseif kind ~= "number" and kind ~= "boolean" then
			return false
		end
	end
	return bytes <= MAX_ROW_BYTES
end

local function release(window: { [string]: Entry }, list: string)
	for id, entry in window do
		if entry.list == list then
			window[id] = nil
		end
	end
end

-- The row and its pure children make fresh tables from scalar props. Seal
-- even nested styles and messages before exposing the first result.
local function seal(tree: unknown)
	if type(tree) == "table" then
		for _, value in tree do
			seal(value)
		end
		table.freeze(tree)
	end
end

local function reused_row(props: Props, item: Conversation, _key: string?, layout: WidthDecision?, below: boolean): Element
	local id = item.id
	local list = props.list_id
	-- Read once, even for a lazy source. Only the selection of this row
	-- matters. Never retain the input table or a provider proxy.
	local deps: Dependencies = {
		below = if layout then below else nil, id = id, name = item.name, preview = item.preview, time = item.time,
		unread = item.unread, online = item.online, avatar = item.avatar,
		color = item.color, mine = item.mine, draft = item.draft, verified = item.verified,
		selected = if props.selected == id then id else nil,
		action = props.action, event = props.event, to = props.to,
	}
	if calls == WINDOW then
		previous, current = current, previous
		table.clear(current)
		calls = 0
	end
	calls += 1
	local entry = current[id] or previous[id]
	if entry and entry.list == list and same(entry.deps, deps) then
		misses = 0
		if entry.tree then
			current[id] = entry
			-- Reuse the frozen children within a band, but never report
			-- a previous width, input channel or owner call site.
			if deps.time and layout then
				local fresh = table.clone(entry.tree :: Element & { layout: WidthDecision? })
				fresh.layout = layout
				return table.freeze(fresh)
			end
			return entry.tree
		end
	else
		misses = math.min(misses + 1, 2 * WINDOW + 1)
	end
	local tree = row(deps, deps, nil, layout, below)
	if not cacheable(deps, list) then
		return tree
	end
	-- After two windows with no repeat, remember only the private scalar
	-- snapshot. A repeat promotes a freshly built row, never an exposed one.
	if misses > 2 * WINDOW then
		current[id] = { deps = deps, list = list }
		return tree
	end
	seal(tree)
	current[id] = { deps = deps, tree = tree, list = list }
	return tree
end

return component {
	title = "Conversation List",
	category = "Messaging",
	icon = "messages-square",
	description = "Conversations with people, one row each: avatar with an online or offline dot, name, time of the last message, a preview line and the unread count; the open one is highlighted.",
	when = "The left column of a messaging app, beside a `contact-header`, a `message-thread` and a `composer`. For an inbox of mail use `mail-row`; for chats with agents use `t3-sessions`. Needs the `messaging` Cargo feature (on in the starter app).",
	props = {
		["conversations"] = "the rows: { id, name, preview?, time? (already formatted, \"9:41\", \"Tue\"), unread? (a count), online?, avatar? (an image file), color?, mine? (the last message is yours: \"You: \" before it), draft? (the preview is an unsent draft), verified? (a shield after the name) }",
		["list_id"] = "for large inboxes in a bounded parent, a unique ui.list id. The list owns scrolling and builds only the requested rows",
		["reuse_rows"] = "with list_id, reuse frozen rows when all scalar inputs match. Requires pure avatar and count-bubble components",
		["adaptive_time"] = "publish the pane width rule for timed rows independently of selection. Below the inline minimum, place time under the name. Pending measurement stays inline",
		["pane_width"] = "optional fixed pane width in points for adaptive_time",
		["measured_width"] = "last measured pane width in points when pane_width is absent",
		["action"] = "optional public action name for selection. Exposes each conversation id to view readers. Use unique, opaque ids",
		["selected"] = "the id of the open conversation",
		["event"] = "key of the message a click sends, default \"select\": { select = id }",
		["empty"] = "text shown when there are no conversations (default \"No conversations yet\")",
		["to"] = "mod to send clicks to, if not the drawing one",
	},
	styles = {
		[".conversation-list"] = { gap = 2 },
		[".conversation-list-row"] = { padding = { 8, 10 }, gap = 10, radius = 10 },
		[".conversation-list-row:hover"] = { background = "list-hover" },
		[".conversation-list-row:selected"] = { background = "accent/12" },
		[".conversation-list-body"] = { gap = 2 },
		[".conversation-list-line"] = { gap = 6 },
		[".conversation-list-name"] = { weight = "medium" },
		[".conversation-list-name-unread"] = { weight = "bold" },
		[".conversation-list-verified"] = { color = "success" },
		[".conversation-list-time"] = { color = "muted-foreground", size = "small" },
		[".conversation-list-time-unread"] = { color = "accent", weight = "medium" },
		[".conversation-list-preview"] = { color = "muted-foreground" },
		[".conversation-list-draft"] = { color = "warning" },
		[".conversation-list-presence"] = { radius = 999, border = "all", border_color = "background", background = "muted-foreground/50" },
		[".conversation-list-online"] = { background = "success" },
		[".conversation-list-empty"] = { color = "muted-foreground", padding = 16 },
	},
	example = {
		selected = "ana",
		conversations = {
			{ id = "ana", name = "Ana Souza", preview = "See you at the station at nine", time = "9:41", online = true, verified = true },
			{ id = "kenji", name = "Kenji Mori", preview = "I sent the photos from Saturday", time = "Tue", unread = 3 },
			{ id = "lea", name = "Léa Martin", preview = "Thanks, that works for me", time = "Mon", mine = true, online = true },
		},
	},
	usage = [[local conversation_list = use "conversation-list"

ui.column { scroll = true, grow = true,
	conversation_list {
		conversations = state.conversations, -- { id, name, preview, time, unread, online }
		selected = state.open,
	},
}
-- update: msg.select is the id of the conversation to open.]],

	build = function(props: Props)
		local conversations = props.conversations or {}
		if #conversations == 0 then
			if props.list_id then
				release(previous, props.list_id)
				release(current, props.list_id)
			end
			return ui.column {
				class = "conversation-list",
				ui.text { props.empty or "No conversations yet", class = "conversation-list-empty" },
			}
		end
		local layout = if props.adaptive_time then ui.width_decision {
			feature = "time_inline",
			public = true,
			minimum = TIME_BELOW_MINIMUM,
			constant = "TIME_BELOW_MINIMUM",
			prop = props.pane_width,
			measured = props.measured_width,
			unknown_shown = true,
		} else nil
		local below = if layout then not layout.shown else false
		if props.list_id then
			local build_row: (Props, Conversation, string?, WidthDecision?, boolean) -> Element = if props.reuse_rows then reused_row else row
			return ui.list {
				id = props.list_id,
				grow = true,
				count = #conversations,
				row_height = if below then 84 else 64,
				row = function(index)
					-- Rows can arrive out of order or be rebuilt after eviction.
					-- Selection and named clicks follow the conversation id.
					return build_row(props, conversations[index], nil, layout, below)
				end,
			}
		end
		local rows: { Element } = {}
		local seen: { [string]: boolean } = {}
		for _, item in conversations do
			-- An inspectable layout alone must not expose an id in the row key.
			local key = if layout and not props.action then nil else key_for("c", item.id, seen)
			table.insert(rows, row(props, item, key, layout, below))
		end
		return ui.column { class = "conversation-list", table.unpack(rows) }
	end,
}
