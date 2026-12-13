type Device = { id: string, name: string, airplay: boolean }
type Props = {
	devices: { Device }, current: Device?, pending: Device?, error: string?, ready: boolean,
}

return component {
	title = "Audio output",
	category = "Controls",
	icon = "airplay",
	description = "Choose the player’s output or find an AirPlay receiver in Sound Settings.",
	when = "Use one output across all audio sources.",
	props = {
		devices = "Available media outputs", current = "Confirmed output", pending = "Requested output",
		error = "Routing error", ready = "Core Audio has responded",
	},
	example = { devices = {}, ready = false },
	build = function(p: Props)
		local devices: { any } = {}
		for _, device in p.devices do
			local active = p.current ~= nil and device.id == p.current.id
			local waiting = p.pending ~= nil and device.id == p.pending.id
			table.insert(devices, ui.button {
				if waiting then "Connecting…" else device.name,
				icon = if active then "circle-check" elseif device.airplay then "airplay" else "speaker",
				variant = if active then "primary" else "outline", small = true,
				disabled = p.pending ~= nil or active, msg = { output = { select = device } },
			})
		end
		local status = if p.current then "Output · " .. p.current.name
			elseif p.ready then "No active output" else "Reading Mac audio outputs…"
		return ui.column {
			shrink = false, class = "music-tools", style = { background = "secondary" },
			ui.row {
				align = "center", shrink = false,
				ui.icon "airplay",
				ui.text { status, weight = "semibold", truncate = true },
				ui.spacer(),
				ui.button { "Sound Settings", icon = "external-link", small = true, msg = { output = { settings = true } } },
				ui.button { icon = "rotate-cw", tooltip = "Refresh outputs", small = true, variant = "ghost", msg = { output = { refresh = true } } },
				ui.button { icon = "x", tooltip = "Close", small = true, variant = "ghost", msg = "outputs" },
			},
			ui.text { "This output applies to Moonwave. For more AirPlay speakers, choose Sound Settings → Output.", class = "music-quiet" },
			p.error and p.error ~= "" and ui.text { p.error, style = { color = "danger" } },
			#devices > 0 and ui.row { height = 36, scroll = "x", shrink = false, align = "center", table.unpack(devices) },
		}
	end,
}
