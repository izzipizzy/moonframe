-- One operation belongs to this load of the window. Native code handles
-- file access and sends only the private playback status to the shell.
type Playback = {
	request: string, op: string, seq: string, state: string, code: string?,
	busy: boolean, stopping: boolean,
}
type State = { enabled: boolean, playing: Playback?, rejected: string? }

local failures: { [string]: string } = {
	busy = "Stop playback before dropping another file.",
	denied = "Player can’t read that file. Try a local WAV file.",
	disabled = "Playback is disabled in this window.",
	device_failed = "Check your audio output and try again.",
	invalid = "Drop one valid WAV file.",
	stale = "The file changed. Drop it again.",
	too_large = "This recording is too large to preview.",
	unavailable = "Player couldn’t start. Try again.",
	unsupported = "Drop one WAV file at a time.",
}

local function failure(code: string?): string
	return failures[code or ""] or "Try dropping another WAV file."
end

-- Each native drop gets a fresh request. Remember recent acceptances
-- across reply queues without retaining every song played by this window.
local admitted: { string } = {}

local function progress(state: State, reply: any)
	local current = state.playing
	if type(reply.request) ~= "string" or type(reply.op) ~= "string" then return end
	if reply.seq == "1" then
		if table.find(admitted, reply.request) or (current and current.request == reply.request) then return end
		if reply.state ~= "accepted" and reply.state ~= "failed" then return end
		if current and current.busy and reply.state == "failed" then
			-- A rejected second drop has its own request and operation.
			-- Keep Stop bound to the preview that is still playing.
			state.rejected = failure(reply.code)
			return
		end
		if reply.state == "accepted" then
			if #admitted == 16 then table.remove(admitted, 1) end
			table.insert(admitted, reply.request)
		end
		state.rejected = nil
		state.playing = {
			request = reply.request, op = reply.op, seq = reply.seq, state = reply.state,
			code = reply.code, busy = reply.state == "accepted", stopping = false,
		}
		return
	end

	if not current or not current.busy or current.request ~= reply.request or current.op ~= reply.op then return end
	if reply.seq == "2" and current.seq == "1" and reply.state == "running" then
		current.seq, current.state = reply.seq, reply.state
	elseif reply.seq == "3" and (reply.state == "completed" or reply.state == "cancelled"
		or reply.state == "failed" or reply.state == "unknown") then
		current.seq, current.state, current.code = reply.seq, reply.state, reply.code
		current.busy, current.stopping, state.rejected = false, false, nil
	end
end

local function presentation(active: Playback?): (IconName, string, string)
	if not active then
		return "audio-lines", "Drop a WAV file here", "Playback starts when you drop the file."
	elseif active.stopping then
		return "square", "Stopping…", "Waiting for playback to stop."
	elseif active.state == "accepted" then
		return "file-music", "Loading audio…", "Preparing your WAV file."
	elseif active.state == "running" then
		return "audio-waveform", "Playing", "Press Esc to stop playback."
	elseif active.state == "failed" then
		return "circle-alert", "Couldn’t play audio", failure(active.code)
	elseif active.state == "unknown" then
		return "unplug", "Player disconnected", "Check playback before trying again."
	end
	local title = if active.state == "completed" then "Playback finished" else "Stopped"
	return "circle-check", title, "Drop another WAV file to play it."
end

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
	window = { size = { width = 640, height = 400 } },
	subscribe = { "provider/desktop" },
	keys = { escape = { action = "desktop.cancel", id = "selection" } },
	init = function(): State
		-- A new generation cannot control the previous generation’s preview.
		return { enabled = false }
	end,
	update = function(state: State, msg: any)
		if type(msg) ~= "table" then return end
		if msg.topic == "provider/desktop" then
			local flags = msg.value
			state.enabled = flags ~= nil and flags.available == true and flags.features.drop_playback == true
			if not state.enabled then state.playing, state.rejected = nil, nil end
		elseif state.enabled and type(msg.desktop) == "table" then
			progress(state, msg.desktop)
		elseif state.enabled and msg.action == "desktop.cancel" then
			local current = state.playing
			-- Esc targets the current selection. A queued click belongs to its original preview.
			if current and current.busy and not current.stopping
				and (msg.id == "selection" or msg.id == current.request) then
				current.stopping, state.rejected = true, nil
				return state, { { to = "app:desktop", msg = {
					method = "cancel", request = current.request, op = current.op,
				} } }
			end
		end
	end,
	view = function(state: State, app)
		local enabled = app.desktop.available and app.desktop.features.drop_playback == true
		local active = if enabled then state.playing else nil
		local icon, title, detail = presentation(active)
		if not enabled then
			icon, title, detail = "headphones", "Player", "Select a WAV file in Cabinet and choose Play with Player."
		end
		local problem = active and (active.state == "failed" or active.state == "unknown")
		return ui.column {
			grow = true, surface = "background", style = { padding = 14 },
			ui.column {
				grow = true, align = "center", justify = "center",
				drop = if enabled then { desktop_command = "audio.play-object" } else nil,
				style = {
					radius = 14, padding = 14, gap = 14, border = true,
					border_color = if enabled then "accent/35" else "border",
					background = if enabled then "accent/5" else "muted-foreground/4",
				},
				ui.row {
					width = 64, height = 64, align = "center", justify = "center", shrink = false,
					style = { radius = 32, background = if enabled then "accent/12" else "muted-foreground/8" },
					ui.icon { icon, size = 32, tone = if problem then "warning" elseif enabled then "accent" else "muted" },
				},
				ui.column {
					align = "center", style = { gap = 5 },
					ui.text { title, size = 20, weight = "semibold" },
					ui.text { state.rejected or detail, tone = if state.rejected then "warning" else "muted" },
				},
				if active and active.busy then ui.button {
					"Stop", icon = "square", variant = "outline", disabled = active.stopping,
					tooltip = "Stop playback (Esc)", msg = { action = "desktop.cancel", id = active.request },
				} else nil,
			},
		}
	end,
}
