-- Static declaration checked by the trusted host before binding the helper.
return mod {
	desktop = {
		commands = {
			{
				id = "audio.play-object",
				title_key = "player.play",
				scope = "app",
				accepts = { kind = "audio", representation = "audio/wav" },
				effect = "preview",
			},
		},
	},
	init = function() return {} end,
	update = function(state) return state end,
	view = function()
		return ui.column {
			ui.text { "Player" },
			ui.text { "Select a WAV file in Cabinet and choose Play with Player." },
		}
	end,
}
