type Props = { data: any }

local function device(name: string, id: string, selected: boolean, active: boolean?)
	return ui.row {
		class = "music-nav", align = "center", shrink = false, selected = selected,
		msg = { spotifyDevice = id },
		ui.icon { name = if selected then "circle-check" elseif id == "local" then "headphones" else "speaker", size = "small" },
		ui.text { name, weight = "medium" },
		active and ui.text { "Active", style = { color = "#67e69a", font_size = 11 } },
	}
end

return component {
	title = "Spotify Connect",
	category = "Controls",
	icon = "speaker",
	description = "Choose a Spotify Connect playback device.",
	when = "Connect a Spotify Premium account and select where new tracks will play.",
	props = { data = "Account and device snapshot" },
	example = { data = { devices = {} } },
	build = function(p: Props)
		local d = p.data
		local rows: { any } = {}
		for _, item in d.devices do
			table.insert(rows, device(item.name, item.id, d.device == item.id, item.active))
		end
		return ui.column {
			shrink = false, style = { gap = 6 },
			ui.row {
				scroll = "x", height = 38, align = "center", shrink = false, table.unpack(rows),
			},
			ui.row {
				align = "center", wrap = true,
				ui.text { "Choose an output, then play a track.", class = "music-quiet" },
				ui.spacer(),
				ui.row { class = "music-nav", msg = { logout = true }, ui.text { "Sign out", class = "music-caption" } },
			},
		}
	end,
}
