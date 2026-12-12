type Props = { seekable: boolean?, lines: { any }, time: number, large: boolean?, empty: string? }

return component {
	title = "Timed lyrics",
	category = "Content",
	icon = "mic",
	description = "A moving verse with the current line emphasized and clickable timestamps.",
	when = "Follow LRC or Sonora lyrics during playback, or scroll an untimed text.",
	props = { seekable = "Allow seeking to a timed line", lines = "Lyrics with text, optional start_ms and romanized fields", time = "Playback seconds", large = "Now playing typography", empty = "Fallback text" },
	example = { lines = { { start_ms = 0, text = "♪  ♪  ♪" } }, time = 0 },
	build = function(p: Props)
		local active = 0
		local synced = false
		for i, line in p.lines do
			if line.start_ms then
				synced = true
				if line.start_ms <= p.time * 1000 then active = i end
			end
		end
		local rows: { any } = {}
		for i, line in p.lines do
			local distance = math.abs(i - active)
			if not synced or distance <= 3 then
				table.insert(rows, ui.column {
					shrink = false, class = "music-tap", msg = if p.seekable ~= false and line.start_ms then { seek = line.start_ms / 1000 } else nil,
					style = { gap = 4, padding = { 8, 4 }, opacity = if not synced or distance == 0 then 1 else 0.6 / distance },
					ui.text { if line.text == "" then "♪  ♪  ♪" else line.text, style = { font_size = if p.large then 32 else 20 }, weight = "bold" },
					line.romanized and ui.text { line.romanized, style = { font_size = if p.large then 19 else 14 } },
				})
			end
		end
		if #rows == 0 then
			table.insert(rows, ui.text { p.empty or "No lyrics available", weight = "semibold", style = { font_size = if p.large then 30 else 16, color = "muted-foreground" } })
		end
		return ui.column { grow = true, scroll = true, justify = if synced or #p.lines == 0 then "center" else "start", style = { gap = 12 }, table.unpack(rows) }
	end,
}
