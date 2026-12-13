type Props = { song: any, side: number, round: boolean? }

return component {
	title = "Record cover",
	category = "Content",
	icon = "disc-3",
	description = "Artwork sized for a track, album or circular artist portrait.",
	when = "Show cached artwork or a sleeve in the record's accent color when no picture is available.",
	props = { song = "Record with optional cover path and accent", side = "Side length in pixels", round = "Circular crop" },
	example = { song = {}, side = 120 },
	build = function(p: Props)
		local radius = if p.round then p.side / 2 else math.clamp(p.side / 8, 4, 18)
		if p.song.cover then
			return ui.image { src = p.song.cover, width = p.side, height = p.side, fit = "cover", style = { radius = radius } }
		end
		return ui.column {
			width = p.side, height = p.side, align = "center", justify = "center", shrink = false,
			style = { radius = radius, color = "#ffffff", gradient = `140deg, {p.song.accent or "#22728b"}, #10152b` },
			ui.icon { name = "disc-3", size = if p.side > 64 then "large" else "normal" },
		}
	end,
}
