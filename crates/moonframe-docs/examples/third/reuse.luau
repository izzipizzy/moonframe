-- Only the synthetic Library page: one list, unique paths, scalar data,
-- freshly constructed children and messages. Never retain a provider row.
local function seal(tree)
	for _, value in tree do
		if type(value) == "table" then
			seal(value)
		end
	end
	table.freeze(tree)
end

local window = {}
local function reuse(rows, offset, state, build)
	local previous = window
	local current = {}
	window = current
	return function(i)
		local note = rows[i - offset]
		if not note or i > 64 then
			return build(i)
		end
		local path = note.path
		local selected = path == state.open
		local preview = note.excerpt or note.snippet
		local entry = previous[path]
		if not entry or entry.title ~= note.title or entry.preview ~= preview or entry.selected ~= selected then
			local tree = build(i)
			seal(tree)
			entry = { title = note.title, preview = preview, selected = selected, tree = tree }
		end
		current[path] = entry
		return entry.tree
	end
end
