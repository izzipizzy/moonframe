-- The transcript is local. Only the current provider response can offer an
-- approval, and only for the target that requested the review.
local LABELS = {
	user = "You", prompt = "You", answer = "Explanation", preview = "Proposed", applied = "Applied",
	declined = "Rejected", undone = "Undone", error = "Couldn’t complete", stale = "Expired",
}
local TONES: { [string]: Tone } = {
	user = "muted", prompt = "muted", answer = "accent", preview = "accent", applied = "success",
	declined = "muted", undone = "success", error = "danger", stale = "warning",
}

local function action(state: any, name: string): SemanticAction
	return { action = "studio." .. name, id = state.app }
end

local function transcript(state: any)
	local entries: { Element } = {}
	local history = state.history
	local recent = {}
	for _, event in state.events do
		if history or event.app == state.app then
			table.insert(recent, event)
		end
	end
	for i, event in recent do
		if history or i > #recent - 12 then
			local user = event.kind == "user" or event.kind == "prompt"
			local context = if event.app == "files" then "Explorer" else "Inbox"
			table.insert(entries, ui.column {
				style = {
					background = if user and not history then "accent/8" else nil,
					padding = if user and not history then 10 else 0, gap = 4, radius = 10,
				},
				ui.row {
					align = "center", gap = "small",
					ui.text {
						LABELS[event.kind] or "Studio", size = "small", weight = "semibold",
						tone = TONES[event.kind],
					},
					ui.spacer(),
					ui.text { `{event.id} · {event.width} pt`, tone = "muted", size = "small", truncate = true },
				},
				history and ui.text { context, size = "small", tone = "muted" },
				ui.text { event.text, copy = event.text, style = { line_height = 1.45 } },
			})
		end
	end
	if #entries == 0 then
		local files = state.app == "files"
		local item = if files then "main.rs" else "Map legend"
		local detail = if files then "file sizes" else "message times"
		table.insert(entries, ui.column {
			style = { padding = { 18, 2 }, gap = 8 },
			ui.icon { name = "messages-square", size = "title", tone = "accent" },
			ui.text { if history then "No activity yet" else "Ask about this layout", weight = "semibold", size = "large" },
			ui.text {
				if history then "Requests and reviews will appear here."
				elseif state.id == "" then `Open or inspect {item}. Ask why {detail} disappear, then preview a change.`
				else `Ask why {detail} disappear or describe a different layout. You can review the Luau before it changes.`,
				tone = "muted", style = { line_height = 1.5 },
			},
		})
	end
	return ui.column {
		key = if history then "activity" else "conversation",
		grow = true, scroll = true, follow = true, scroll_end = state.serial,
		style = { padding = 16, gap = 16 },
		table.unpack(entries),
	}
end

-- A line diff over the two short modules emitted by the closed row grammar.
-- Match the longest common subsequence so moving a branch doesn't mark the
-- unchanged title and detail definitions as replacements.
local function diff(before: string, after: string, full: boolean)
	local old, new = string.split(before, "\n"), string.split(after, "\n")
	local lengths: { { number } } = {}
	for i = #old + 1, 1, -1 do
		local row: { number } = table.create(#new + 1, 0)
		lengths[i] = row
		if i <= #old then
			for j = #new, 1, -1 do
				row[j] = if old[i] == new[j] then 1 + lengths[i + 1][j + 1]
					else math.max(lengths[i + 1][j], row[j + 1])
			end
		end
	end
	local lines: { Element } = {}
	local i, j, skipped = 1, 1, 0
	while i <= #old or j <= #new do
		local marker, code, tone, background = " ", "", "muted", nil
		if old[i] == new[j] then
			code = old[i]
			i += 1
			j += 1
			if not full then
				skipped += 1
				continue
			end
		elseif j > #new or (i <= #old and lengths[i + 1][j] >= lengths[i][j + 1]) then
			marker, code, tone, background = "−", old[i], "danger", "danger/8"
			i += 1
		else
			marker, code, tone, background = "+", new[j], "success", "success/8"
			j += 1
		end
		if skipped > 0 then
			table.insert(lines, ui.text {
				`⋯  {skipped} unchanged`, size = "small", tone = "muted", style = { padding = 4 },
			})
			skipped = 0
		end
		local display = string.gsub(code, "\t", "  ")
		table.insert(lines, ui.text {
			`{marker} {display}`, tone = tone :: Tone, copy = code,
			style = { font = "mono", size = 11, line_height = 1.45, background = background, padding = { 2, 4 } },
		})
	end
	return ui.column { gap = "none", table.unpack(lines) }
end

local function review(state: any, studio: any)
	local name = if state.app == "files" then "file-line.luau" else "message-line.luau"
	local reverse = studio.reverse
	local source = ui.memo("studio-diff", { studio.before, studio.after, state.full }, function()
		return diff(studio.before, studio.after, state.full)
	end)
	return ui.column {
		grow = true, gap = "none",
		ui.column {
			scroll = true, grow = true, key = "review", scroll_to = { y = 0, seq = studio.seq },
			style = { padding = 14, gap = 12 },
			ui.text { if reverse then "Review undo" else "Review change", size = "large", weight = "semibold" },
			ui.text { studio.answer, style = { line_height = 1.45 } },
			ui.row {
				align = "center", gap = "small",
				ui.icon { name = "file-diff", tone = "muted" },
				ui.text { name, style = { font = "mono", size = 12 }, weight = "medium" },
				ui.spacer(),
				ui.button {
					if state.full then "Changes only" else "Full diff", variant = "ghost", small = true,
					msg = { full = true }, semantic = action(state, "diff"),
				},
			},
			source,
		},
		ui.column {
			shrink = false, border = "top", style = { padding = 14, gap = 10 },
			ui.text {
				if reverse then "Restore the previous row source and keep your current work."
				else "Changes every row in this pane. Your selection and drafts stay in place.",
				tone = "muted", size = "small",
			},
			ui.row {
				align = "center",
				ui.button {
					"Reject", variant = "outline", semantic = action(state, "decline"),
					msg = { decline = true, ticket = state.ticket },
				},
				ui.spacer(),
				ui.button {
					if reverse then "Approve undo" else "Approve change", icon = "check", variant = "primary",
					semantic = action(state, "approve"), msg = { approve = true, ticket = state.ticket },
				},
			},
		},
	}
end

local function composer(state: any, studio: any)
	local unavailable = not studio.mode or state.id == "" or state.pending ~= nil
	local model = studio.mode == "model"
	local prompts: { string } = {}
	for _, event in state.events do
		if event.app == state.app and event.kind == "prompt" then
			table.insert(prompts, event.text)
		end
	end
	return ui.column {
		border = "top", shrink = false, style = { padding = 14, gap = 10 },
		state.pending and ui.text { "Waiting for Studio…", tone = "accent", size = "small" },
		ui.row {
			align = "center", gap = "small",
			ui.button {
				"Why?", icon = "circle-help", small = true, variant = "outline", disabled = unavailable,
				msg = { why = true }, semantic = action(state, "why"),
				tooltip = "Explain the current width rule",
			},
			ui.button {
				"Stack when narrow", icon = "arrow-down-to-line", small = true, variant = "outline",
				disabled = unavailable, msg = { adapt = true }, semantic = action(state, "adapt"),
				tooltip = if state.app == "files" then "Always show sizes, below the filename when narrow"
					else "Always show times, below the subject when narrow",
			},
		},
		ui.input {
			id = "request", value = state.request, multiline = true, rows = 3, max_rows = 6, enter = "submit",
			placeholder = if state.id == "" then "Open or inspect a row…" else "Ask why or describe a change…",
			history = prompts, change = { request = true }, submit = if unavailable then nil else { send = true },
		},
		ui.row {
			align = "center",
			ui.column {
				grow = true,
				ui.text {
					if not studio.mode then "Waiting for provider"
					elseif model then "Edits share your prompt, width and rule with the configured model."
					else "Local rules only · No AI",
					size = "small", tone = "muted",
				},
			},
			ui.button {
				"Send", icon = "send-horizontal", variant = "primary",
				msg = { send = true }, semantic = action(state, "send"),
				disabled = unavailable or not string.find(state.request, "%S"),
			},
		},
	}
end

return component {
	title = "Studio conversation",
	build = function(props: any)
		if not props or not props.state then
			return ui.text { "Open Live Studio to start a conversation.", tone = "muted" }
		end
		local state, studio = props.state, props.studio
		local history = state.history
		local reviewing = not history and props.candidate ~= nil
		return ui.column {
			width = 364, shrink = false, gap = "none", border = "left", surface = "sidebar",
			ui.row {
				align = "center", shrink = false, style = { padding = { 14, 14, 8, 14 }, gap = 8 },
				ui.icon { name = if history then "history" else "message-square-text", tone = "accent" },
				ui.text { if history then "History" else "Studio chat", weight = "semibold" },
				studio.mode and ui.badge { if studio.mode == "model" then "Model" else "Local", tone = "accent" },
				ui.spacer(),
				ui.button {
					if history then "Back" else "History", small = true, variant = "ghost",
					msg = { history = true }, semantic = action(state, "history"),
				},
			},
			ui.row {
				align = "center", border = "bottom", shrink = false, style = { padding = { 0, 14, 12, 14 } },
				ui.text {
					if history then "Last 64 events across both panes"
					elseif state.id == "" then "Open or inspect a row"
					else `{state.id}  ·  {state.width} pt`, tone = "muted", size = "small", truncate = true,
				},
			},
			if reviewing then review(state, studio) else transcript(state),
			not history and not reviewing and composer(state, studio),
		}
	end,
}
