-- Work belongs to the shell. Only a row's presentation lives in the two
-- editable components. Reloading either one carries the latest work forward.
local chat = use "chat"
local inspector = use "inspector"
local playground = use "playground"
local records = use "studio-data"
local workspace = use "workspace"

local DEFAULT = { layout = "hide", minimum = 240, weight = "normal", tone = "muted", gap = 4 }
local PROMPTS = {
	files = {
		why = "Why did the file size disappear?",
		adapt = "Always show file sizes. Move them below the filename when the sidebar is narrow.",
	},
	inbox = {
		why = "Why did the message time disappear?",
		adapt = "Always show message times. Move them below the subject when the sidebar is narrow.",
	},
}

type Target = { app: string, id: string, width: number }
type Pending = { app: string, id: string, width: number, op: string, stale: boolean? }
type State = {
	app: string, id: string, opened: string, width: number, inspecting: boolean?, notice: string?,
	selections: { [string]: string }, open: { [string]: boolean },
	query: string, queries: { [string]: string }, find: boolean?, cursor: number?,
	draft: string, drafts: { [string]: string },
	playWidth: number, theme: string, edit: typeof(DEFAULT)?,
	request: string, requests: { [string]: string },
	pending: Pending?, ticket: string?, history: boolean, full: boolean?, seq: number?,
	events: { any }, serial: number,
}

local function init(previous: State?, _props: any, restored: boolean): State
	if previous then
		previous.opened = previous.opened or previous.id
		previous.inspecting, previous.notice = nil, nil
		-- A saved session cannot carry authority into a new host process.
		if restored then
			previous.pending, previous.ticket, previous.seq = nil, nil, nil
		end
		return previous
	end
	return {
		app = "files", id = "", opened = "", width = 239,
		selections = {}, open = {}, query = "", queries = {}, draft = "", drafts = {},
		playWidth = 239, theme = "dark", request = "", requests = {},
		history = false, events = {}, serial = 0,
	}
end

-- A bounded transcript of actual requests and replies. Never retain a
-- reusable approval in history or send conversation or editor state back.
local function record(state: State, target: Target, kind: string, text: string)
	state.serial += 1
	table.insert(state.events, {
		kind = kind, text = text, app = target.app, id = target.id, width = target.width,
	})
	if #state.events > 64 then
		table.remove(state.events, 1)
	end
end

local function invalidate(state: State)
	if state.pending then
		state.pending.stale = true
	end
	if state.ticket then
		state.ticket = nil
		record(state, state, "stale", "Review expired. Preview again for the current row and settings.")
	end
end

local function receive(state: State, reply: any)
	if not reply or (reply.seq and state.seq and reply.seq <= state.seq) then
		return
	end
	local restarted = state.seq ~= nil
	state.seq = reply.seq
	if reply.phase == "ready" then
		if restarted then
			invalidate(state)
			if state.pending then
				record(state, state.pending, "error", "Studio restarted. Try the request again.")
				state.pending = nil
			end
		end
		return
	end
	local pending = state.pending
	if not pending then
		return
	end
	state.pending = nil
	if reply.phase == "preview" then
		if pending.stale or reply.app ~= pending.app or pending.app ~= state.app
			or pending.id ~= state.id or pending.width ~= state.width then
			record(state, pending, "stale", "The target changed during preview. Request a fresh review.")
			return
		end
		if not reply.ticket or not reply.sample or not reply.candidate or not reply.before or not reply.after then
			record(state, pending, "error", "Incomplete review. No change was authorized.")
			return
		end
		state.ticket, state.full = reply.ticket, false
		state.edit = table.clone(reply.candidate)
		if pending.op == "sample" then
			return
		end
	end
	record(state, pending, reply.phase, reply.answer)
end

local function dispatch(state: State, msg: any): ...any
	if state.id == "" or state.pending or state.inspecting then
		return
	end
	local op, text, request, spec, ticket
	if msg.sample and state.ticket then
		op, ticket = "sample", state.ticket
	elseif msg.approve or msg.decline then
		if not state.ticket or msg.ticket ~= state.ticket then
			return
		end
		ticket = state.ticket
		op = if msg.approve then "approve" else "decline"
		text = if msg.approve then "Approve this change" else "Reject this change"
		state.edit = nil
	elseif msg.undo then
		op, text = "undo", "Preview undo against my current work"
		state.edit = nil
	elseif msg.preview and state.edit then
		op, spec = "preview", state.edit
		text = `Preview properties · {spec.layout} · {spec.minimum} pt · {spec.weight} · {spec.tone} · gap {spec.gap}`
	elseif msg.send or msg.why or msg.adapt then
		local prompts = PROMPTS[state.app]
		request = if msg.why then prompts.why elseif msg.adapt then prompts.adapt else state.request
		if not string.find(request, "%S") then
			return
		end
		if #request > 1024 then
			record(state, state, "error", "Shorten the request to 1,024 bytes or less.")
			return
		end
		if msg.send then
			state.request = ""
		end
		op, text = "ask", request
	else
		return
	end

	-- Consume the ticket before sending, even if the provider later refuses.
	state.ticket, state.history = nil, false
	state.pending = { app = state.app, id = state.id, width = state.width, op = op }
	if text then
		record(state, state, if request then "prompt" else "user", text)
	end
	return state, { { to = "provider:studio", msg = {
		op = op, app = state.app, id = state.id, width = state.width,
		request = request, spec = spec, ticket = ticket,
	} } }
end

-- Inspect never activates a row. Only ordinary clicks and keyboard
-- activation change the reader and select its per-thread draft.
local function selectRow(state: State, id: string)
	if state.id ~= id or state.opened ~= id then
		invalidate(state)
		state.edit = nil
	end
	state.id, state.opened, state.cursor, state.find = id, id, nil, false
	state.draft = if state.app == "inbox" then state.drafts[id] or "" else ""
end

-- The host validates the hit against the current draw. Also check the same
-- filtered and expanded list that the workspace component presents.
local function visible(state: State, id: string): boolean
	local found = false
	records {
		state = state, visible = true,
		render = function(rows)
			for _, row in rows do
				if row.id == id and not row.folder then
					found = true
					break
				end
			end
		end,
	}
	return found
end

local function expireHidden(state: State)
	if state.id ~= "" and not visible(state, state.id) then
		invalidate(state)
		state.id, state.edit = "", nil
		state.notice = "Row hidden. Inspect a visible row."
	end
end

local function inspect(state: State, value: any)
	if type(value) ~= "table" or value.asker ~= "shell" then
		return
	end
	if value.picking == true then
		state.inspecting, state.notice = true, nil
		return
	end
	if not state.inspecting or value.picking ~= false then
		return
	end
	state.inspecting = nil
	local target = value.target
	if value.picked == false then
		state.notice = "No row inspected. Choose a visible file or thread."
	elseif value.picked == true and value.mod == "shell" and type(target) == "table"
		and target.action == "studio.select" and type(target.id) == "string" and visible(state, target.id) then
		invalidate(state)
		state.id, state.edit, state.history = target.id, nil, false
	else
		state.notice = "No layout found. Inspect a visible file or thread."
	end
end

local function update(state: State, msg: any): ...any
	if type(msg) ~= "table" then
		return
	end
	if msg.topic == "app/inspect" then
		inspect(state, msg.value)
		return
	elseif msg.topic == "provider/studio" then
		receive(state, msg.value)
		return
	end
	state.notice, state.inspecting = nil, nil
	if msg.app and msg.app ~= state.app and PROMPTS[msg.app] then
		invalidate(state)
		state.selections[state.app], state.requests[state.app] = state.opened, state.request
		state.queries[state.app] = state.query
		state.query = state.queries[msg.app] or ""
		state.app, state.request, state.edit = msg.app, state.requests[msg.app] or "", nil
		selectRow(state, state.selections[state.app] or "")
		expireHidden(state)
	elseif msg.find then
		state.find = true
	elseif msg.pick then
		selectRow(state, msg.pick)
	elseif msg.cursor then
		state.cursor = msg.cursor
	elseif msg.toggle then
		state.open[msg.toggle] = not state.open[msg.toggle]
		state.cursor = nil
		expireHidden(state)
	elseif msg.query then
		state.query, state.cursor, state.find = msg.value, nil, false
		expireHidden(state)
	elseif msg.draft and state.app == "inbox" and state.opened ~= "" then
		state.draft, state.drafts[state.opened] = msg.value, msg.value
	elseif msg.width and msg.width ~= state.width then
		invalidate(state)
		state.width = math.clamp(msg.width, 180, 420)
		state.playWidth = state.width
	elseif msg.playWidth or msg.theme then
		if state.pending then
			return
		end
		state.playWidth = math.clamp(msg.playWidth or state.playWidth, 180, 420)
		state.theme = msg.theme or state.theme
		if state.ticket then
			return dispatch(state, { sample = true })
		end
	elseif msg.edit or msg.reset then
		invalidate(state)
		state.edit = msg.edit
	elseif msg.request then
		state.request = msg.value
	elseif msg.full then
		state.full = not state.full
	elseif msg.history then
		state.history = not state.history
	else
		return dispatch(state, msg)
	end
end

local function status(state: State)
	return records {
		state = state,
		render = function(_, target: { title: string }?, opened: { title: string }?)
			local prompt = if state.inspecting then "Choose a row in the left pane · Esc to cancel"
				elseif state.notice then state.notice
				elseif target then "Inspecting " .. target.title
				else "Open a row or inspect its layout"
			return ui.column {
				grow = true, gap = "none",
				ui.text { prompt, weight = "medium", tone = if state.inspecting then "accent" else "normal", truncate = true },
				ui.text { if opened then "Open " .. opened.title else "No row open", size = "small", tone = "muted", truncate = true },
			}
		end,
	}
end

local function header(state: State, studio: any)
	local function tab(app: string, label: string, icon: IconName)
		return ui.button {
			label, icon = icon, variant = if app == state.app then "normal" else "ghost",
			msg = { app = app }, semantic = { action = "studio.app", id = app },
		}
	end
	return ui.row {
		align = "center", height = 60, shrink = false, border = "bottom",
		style = { padding = { 0, 16 }, gap = 12 },
		ui.icon { name = "panels-top-left", size = "title", tone = "accent" },
		ui.text { "Live Studio", size = "large", weight = "bold" },
		ui.row {
			gap = "small", style = { background = "muted", padding = 3, radius = 9 },
			tab("files", "Explorer", "folder-tree"),
			tab("inbox", "Inbox", "inbox"),
		},
		status(state),
		ui.button {
			icon = "search", variant = "ghost", tooltip = "Find a row",
			msg = { find = true }, semantic = { action = "studio.find", id = state.app },
		},
		ui.button {
			"Inspect row", icon = "square-dashed-mouse-pointer", command = "inspect-layout",
			variant = "primary", disabled = state.pending ~= nil,
			tooltip = "Inspect a visible file or thread without opening it. Esc cancels.",
		},
		ui.button {
			"Review undo", icon = "undo-2", variant = "outline",
			disabled = not (studio.canUndo and studio.canUndo[state.app]) or state.id == "" or state.pending ~= nil or state.ticket ~= nil,
			msg = { undo = true }, semantic = { action = "studio.undo", id = state.app },
			tooltip = "Preview the previous source against the current selection and drafts",
		},
	}
end

return mod<<State>> {
	window = { size = { width = 1280, height = 840 } },
	subscribe = { "app/inspect", "provider/studio" },
	init = init,
	update = update,
	view = function(state, app)
		local studio = app.studio or {}
		local spec = studio[state.app] or DEFAULT
		local candidate = if state.ticket and studio.ticket == state.ticket then studio.candidate else nil
		local decision = nil
		if spec.layout == "hide" or spec.layout == "adaptive" then
			decision = ui.width_decision {
				feature = if spec.layout == "hide" then "detail" else "inline_detail",
				prop = state.width, minimum = spec.minimum, public = true,
			}
		end
		local props = {
			state = state, studio = studio, spec = spec, edit = state.edit or spec,
			candidate = candidate, decision = decision,
		}
		return ui.column {
			grow = true, gap = "none",
			header(state, studio),
			ui.row {
				grow = true, gap = "none",
				workspace(props),
				ui.column {
					grow = true, scroll = true, style = { padding = 16, gap = 14 },
					inspector(props),
					playground(props),
				},
				chat(props),
			},
		}
	end,
}
