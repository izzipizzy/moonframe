-- A view is ordinary Luau. Board queries select registered sources by name.
-- The provider serves every window. Keep this window's last board in
-- memory only, outside the mod state saved to disk.
local window = string.format("%08x%08x%08x", math.random(0, 0x3fffffff), math.random(0, 0x3fffffff), math.random(0, 0x3fffffff))
local snapshot: any = nil
local metric = use "metric"
local bars = use "bar-chart"

type Card = {
	id: string,
	title: string,
	source: string,
	where: { [string]: string }?,
	group: string?,
	sum: string?,
	distinct: string?,
	columns: { string }?,
	prefix: string?,
	wide: boolean?,
}
type Board = { title: string, cards: { Card } }
type Layout = { order: { string }, widths: { [string]: boolean } }
type State = {
	adding: boolean?,
	reviews: boolean?,
	form: { [string]: string },
	tab: string,
	pins: { string },
	saved: { Card },
	layouts: { [string]: Layout },
	undo: Layout?,
	filter: { source: string, key: string, value: string }?,
	browsing: boolean,
	tracing: boolean?,
	pages: { [string]: number },
}

local boards: { [string]: Board } = {
	comparison = {
		title = "Plan comparison · sample",
		cards = {
			{ id = "actual", title = "Recorded cost", source = "comparison", sum = "cost", prefix = "$" },
			{ id = "quote", title = "Quoted cost", source = "comparison", sum = "quoted", prefix = "$" },
			{ id = "saving", title = "Estimated savings", source = "comparison", sum = "savings", prefix = "$" },
			{ id = "breakdown", title = "Daily comparison in USD", source = "comparison", columns = { "day", "model", "cost", "quoted", "savings" }, wide = true },
			{ id = "daily", title = "Quoted spend by day in USD", source = "comparison", sum = "quoted", group = "day", wide = true },
		},
	},
	repo = {
		title = "Repository pulse",
		cards = {
			{ id = "worktrees", title = "Worktrees", source = "git.worktrees" },
			{ id = "people", title = "Contributors", source = "git.log", distinct = "author" },
			{ id = "changes", title = "Changed files", source = "git.files" },
			{ id = "authors", title = "Commits by author", source = "git.log", group = "author", wide = true },
			{ id = "recent", title = "Latest commits", source = "git.log", columns = { "short", "author", "subject" }, wide = true },
		},
	},
	usage = {
		title = "Agent usage · sample",
		cards = {
			{ id = "cost", title = "Total cost", source = "usage", sum = "cost", prefix = "$" },
			{ id = "requests", title = "Requests", source = "usage", sum = "requests" },
			{ id = "models", title = "Models", source = "usage", distinct = "model" },
			{ id = "daily", title = "Daily spend in USD", source = "usage", group = "day", sum = "cost", wide = true },
			{ id = "split", title = "Spend by model", source = "usage", group = "model", sum = "cost" },
			{ id = "details", title = "Usage records", source = "usage", columns = { "day", "model", "requests", "cost" }, wide = true },
		},
	},
}

local function fieldsOf(spec: any): { string }
	local fields = {}
	for key in spec.fields do
		table.insert(fields, key)
	end
	table.sort(fields)
	return fields
end

-- A registered source is immediately usable, before someone designs a custom view.
local function automatic(name: string, spec: any): Board
	local fields = fieldsOf(spec)
	local cards: { Card } = { { id = "rows", title = "Records", source = name } }
	local group, total
	for _, key in fields do
		if spec.fields[key] == "number" and not total then
			total = key
			table.insert(cards, { id = "total", title = "Total " .. key, source = name, sum = key })
		elseif spec.fields[key] == "text" then
			group = key
		end
	end
	if spec.review then
		table.insert(cards, { id = "decisions", title = "Review decisions", source = name, group = "$review", wide = true })
	elseif group then
		table.insert(cards, { id = "groups", title = (total or "Records") .. " by " .. group, source = name, group = group, sum = total, wide = true })
	end
	table.insert(cards, { id = "records", title = spec.title, source = name, columns = fields, wide = true })
	return { title = spec.title, cards = cards }
end

local function selected(state: State): Board?
	if state.tab == "mine" then
		return { title = "My board", cards = state.saved }
	end
	return boards[state.tab]
end

local function load(state: State, refresh: boolean): { any }
	local sources, seen, sends = {}, {}, {}
	local board = selected(state)
	local function request(name: string)
		if seen[name] then
			return
		end
		seen[name] = true
		if not string.find(name, ".", 1, true) then
			table.insert(sources, name)
		end
	end
	if state.browsing then
		return {
			{ to = "provider:data", msg = { window = window, sources = {} } },
		}
	elseif board then
		for _, card in board.cards do
			request(card.source)
		end
	else
		request(state.tab)
	end
	-- Log selection belongs to the shared Git provider. Never clear another window's history.
	if seen["git.log"] then
		table.insert(sends, { to = "provider:git", msg = { log = 100 } })
	end
	table.insert(sends, { to = "provider:data", msg = { window = window, sources = sources, refresh = refresh } })
	return sends
end

local function syncStatus(sync: any, network: boolean): string
	local parts: { string } = {}
	if sync.failed then
		table.insert(parts, "Last read failed")
	end
	if sync.checked then
		local mode = if sync.mode == "derived" then "Computed locally" elseif sync.mode == "unchanged" then "HTTP 304" elseif sync.mode == "reused" then "Selection reused" elseif sync.mode == "delta" then "Delta" else "Snapshot"
		table.insert(parts, mode .. " · checked " .. sync.checked)
		table.insert(parts, `v{sync.revision} · changed {sync.changed}`)
	elseif not sync.failed then
		table.insert(parts, "No saved data")
	end
	if sync.outdated then
		table.insert(parts, "Inputs changed")
	end
	if network then
		local bytes = sync.bytes or 0
		local size = if bytes < 1024 then `{bytes} B` else string.format("%.1f KiB", bytes / 1024)
		local count = sync.requests or 0
		table.insert(parts, `{count} {if count == 1 then "request" else "requests"} · {size}`)
	end
	return table.concat(parts, "     /     ")
end

local function query(app: App, name: string): any
	local provider, field = string.match(name, "^(%w+)%.([%w_]+)$")
	if provider and field then
		local data = app[provider]
		if data and (data.available == false or data.repository == false) then
			return { error = data.reason or "Open Studio from a Git repository" }
		end
		return { rows = data and data[field] }
	end
	local data = snapshot
	local run = app.providers and app.providers.data
	if run and run.state == "stopped" then
		return { error = run.reason or "Data provider stopped. Check Python 3 is installed." }
	end
	if data and data.error then
		return { error = data.error }
	end
	return data and data.results[name] or {}
end

local function matches(row: any, where: { [string]: string }?): boolean
	if where then
		for key, value in where do
			if tostring(row[key]) ~= value then
				return false
			end
		end
	end
	return true
end

local function valueOf(row: any, key: string?): number
	if not key then
		return 1
	end
	return tonumber(row[key]) or 0
end

local function number(value: number): string
	return if value % 1 == 0 then tostring(value) else string.format("%.2f", value)
end

local function caption(text: string)
	return ui.text { text, class = "caption", truncate = true, wrap = false }
end

local function display(value: any): string
	if value == nil then
		return "·"
	elseif type(value) == "number" then
		return string.format("%.12g", value)
	end
	return tostring(value)
end

local function grid(card: Card, columns: { string }, rows: { any }, page: number, positions: { number }, result: any)
	local items: { Element } = {}
	local function line(row: any, index: number?)
		local cells: { Element } = {}
		for _, key in columns do
			local value = if not row then key else display(row[key])
			local cell = ui.text { value, tooltip = value, wrap = false, truncate = true, class = if row then "cell" else "caption" }
			table.insert(cells, ui.column { width = 0, grow = true, style = { clip = true }, cell })
		end
		if result.mode == "derived" or result.review then
			local action = if index then ui.button {
				label = "Trace", icon = "git-fork", small = true, variant = "ghost",
				disabled = result.error ~= nil or result.updating == true,
				msg = { trace = { source = card.source, revision = result.revision, row = positions[index] } },
			} else caption("Lineage")
			table.insert(cells, ui.row { width = 88, action })
		end
		return ui.row { class = "record", align = "center", table.unpack(cells) }
	end
	table.insert(items, line(nil, nil))
	local current = math.min(page, math.ceil(#rows / 6))
	for i = (current - 1) * 6 + 1, math.min(current * 6, #rows) do
		table.insert(items, line(rows[i], i))
	end
	if #rows > 6 then
		table.insert(items, ui.row {
			align = "center",
			caption(`{current} / {math.ceil(#rows / 6)}`),
			ui.spacer(),
			ui.button { icon = "chevron-left", variant = "ghost", disabled = current <= 1, msg = { grid = card.id, page = current - 1 } },
			ui.button { icon = "chevron-right", variant = "ghost", disabled = current * 6 >= #rows, msg = { grid = card.id, page = current + 1 } },
		})
	end
	return ui.column { gap = "none", table.unpack(items) }
end

local function chart(card: Card, rows: { any }, group: string)
	local keys, totals = {}, {}
	for _, row in rows do
		local key = tostring(row[group])
		if not totals[key] then
			table.insert(keys, key)
			totals[key] = 0
		end
		totals[key] += valueOf(row, card.sum)
	end
	if #keys > 8 then
		table.sort(keys, function(a, b)
			return totals[a] > totals[b]
		end)
	end
	local buckets = {}
	local peak = 0
	local filters: { Element } = {}
	for i = 1, math.min(#keys, 8) do
		local key = keys[i]
		local label = if #key <= 18 then key else string.match(key, "^%S+") or key
		if #label > 18 then
			local cut = utf8.offset(label, 14)
			if cut then
				label = string.sub(label, 1, cut - 1) .. "…"
			end
		end
		local filter = { source = card.source, key = group, value = key }
		if totals[key] < 0 then
			return caption("Bar charts require nonnegative totals")
		end
		peak = math.max(peak, totals[key])
		table.insert(buckets, { values = { totals[key] }, label = label, tooltip = key .. " · " .. number(totals[key]), msg = { filter = filter } })
		table.insert(filters, ui.button { label = label .. "  " .. number(totals[key]), small = true, variant = "outline", tooltip = key, msg = { filter = filter } })
	end
	return ui.column {
		bars { buckets = buckets, grow = true, bar = 40, height = 115, ticks = if card.sum then 4 else math.clamp(peak, 1, 4), axis = true, series = { { name = card.title, tone = "accent" } }, legend = false },
		ui.row { align = "center", wrap = true, table.unpack(filters) },
		if #keys > 8 then caption("Top 8 groups") else nil,
	}
end

local function content(card: Card, result: any, state: State)
	if not result.rows then
		return caption(result.error or "Loading…")
	end
	if card.group == "$review" then
		if not result.review or not result.review.allowed then
			return caption("Open the source to enable on-device review")
		elseif result.review.error or result.updating or result.error then
			return caption(result.review.error or result.error or "Refreshing…")
		end
	end
	local rows, unique, total = {}, {}, 0
	local positions: { number } = {}
	local filter = state.filter
	for index, row in result.rows do
		if (card.group ~= "$review" or row["$review"]) and matches(row, card.where) and (not filter or filter.source ~= card.source or filter.key == card.group or tostring(row[filter.key]) == filter.value) then
			if card.sum and row[card.sum] == nil then
				return caption("Incomplete data · missing " .. card.sum)
			end
			table.insert(rows, row)
			if card.columns then
				table.insert(positions, index)
			end
			total += valueOf(row, card.sum)
			if card.distinct and row[card.distinct] ~= nil then
				unique[row[card.distinct]] = true
			end
		end
	end
	if #rows == 0 and (card.columns or card.group) then
		return caption("No matching rows")
	elseif card.columns then
		return grid(card, card.columns, rows, state.pages[card.id] or 1, positions, result)
	elseif card.group then
		return chart(card, rows, card.group)
	end
	if card.distinct then
		total = 0
		for _ in unique do
			total += 1
		end
	end
	local value = if card.prefix then card.prefix .. string.format("%.2f", total) else number(total)
	return metric { label = card.title, value = value, size = "hero" }
end

local function layoutFor(state: State): Layout
	return state.layouts[state.tab] or { order = {}, widths = {} }
end

-- Export the definition only. Rows, paths, query results and credentials stay behind.
local function literal(value: any): string
	if type(value) == "string" then
		return string.format("%q", value)
	elseif type(value) ~= "table" then
		return tostring(value)
	end
	local parts = {}
	for k, v in value do
		local key = if type(k) == "string" then "[" .. literal(k) .. "] = " else ""
		table.insert(parts, key .. literal(v))
	end
	return "{ " .. table.concat(parts, ", ") .. " }"
end

local function pinButton(state: State, card: Card)
	local sources, count = {}, 0
	for _, saved in state.saved do
		if saved.id == card.id then
			return ui.button { icon = "pin-off", small = true, variant = "ghost", tooltip = "Remove from My board", msg = { remove = card.id } }
		end
		if not sources[saved.source] and not string.find(saved.source, ".", 1, true) then
			sources[saved.source] = true
			count += 1
		end
	end
	local full = #state.saved >= 12 or (count >= 4 and not sources[card.source] and not string.find(card.source, ".", 1, true))
	return ui.button {
		icon = "pin", small = true, variant = "ghost", disabled = full, msg = { pin = card },
		tooltip = if full then "My board holds 12 cards and four external sources" else "Pin to My board",
	}
end

local function renderCards(board: Board, state: State, app: App)
	local layout = layoutFor(state)
	local cards, order, byId, results = {}, {}, {}, {}
	for _, card in board.cards do
		byId[card.id] = card
	end
	for _, id in layout.order do
		if byId[id] then
			table.insert(cards, byId[id])
			byId[id] = nil
		end
	end
	for _, card in board.cards do
		if byId[card.id] then
			table.insert(cards, card)
		end
	end
	for _, card in cards do
		table.insert(order, card.id)
	end
	local exported = {}
	local lines: { Element } = {}
	local line: { Element } = {}
	local function flush()
		if #line > 0 then
			table.insert(lines, ui.row { align = "stretch", class = "strip", table.unpack(line) })
			line = {}
		end
	end
	for _, card in cards do
		local wide = layout.widths[card.id]
		if wide == nil then
			wide = card.wide
		end
		if wide then
			flush()
		end
		local definition = table.clone(card)
		definition.wide = wide
		table.insert(exported, literal(definition))
		if state.tab ~= "mine" then
			definition.id = state.tab .. "/" .. card.id
		end
		local result = results[card.source] or query(app, card.source)
		results[card.source] = result
		local label = if card.group or card.columns then card.title elseif card.source == "usage" then "Sample CSV" else card.source
		local head = ui.row {
			align = "center",
			ui.row { grow = true, align = "center", carry = card.id, carry_label = card.title, cursor = "pointer",
				ui.icon { name = "grip-vertical", size = "small" }, ui.text { label, weight = "medium", truncate = true, wrap = false } },
			if result.updating then caption("Refreshing…") elseif result.updated then caption(result.updated) else nil,
			pinButton(state, definition),
			ui.button { icon = if wide then "minimize-2" else "maximize-2", small = true, variant = "ghost", tooltip = if wide then "Share row" else "Full width", msg = { resize = card.id, wide = not wide } },
		}
		table.insert(line, ui.column {
			class = "card", width = 0, grow = true, accept = { target = card.id, order = order },
			head,
			if state.tab == "mine" and result.review and result.review.allowed then caption(`AI review · {result.review.model} · {result.review.used} of {result.review.daily} calls today`) else nil,
			if result.acquisition then caption(`Agent · {result.acquisition.destination} · {result.acquisition.used} of {result.acquisition.daily} calls today`) else nil,
			if result.error and result.rows then caption("Last good data · " .. result.error) else nil,
			content(card, result, state),
		})
		if wide or #line == 3 then
			flush()
		end
	end
	flush()
	if #cards == 0 then
		table.insert(lines, ui.column { class = "card", ui.text "Pin a card from any tab to combine sources here.", ui.button { label = "Browse sources", msg = "sources" } })
	end
	return ui.column { class = "strip", shrink = false, table.unpack(lines) }, "{\n  " .. table.concat(exported, ",\n  ") .. "\n}"
end

local function inputSummary(name: string, catalog: any)
	local names: { string } = {}
	local seen = {}
	local function visit(key: string)
		if seen[key] or not catalog[key] then
			return
		end
		seen[key] = true
		local spec = catalog[key]
		if spec.parents then
			for _, parent in spec.parents do
				visit(parent)
			end
		else
			local sync = spec.sync
			local status = if sync.failed then "read failed" else sync.checked or "waiting"
			table.insert(names, `{key} ({spec.kind}) · {status}`)
		end
	end
	visit(name)
	return caption("Local inputs    /    " .. table.concat(names, "    /    "))
end

local function inspector(trace: any, catalog: any)
	local items: { Element } = {
		ui.row {
			align = "center",
			ui.text { "Row lineage", size = "title", weight = "semibold" },
			ui.spacer(),
			ui.button { label = "Back to board", icon = "arrow-left", variant = "outline", msg = "back" },
		},
	}
	if not trace or trace.error then
		table.insert(items, caption(if trace then trace.error else "Reading the saved inputs…"))
	else
		for _, step in trace.steps do
			local spec = catalog[step.source]
			local values: { string } = {}
			local formulas: { string } = {}
			for _, field in fieldsOf(spec) do
				local value = display(step.values[field])
				table.insert(values, `{field}  {value}`)
				local formula = step.formulas and step.formulas[field]
				if formula and string.find(formula, "(", 1, true) then
					table.insert(formulas, `{field} = {formula}`)
				end
			end
			local label = if step.operation then step.operation else string.upper(step.kind) .. " input"
			table.insert(items, ui.column {
				class = "card",
				ui.row {
					align = "center",
					ui.text { step.source, weight = "semibold" },
					caption(`Row {step.row} · v{step.revision}`),
					ui.spacer(),
					caption(label),
				},
				ui.text { table.concat(values, "      /      ") },
				if #formulas > 0 then ui.text { table.concat(formulas, "    ·    "), style = { font = "mono", color = "accent" } } else nil,
				if step.unmatched then caption("No matching record in " .. step.unmatched) else nil,
				if step.review and step.review.verdict then ui.text {
					`AI review · {step.review.verdict} · {step.review.reason}`,
				} else nil,
				if step.review and step.review.override then caption("Manual decision · " .. step.review.override) else nil,
				if spec.activity and #spec.activity > 0 then caption("Recent activity\n" .. table.concat(spec.activity, "\n")) else nil,
				caption(syncStatus(spec.sync, step.kind == "https" or step.kind == "mcp" or step.kind == "browser" or step.kind == "agent" or step.kind == "session")),
			})
		end
	end
	return ui.column { class = "strip", table.unpack(items) }
end

local function input(id: string, hint: string, value: string?, multiline: boolean?)
	return ui.input {
		id = id, value = value or "", placeholder = hint, change = id, grow = true,
		multiline = multiline, rows = if multiline then 5 else nil,
	}
end

-- Send privileged button actions directly. The update handler also
-- receives inter-mod messages and cannot authenticate their sender.
local function connectionPanel(state: State, data: any)
	local rows: { Element } = {}
	if state.adding then
		table.insert(rows, ui.column {
			class = "card",
			ui.text { "New read-only source", weight = "semibold" },
			caption("Paste one named JSON connector below or draft one on this Mac. Do not paste credentials."),
			ui.row {
				input("name", "Source identifier", state.form.name),
				input("url", "https://service.example/data", state.form.url),
				input("resource", "Resource URI for MCP", state.form.resource),
			},
			ui.row {
				input("description", "Describe the adapter and columns, e.g. HTTPS array with title and price", state.form.description),
				ui.button { to = "provider:data", label = "Draft locally", icon = "sparkles", variant = "outline", disabled = data.running ~= nil,
					msg = { assistant = { draft = { description = state.form.description or "", name = state.form.name or "",
						url = state.form.url or "", resource = state.form.resource or "" } } } },
			},
			caption("Drafting uses Apple Intelligence once per click. Only the description goes to the model. Limit 10 drafts per day."),
			if data.proposal then ui.row {
				ui.button { label = "Load proposed JSON", msg = { proposal = data.proposal } },
			} else nil,
			ui.row { input("manifest", "Connector JSON", state.form.manifest, true) },
			ui.row {
				ui.button { to = "provider:data", label = "Save for review", variant = "primary", msg = { install = state.form.manifest or "" } },
				ui.button { label = "Cancel", variant = "ghost", msg = "add" },
			},
		})
	end
	if data.notice then
		table.insert(rows, caption(data.notice))
	end
	if data.model_error then
		table.insert(rows, caption(data.model_error))
	elseif data.running == "@draft" then
		table.insert(rows, caption("Drafting a connector on this Mac…"))
	end
	for _, shared in data.shared or {} do
		table.insert(rows, ui.row {
			class = "card", align = "center",
			ui.column {
				grow = true,
				ui.text { shared.title, weight = "semibold" },
				caption("Shared on this computer · " .. shared.app .. " / " .. shared.dataset),
			},
			ui.button { to = "provider:data", label = "Add for review", variant = "outline", msg = { install = shared.manifest } },
		})
	end
	for key, item in data.packages or {} do
		if item.error then
			table.insert(rows, caption(key .. " · " .. item.error))
		else
			local policy = item.acquisition
			local target = item.target .. (if item.resource then "  /  " .. item.resource else if item.table then "  /  table " .. tostring(item.table) else "")
			table.insert(rows, ui.column {
				class = "card",
				ui.row {
					ui.text { item.title, weight = "semibold" }, caption(item.kind .. " · " .. key), ui.spacer(),
					ui.button {
						label = if item.allowed then "Revoke read" else "Allow read",
						variant = if item.allowed then "outline" else "primary",
						to = "provider:data", msg = { grant = key, allow = not item.allowed, fingerprint = item.fingerprint },
					},
				},
				ui.text { target },
				if item.key then caption("JSON array · " .. item.key) else nil,
				caption(`Read on open · reuse for {item.ttl}s · save locally · {table.concat(item.fields, ", ")}`),
				if item.kind == "session" then caption("Signed-in browser · runs page scripts in a dedicated profile") else nil,
				if item.resources and item.resources ~= "" then caption("Additional resource origins · " .. item.resources) else nil,
				if item.program then ui.column {
					caption("Sandboxed Luau transform"),
					ui.text { item.program, style = { font = "mono" } },
				} else nil,
				if item.action then caption("Optional POST · confirm each record separately · " .. item.action) else nil,
				if policy then ui.column {
					ui.row {
						align = "center", ui.icon { name = "sparkles" },
						ui.text { if item.kind == "agent" then "Agent fetch" else "Agent selection", weight = "semibold" },
						caption(`{policy.used} of {policy.daily} calls today · {policy.remaining} available`),
						ui.spacer(),
						ui.button {
							label = if policy.allowed then "Stop agent" else "Allow agent", disabled = not item.allowed,
							to = "provider:data", variant = "outline",
							msg = { acquisition = key, allow = not policy.allowed, fingerprint = policy.grant },
						},
					},
					ui.text { policy.prompt },
					caption(policy.destination .. (if policy.cost then "   /   " .. policy.cost else "")),
					caption((if item.kind == "agent" then "Sends criterion and schema" else "Evaluates all projected columns")
						.. (if policy.model == "local" then " on this Mac" else " · external service may charge per call")),
				} else nil,
				if item.kind == "browser" then ui.text "Reads a static HTML table from this URL. No scripts, redirects or linked resources." else nil,
			})
		end
	end
	return ui.column { class = "strip", table.unpack(rows) }
end

local function reviewPanel(name: string, data: any, expanded: boolean?): Element?
	local result = data.results[name]
	local info = result and result.review
	if not info then
		return nil
	end
	local function action(label: string, verb: string, key: string?, disabled: boolean?)
		return ui.button {
			label = label, small = true, variant = "outline", disabled = disabled or (key ~= nil and data.running_key == key),
			to = "provider:data", msg = { assistant = { name = name, action = verb, key = key, grant = info.grant } },
		}
	end
	local schedule = if info.mode == "on_change" then "On changed inputs" else "Every successful sync"
	local status = if not info.allowed then "Off" elseif data.running == name then "Running" else "Enabled"
	local rows: { Element } = {
		ui.row {
			align = "center",
			ui.icon { name = "sparkles" }, ui.text { "AI review · " .. status, weight = "semibold" },
			caption(schedule),
			ui.spacer(),
			if info.allowed then action("Stop and clear", "revoke", nil) else action(if info.external then "Allow external AI" else "Allow local AI", "allow", nil, not info.available),
			ui.button { label = if expanded then "Hide reviews" else "Show reviews", variant = "ghost", msg = "reviews" },
		},
		caption(info.model .. "   /   " .. info.cost),
		ui.text { info.prompt },
		caption(`Fields: {table.concat(info.fields, ", ")}    /    {info.pending} pending    /    {info.used} of {info.daily} calls today    /    {info.remaining} available`),
	}
	if info.filter then
		table.insert(rows, caption("Eligible records · " .. info.filter))
	end
	if info.error then
		table.insert(rows, ui.text { info.error })
	elseif not info.available then
		table.insert(rows, caption("On-device review needs Apple Intelligence and Swift on a supported Mac."))
	elseif info.failure or data.model_error then
		table.insert(rows, ui.row { caption(info.failure or data.model_error), action("Retry", "allow", nil, not info.allowed) })
	end
	if expanded then
		table.insert(rows, caption("Choose a verdict to override the model. Approval enables export. Sending requires a separate preview and confirmation."))
		for _, item in info.items do
			local verdict = item.override or item.verdict or "Pending"
			table.insert(rows, ui.column {
				class = "record",
				ui.row {
					align = "center", ui.text { item.title, weight = "semibold" },
					ui.text { verdict .. (if item.override then " · manual" else ""), style = { color = "accent" } },
					ui.spacer(),
					if item.verdict then ui.row {
						action("Keep", "keep", item.key), action("Check", "check", item.key), action("Skip", "skip", item.key),
						action("Recheck", "rerun", item.key, info.remaining <= 0 or data.running ~= nil),
						if item.approved then action("Withdraw approval", "withdraw", item.key) else action("Approve export", "approve", item.key),
					} else nil,
				},
				if item.approved and info.action then ui.row {
					ui.button { label = "Preview send", to = "provider:data", variant = "outline",
						msg = { window = window, delivery = { name = name, key = item.key } } },
					caption(info.action),
				} else nil,
				if item.reason then ui.text { item.reason } else nil,
				if item.evidence and item.evidence ~= "" then caption("Evidence · “" .. item.evidence .. "”") else nil,
			})
		end
	end
	return ui.column { class = "card", table.unpack(rows) }
end

return mod {
	region = "main",
	title = "Studio",
	subscribe = { "provider/data" },
	subscribe_where = { ["provider/data"] = { window = window } },
	styles = {
		[".studio"] = { background = "canvas" },
		[".nav"] = { padding = { 0, 22, 0, 92 }, background = "background", gap = 12, border = "bottom", border_color = "border" },
		[".body"] = { padding = { 22, 28, 65, 28 }, gap = 16 },
		[".strip"] = { gap = 14 },
		[".card"] = { background = "background", border = true, border_color = "border", radius = 14, padding = { 12, 18, 18, 18 }, gap = 12 },
		[".record"] = { border = "bottom", border_color = "border", padding = { 8, 0 }, gap = 10 },
		[".caption"] = { color = "muted-foreground", size = "small" },
		[".cell"] = { size = "small" },
	},

	init = function(previous: State?)
		local state: State = previous or { form = {}, tab = "repo", pins = {}, saved = {}, layouts = {}, pages = {}, browsing = false }
		state.pages = state.pages or {}
		state.form = state.form or {}
		state.tracing = false
		return state, load(state, false)
	end,

	update = function(state: State, msg: any)
		if type(msg) == "table" and msg.topic == "provider/data" then
			snapshot = msg.value
		elseif msg == "add" then
			state.adding = not state.adding
			state.form = {}
		elseif msg == "reviews" then
			state.reviews = not state.reviews
		elseif type(msg) == "table" and msg.proposal then
			state.form.manifest = msg.proposal
		elseif type(msg) == "table" and msg.msg and type(msg.value) == "string" then
			state.form[msg.msg] = msg.value
		elseif type(msg) == "table" and msg.trace then
			state.tracing = true
			return state, { { to = "provider:data", msg = { window = window, trace = msg.trace } } }
		elseif msg == "back" then
			state.tracing = false
		elseif msg == "sources" then
			state.tracing = false
			state.browsing = not state.browsing
			return state, load(state, false)
		elseif msg == "refresh" then
			state.tracing = false
			return state, load(state, true)
		elseif msg == "clear" then
			state.filter = nil
			state.pages = {}
		elseif msg == "undo" and state.undo then
			state.layouts[state.tab] = state.undo
			state.undo = nil
		elseif type(msg) == "table" then
			if msg.pin then
				table.insert(state.saved, msg.pin)
			elseif msg.remove then
				for i, saved in state.saved do
					if saved.id == msg.remove then
						table.remove(state.saved, i)
						break
					end
				end
				if state.tab == "mine" then
					state.filter = nil
					state.undo = nil
					return state, load(state, false)
				end
			elseif msg.tab then
				if msg.tab ~= "mine" and not boards[msg.tab] and not table.find(state.pins, msg.tab) then
					if #state.pins >= 2 then
						table.remove(state.pins, 1)
					end
					table.insert(state.pins, msg.tab)
				end
				state.tab = msg.tab
				state.tracing = false
				state.pages = {}
				state.filter = nil
				state.undo = nil
				state.browsing = false
				return state, load(state, false)
			elseif msg.filter then
				state.filter = msg.filter
				state.pages = {}
			elseif msg.page and msg.grid then
				state.pages[msg.grid] = msg.page
			elseif msg.resize or (msg.target and msg.phase == "drop" and msg.from == "studio" and not msg.other_window) then
				local old = layoutFor(state)
				local layout = { order = old.order, widths = table.clone(old.widths) }
				if msg.resize then
					layout.widths[msg.resize] = msg.wide
				else
					local from, target = table.find(msg.order, msg.carry), table.find(msg.order, msg.target)
					if not from or not target or from == target then
						return
					end
					layout.order = table.clone(msg.order)
					table.remove(layout.order, from)
					table.insert(layout.order, target, msg.carry)
				end
				state.undo = old
				state.layouts[state.tab] = layout
			end
		end
	end,

	view = function(state: State, app: App)
		local data = snapshot
		local catalog = if data then data.catalog else {}
		local board = selected(state) or (catalog[state.tab] and automatic(state.tab, catalog[state.tab]))
		local tabs: { Element } = {}
		local function tab(key: string, label: string)
			table.insert(tabs, ui.button { label = label, variant = if key == state.tab and not state.browsing then "primary" else "ghost", msg = { tab = key } })
		end
		tab("repo", "Repository")
		tab("usage", "Agent usage")
		tab("comparison", "Compare plans")
		tab("mine", if #state.saved == 0 then "My board" else `My board · {#state.saved}`)
		for _, name in state.pins do
			if catalog[name] then
				tab(name, catalog[name].title)
			end
		end
		local nav = ui.row {
			class = "nav", height = 60, align = "center", drag = true, shrink = false,
			ui.icon { name = "panels-top-left" }, ui.text { "Studio", weight = "semibold" },
			ui.row { grow = true, table.unpack(tabs) },
			ui.button { icon = "database", label = "Sources", variant = "outline", msg = "sources" },
			ui.button { icon = "refresh-cw", variant = "ghost", tooltip = "Refresh sources", msg = "refresh" },
		}
		local body: { Element } = {}
		if state.tracing then
			table.insert(body, inspector(data and data.trace, catalog))
		elseif state.browsing then
			table.insert(body, ui.row {
				align = "center",
				ui.text { "Data sources", size = "title", weight = "semibold" }, ui.spacer(),
				ui.button { label = "Add source", icon = "plus", variant = "primary", msg = "add" },
			})
			table.insert(body, caption("Open a source to preview its data. AI reviews require separate permission. Network totals count response bodies."))
			if data then
				table.insert(body, connectionPanel(state, data))
			end
			local names = {}
			for name in catalog do
				table.insert(names, name)
			end
			table.sort(names)
			local function source(key: string, title: string, kind: string, fields: string, sync: any)
				table.insert(body, ui.row {
					class = "card", align = "center",
					ui.column {
						grow = true,
						ui.text { title, weight = "semibold" },
						caption(kind .. "   /   " .. fields .. (if sync and sync.ttl then `   /   Reuse for {sync.ttl}s` else "")),
						if kind == "derived" then caption(catalog[key].operation .. "   /   " .. table.concat(catalog[key].parents, " + ")) else nil,
						if sync then caption(syncStatus(sync, kind == "https" or kind == "mcp" or kind == "browser" or kind == "agent" or kind == "session")) else nil,
						if catalog[key] and catalog[key].review then caption(if catalog[key].review_external then "Optional external AI review" else "Optional on-device AI review") else nil,
					},
					ui.button { label = "Open", variant = "outline", msg = { tab = key } },
				})
			end
			source("repo", "Repository", "Native", "git.log, git.files, git.worktrees", nil)
			for _, name in names do
				local spec = catalog[name]
				source(name, spec.title, spec.kind, table.concat(fieldsOf(spec), ", "), spec.sync)
			end
			if not data or data.error then
				table.insert(body, caption(if data then data.error else "Waiting for the data provider. Check python3 is available."))
			end
		elseif board then
			local filter = state.filter
			local cards, export = renderCards(board, state, app)
			table.insert(body, ui.row {
				align = "center",
				ui.text { board.title, size = "title", weight = "semibold" },
				ui.spacer(),
				if filter then ui.button { label = (if filter.key == "$review" then "Review" else filter.key) .. " · " .. filter.value, icon = "x", variant = "outline", msg = "clear" } else nil,
				ui.button { label = "Undo layout", icon = "undo-2", variant = "ghost", disabled = not state.undo, msg = "undo" },
				ui.button { label = "Copy Luau", icon = "copy", variant = "outline", copy = export, tooltip = "Copy card definitions without data" },
				ui.button { label = "Ask an agent", icon = "sparkles", variant = "primary", to = "feedback", msg = "open" },
			})
			if state.tab == "repo" then
				local git = app.git
				table.insert(body, caption(if git and git.repository then git.branch .. "   /   Up to 100 recent commits across branches" else "Run Studio inside a Git repository to see live activity."))
			elseif catalog[state.tab] and catalog[state.tab].parents then
				table.insert(body, inputSummary(state.tab, catalog))
			end
			if data and data.delivery_status then
				table.insert(body, caption(data.delivery_status))
			end
			local preview = data and data.preview
			if preview and preview.name == state.tab then
				table.insert(body, ui.column {
					class = "card",
					ui.text { "Send one approved record?", weight = "semibold" },
					ui.text { "POST " .. preview.url },
					ui.text { preview.body, style = { font = "mono" } },
					caption("Valid for two minutes. Studio will make one attempt and clear the approval."),
					ui.row {
						ui.button { label = "Confirm POST", variant = "primary", to = "provider:data",
							msg = { window = window, delivery = {
								name = preview.name, key = preview.key, confirm = preview.nonce, url = preview.url, body = preview.body,
							} } },
						ui.button { label = "Cancel", variant = "outline", to = "provider:data",
							msg = { window = window, delivery = { cancel = true } } },
					},
				})
			end
			if data and catalog[state.tab] and catalog[state.tab].review then
				local panel = reviewPanel(state.tab, data, state.reviews)
				if panel then
					table.insert(body, panel)
				end
			end
			table.insert(body, cards)
		else
			table.insert(body, caption(if data then data.error or "Source removed. Open Sources to choose another." else "Loading sources…"))
		end
		return ui.column {
			class = "studio", grow = true, gap = "none", nav,
			ui.column { grow = true, scroll = true, ui.column { class = "body", shrink = false, table.unpack(body) } },
		}
	end,
}
