-- The application, inspector and sample renderer all resolve the same stable
-- row id. Neither the contents nor the user's input belong to the edit request.
type Entry = {
	id: string, title: string, detail: string?, parent: string?, folder: boolean?, depth: number?,
	icon: IconName?, excerpt: string?, person: string?, body: string?,
}

local function item(path: string, size: string?, icon: IconName?, excerpt: string?): Entry
	local _, depth = string.gsub(path, "/", "")
	return {
		id = path, title = path:match("[^/]+$") or path, parent = path:match("^(.*)/"), depth = depth,
		folder = size == nil, detail = size, icon = icon, excerpt = excerpt,
	}
end

local function folder(path: string)
	return item(path, nil, nil, nil)
end

local function file(path: string, size: string, icon: IconName, excerpt: string)
	return item(path, size, icon, excerpt)
end

local files = {
	folder("docs"),
	file("docs/notes.txt", "2 KB", "file-text", "Field notes\nCheck the route before dusk.\nTake a spare battery."),
	file("docs/guide.md", "8 KB", "book-open", "# Getting started\nChoose a region and import a trail."),
	folder("src"),
	folder("src/map"),
	file("src/map/tile.rs", "7 KB", "file-code", "pub struct Tile {\n    pub zoom: u8,\n    pub bounds: Rect,\n}"),
	file("src/route.rs", "5 KB", "file-code", "pub fn distance(path: &[Point]) -> f64 {"),
	file("src/export.rs", "4 KB", "file-code", "use std::io::Write;\nuse crate::route::Route;"),
	folder("tests"),
	file("tests/smoke.rs", "3 KB", "flask-conical", "#[test]\nfn opens_saved_route() {"),
	file("tests/routes.rs", "6 KB", "flask-conical", "#[test]\nfn follows_switchbacks() {"),
	file("Cargo.toml", "842 B", "file-cog", '[package]\nname = "trailhead"\nversion = "0.4.0"'),
	file("main.rs", "12 KB", "file-code", "use trailhead::Map;\n\nfn main() {\n    Map::open();\n}"),
	file("README.md", "4 KB", "book-open", "# Trailhead\nAn offline trail planner for long walks."),
	file("routes.json", "19 KB", "braces", '{\n  "region": "Sierra",\n  "trails": 42\n}'),
}

local function thread(id: string, person: string, time: string, subject: string, body: string): Entry
	return { id = id, title = subject, detail = time, person = person, body = body }
end

local inbox = {
	thread("design", "Mira Chen", "10:42", "Map legend",
		"Could we make steep sections easier to spot on the printed map? I can try a striped line."),
	thread("release", "Owen Bell", "09:35", "Friday release",
		"Route export is ready. Can you take a look before we publish the build?"),
	thread("routes", "Sam Rivera", "09:02", "Coastal loop",
		"Added the new trail from the lighthouse. The west entrance closes at sunset."),
	thread("print", "Aya Lee", "08:54", "Print proofs",
		"The folded guides are here. Let’s check the colors in daylight."),
	thread("field", "Theo Reed", "08:20", "Offline maps",
		"All six regions loaded on the train without a connection. The field test is a go."),
	thread("team", "Nora Patel", "07:15", "Trail day",
		"We’ll meet at the trailhead on Saturday. I’ll bring the extra GPS units."),
}

-- A search looks through closed folders without changing their expansion.
local function visible_rows(state: { open: { [string]: boolean }, query: string }, entries: { Entry })
	local rows: { Entry } = {}
	local expanded: { [string]: boolean } = {}
	local query = string.lower(state.query)
	for _, entry in entries do
		if query == "" then
			if not entry.parent or expanded[entry.parent] then
				table.insert(rows, entry)
				if entry.folder then
					expanded[entry.id] = state.open[entry.id]
				end
			end
		elseif not entry.folder then
			local terms = if entry.person then entry.person .. " " .. entry.title else entry.id
			if string.find(string.lower(terms), query, 1, true) then
				table.insert(rows, entry)
			end
		end
	end
	return rows
end

return component {
	example = { state = { app = "files", id = "main.rs" } },
	title = "Studio records",
	build = function(props)
		local records = if props.state.app == "files" then files else inbox
		local selected, opened
		for _, record in records do
			if not record.folder then
				if record.id == props.state.id then
					selected = record
				end
				if record.id == props.state.opened then
					opened = record
				end
			end
		end
		if props.render then
			local rows = if props.visible then visible_rows(props.state, records) else records
			return props.render(rows, selected, opened)
		end
		return ui.text { if selected then selected.title else "No selection" }
	end,
}
