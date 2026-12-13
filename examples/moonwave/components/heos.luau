type Props = { info: any, host: string, buffering: boolean }

local function control(icon: any, action: string, label: string)
	return ui.button {
		icon = icon, tooltip = label, small = true, variant = "outline",
		msg = { heos = { action = action } },
	}
end

return component {
	title = "HEOS receiver",
	category = "Controls",
	icon = "cast",
	description = "Discover HEOS players and control the selected receiver.",
	when = "Send a track to a receiver without changing the Mac’s audio output.",
	props = {
		info = "HEOS status and players", host = "Optional LAN address",
		buffering = "Waiting for the receiver",
	},
	example = { info = { players = {} }, host = "", buffering = false },
	build = function(p: Props)
		local h = p.info
		local rows: { any } = {}
		if not h.player then
			table.insert(rows, ui.row {
				align = "center", shrink = false,
				ui.icon "cast", ui.text { "HEOS", weight = "semibold" },
				ui.column { grow = true, ui.input {
					id = "heos-ip", value = p.host, placeholder = "Receiver IP (optional)", change = "heos-host", submit = "heos-find",
				} },
				ui.button {
					if h.searching then "Searching…" elseif p.host == "" then "Find players" else "Look up",
					small = true, msg = "heos-find", disabled = h.searching == true,
				},
				ui.button { icon = "x", small = true, variant = "ghost", tooltip = "Close", msg = "heos-panel" },
			})
			local players: { any } = {}
			for _, player in h.players do
				table.insert(players, ui.button {
					player.name, icon = "speaker", tooltip = player.model .. " · " .. player.ip, small = true,
					msg = { heos = { choose = player.pid } },
				})
			end
			if #players > 0 then
				table.insert(rows, ui.row { height = 36, shrink = false, scroll = "x", table.unpack(players) })
			end
			table.insert(rows, ui.text {
				"Use a trusted local network. Selecting a receiver pauses Mac playback. Check the receiver volume before playing.",
				class = "music-quiet",
			})
		else
			table.insert(rows, ui.row {
				align = "center", wrap = true, shrink = false,
				ui.icon "cast", ui.text { h.player.name, weight = "semibold", truncate = true },
				not h.connected and ui.text { "Connecting…", class = "music-quiet" },
				ui.spacer(),
				h.connected and control("volume-1", "volume_down", "Lower receiver volume"),
				h.level and ui.text { tostring(h.level), class = "music-caption" },
				h.connected and control("volume-2", "volume_up", "Raise receiver volume"),
				h.muted ~= nil and control(if h.muted then "volume-x" else "volume", "mute", if h.muted then "Unmute receiver" else "Mute receiver"),
				h.connected and not h.spotify and control("square", "stop", "Stop HEOS playback"),
				ui.button { "Disconnect", small = true, msg = { heos = { action = "disconnect" } } },
				ui.button { icon = "x", small = true, variant = "ghost", tooltip = "Close", msg = "heos-panel" },
			})
			if h.connected and h.spotify then
				local function spotify(icon: any, command: string, label: string)
					return ui.row {
						class = "music-nav", align = "center", tooltip = label,
						msg = { heos = { action = "spotify", command = command } }, ui.icon { name = icon },
					}
				end
				table.insert(rows, ui.row {
					align = "center", shrink = false,
					ui.text { "Spotify Connect", weight = "medium", style = { color = "spotify" } },
					spotify("skip-back", "previous", "Previous on receiver"),
					if h.spotifyState == "play" then spotify("pause", "pause", "Pause on receiver")
					else spotify("play", "play", "Resume on receiver"),
					spotify("skip-forward", "next", "Next on receiver"),
				})
			end
			if h.connected and not h.spotify then
				table.insert(rows, ui.text {
					if h.streaming then "Streaming from Moonwave" elseif p.buffering then "Waiting for the receiver…" else "Play a track to start on HEOS. This leaves other Mac audio unchanged.",
					class = "music-quiet",
				})
			end
		end
		return ui.column { class = "music-tools", shrink = false, style = { background = "secondary" }, table.unpack(rows) }
	end,
}
