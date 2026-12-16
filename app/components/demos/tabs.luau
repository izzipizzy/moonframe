-- Agent session tabs: click a tab, × closes it, + adds one. Pick a look
-- above the strip; right-click a tab to see its id.
local tabs = use "tabs"
local segmented = use "segmented"

local NEW: { any } = {
	{ label = "billing-svc", icon = "agent-claude", status = "working" },
	{ label = "infra-tf", icon = "square-terminal", status = "idle" },
	{ label = "web-app", icon = "agent-codex", status = "blocked", badge = 1 },
	{ label = "TODO.md", icon = "file" },
}

type Tab = { id: string, label: string, icon: string, status: string?, badge: number?, pinned: boolean? }

type State = {
	variant: string,
	selected: string?,
	next: number,
	menu: string?,
	tabs: { Tab },
}

local CLOSE = "demo.close"

local function can_close(pinned: boolean): (boolean, "available" | "unavailable")
	if pinned then
		return false, "unavailable"
	end
	return true, "available"
end

local function close_action(id: string): DeclaredAction<boolean>
	return ui.declare_action {
		action = CLOSE,
		id = id,
		available = can_close,
		guard_input = "pinned",
		effects = {},
	}
end

return mod<<State>> {
	init = function(previous)
		return previous
			or {
				variant = "pills",
				selected = "api",
				next = 1,
				menu = nil,
				tabs = {
					{ id = "api", pinned = true, label = "ledger-api", icon = "square-terminal", status = "working" },
					{ id = "docs", label = "harbor-docs", icon = "agent-codex", status = "blocked", badge = 2 },
					{ id = "forge", label = "pixel-forge", icon = "agent-claude", status = "done" },
					{ id = "notes", label = "notes.md", icon = "file", status = "idle" },
				},
			}
	end,

	update = function(state, msg)
		if msg == "new-tab" then
			local template = NEW[(state.next - 1) % #NEW + 1]
			local tab = table.clone(template)
			tab.id = `new-{state.next}`
			state.next += 1
			table.insert(state.tabs, tab)
			state.selected = tab.id
		elseif msg == "rotate" then
			local first = table.remove(state.tabs, 1)
			if first then
				table.insert(state.tabs, first)
			end
		elseif msg == "toggle-pin" then
			for _, tab in state.tabs do
				if tab.id == state.selected then
					tab.pinned = not tab.pinned
					break
				end
			end
		elseif msg.variant then
			state.variant = msg.variant
		elseif msg.select then
			state.selected = msg.select
		elseif msg.tab_menu then
			state.menu = msg.tab_menu
		elseif msg.action == CLOSE then
			for index, tab in state.tabs do
				if tab.id == msg.id and can_close(tab.pinned == true) then
					table.remove(state.tabs, index)
					if state.selected == tab.id then
						local next = state.tabs[index] or state.tabs[index - 1]
						state.selected = next and next.id
					end
					break
				end
			end
		end
	end,

	view = function(state)
		local actions: { [string]: DeclaredAction<boolean> } = {}
		for _, tab in state.tabs do
			actions[tab.id] = close_action(tab.id)
		end
		local selected = state.selected and actions[state.selected]
		return ui.column {
			keys = if selected then { ["secondary-backspace"] = selected.target } else nil,
			once = if selected then { "secondary-backspace" } else nil,
			gap = "large",
			segmented {
				small = true,
				event = "variant",
				selected = state.variant,
				options = {
					{ id = "pills", label = "Pills" },
					{ id = "underline", label = "Underline" },
					{ id = "outline", label = "Outline" },
					{ id = "cards", label = "Cards" },
					{ id = "compact", label = "Compact" },
					{ id = "classic", label = "Classic" },
					{ id = "browser", label = "Browser" },
				},
			},
			tabs {
				variant = state.variant,
				width = if state.variant == "browser" then 170 else nil,
				selected = state.selected,
				add = "new-tab",
				tabs = state.tabs,
				closable = true,
				close_actions = actions,
			},
			ui.row {
				gap = "small",
				ui.button { "Pin / unpin selected", small = true, msg = "toggle-pin", disabled = not selected },
				ui.button { "Move first to end", small = true, msg = "rotate", disabled = #state.tabs < 2 },
			},
			ui.text {
				if state.menu then `Right-clicked: {state.menu}` else `{#state.tabs} tabs open`,
				tone = "muted",
				size = "small",
			},
		}
	end,
}
