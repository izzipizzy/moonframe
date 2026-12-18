local records = use "studio-data"
local options = use "studio-options"

type Spec = { layout: string, minimum: number, gap: number, tone: string, weight: string }
type Props = {
	state: {
		app: string, width: number, pending: Data, ticket: string?, edit: Spec?,
	},
	spec: Spec, edit: Spec, decision: WidthDecision?, studio: { [string]: Spec },
}
type Record = { id: string, title: string, detail: string, person: string? }

local layouts = {
	{ "hide", "Hide narrow", "Only show at or above the minimum" },
	{ "adaptive", "Stack narrow", "Move below the title when space runs out" },
	{ "inline", "Inline", "Always follow the title" },
	{ "below", "Below", "Always use a second line" },
	{ "before", "Before", "Put the detail first" },
	{ "hidden", "Hidden", "Always hide the detail" },
}

-- The decision also controls the child in file-line or message-line. Never
-- infer whether an absent label was clipped by the native renderer.
local function explanation(props: Props, record: Record)
	local width, minimum = props.state.width, props.spec.minimum
	local label = if record.person then "Time" else "Size"
	local rule, result
	local decision = props.decision
	if decision then
		local hides = props.spec.layout == "hide"
		rule = `{width} {if decision.shown then "≥" else "<"} {minimum} pt`
		if decision.shown then
			result = "inline"
		else
			result = if hides then "hidden" else "below the title"
		end
	else
		rule = `{width} pt · all widths`
		result = if props.spec.layout == "before" then "before the title"
			elseif props.spec.layout == "below" then "below the title"
			else props.spec.layout
	end
	return ui.row {
		align = "center", wrap = true, gap = "small",
		ui.badge { rule, tone = if result == "hidden" then "warning" else "accent" },
		ui.text { `{label} ({record.detail}) is {result}`, weight = "medium" },
	}
end

local function edit_message(spec: Spec, field: string, value: string | number): Data
	local changed: { [string]: string | number } = {
		layout = spec.layout, minimum = spec.minimum, weight = spec.weight, tone = spec.tone, gap = spec.gap,
	}
	changed[field] = value
	return { edit = changed }
end

local function stepper(spec: Spec, label: string, field: string, value: number, low: number, high: number)
	local function step(delta: number)
		local target = math.clamp(value + delta, low, high)
		return ui.button {
			small = true, variant = "ghost",
			icon = if delta < 0 then "minus" else "plus",
			disabled = target == value, tooltip = `Set {label} to {target} pt`,
			semantic = { action = "studio." .. field, id = if delta < 0 then "decrease" else "increase" },
			msg = edit_message(spec, field, target),
		}
	end
	return ui.row {
		gap = "small", align = "center",
		ui.text { label, size = "small", tone = "muted" },
		step(-1), ui.text { `{value} pt`, size = "small", weight = "medium" }, step(1),
	}
end

local function properties(props: Props)
	local spec, state = props.edit, props.state
	local function choice(field: string, label: string, value: string, choices: { { string } })
		return options {
			field = field, label = label, value = value, choices = choices,
			change = function(nextValue: string)
				return edit_message(spec, field, nextValue)
			end,
		}
	end
	local conditional = spec.layout == "hide" or spec.layout == "adaptive"
	local changed = spec.layout ~= props.spec.layout or spec.minimum ~= props.spec.minimum
		or spec.weight ~= props.spec.weight or spec.gap ~= props.spec.gap or spec.tone ~= props.spec.tone
	return ui.column {
		border = "all", style = { padding = 12, gap = 9, radius = 10 },
		ui.row {
			align = "center", gap = "small", wrap = true,
			ui.icon { name = "sliders-horizontal", size = "small" },
			ui.text { "Properties", weight = "semibold" },
			ui.spacer(),
			ui.button {
				"Reset", small = true, variant = "ghost", disabled = state.edit == nil,
				msg = { reset = true }, semantic = { action = "studio.reset", id = state.app },
			},
			ui.button {
				"Preview", small = true, variant = "outline", icon = "eye",
				disabled = not changed or state.pending ~= nil or state.ticket ~= nil or not props.studio[state.app],
				msg = { preview = true }, semantic = { action = "studio.preview", id = state.app },
				tooltip = "Check these properties and review the generated source",
			},
		},
		ui.row { choice("layout", "Placement", spec.layout, layouts) },
		if spec.layout ~= "hidden" then ui.row {
			align = "center", wrap = true, gap = "normal",
			if conditional then stepper(spec, "Minimum", "minimum", spec.minimum, 180, 420) else nil,
			stepper(spec, "Gap", "gap", spec.gap, 0, 16),
		} else nil,
		if spec.layout ~= "hidden" then ui.row {
			align = "center", wrap = true, gap = "normal",
			choice("weight", "Detail weight", spec.weight, {
				{ "normal", "Regular" }, { "semibold", "Semibold" }, { "bold", "Bold" },
			}),
			choice("tone", "Detail tone", spec.tone, {
				{ "muted", "Muted" }, { "default", "Default" }, { "accent", "Accent" },
			}),
		} else nil,
	}
end

local function rule_name(spec: Spec)
	if spec.layout == "hide" then
		return `hide below {spec.minimum} pt`
	elseif spec.layout == "adaptive" then
		return `stack below {spec.minimum} pt`
	end
	return spec.layout .. " at all widths"
end

local function inspect(props: Props, record: Record?)
	local files = props.state.app == "files"
	local source = if files then "components/file-line.luau" else "components/message-line.luau"
	if not record then
		return ui.column {
			style = { padding = 20, gap = 12, radius = 10 }, border = "all",
			ui.icon { name = "square-dashed-mouse-pointer", size = "title", tone = "accent" },
			ui.text { if files then "Inspect a file" else "Inspect a message", size = "title", weight = "semibold" },
			ui.text {
				if files then "Choose main.rs in Trailhead. Compare its size at 239 and 240 pt using the width controls."
					else "Choose Map legend in the inbox. Try a layout change while you write a reply.",
			},
			ui.text { source, style = { font = "mono" }, size = "small", tone = "muted" },
			ui.text { "Use Inspect row to check a different row without opening it. Esc cancels.", size = "small", tone = "muted" },
		}
	end
	return ui.column {
		style = { gap = 10 },
		ui.row {
			align = "center", gap = "small", wrap = true,
			ui.icon { name = if files then "file-code" else "mail", tone = "accent" },
			ui.text { if files then record.id else record.title, size = "title", weight = "semibold", truncate = true },
			ui.badge { "Inspecting", tone = "accent" },
		},
		ui.text { source .. "  ·  " .. rule_name(props.spec), style = { font = "mono" }, size = "small", tone = "muted" },
		explanation(props, record),
		properties(props),
	}
end

return component {
	example = {
		state = { app = "files", id = "main.rs", width = 239 }, studio = {},
		spec = { layout = "inline", minimum = 240, weight = "normal", tone = "muted", gap = 4 },
		edit = { layout = "inline", minimum = 240, weight = "normal", tone = "muted", gap = 4 },
	},
	title = "Live inspector",
	build = function(props: Props)
		return records {
			state = props.state,
			render = function(_, selected)
				return inspect(props, selected)
			end,
		}
	end,
}
