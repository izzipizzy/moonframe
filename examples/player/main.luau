type State = {
	enabled: boolean,
	current: DesktopProgress?,
	stopping: boolean,
	rejection: string?,
}

local errors: { [string]: string } = {
	busy = "Player is busy. Try again when playback ends.",
	denied = "Player couldn’t read this file.",
	device_failed = "Check your audio output and try again.",
	invalid = "Choose a valid WAV recording.",
	stale = "The file changed. Drop it again.",
	too_large = "Choose a smaller WAV file.",
	unavailable = "The audio player is unavailable.",
	unsupported = "Drop one supported WAV file at a time.",
}

local function enabled(desktop: any): boolean
	return desktop ~= nil and desktop.available == true and desktop.features.drop_playback == true
end

local function active(reply: DesktopProgress?): boolean
	return reply ~= nil and (reply.state == "accepted" or reply.state == "running")
end

-- Only the host can start a request. Remember admitted IDs for this module
-- generation so a repeated acceptance cannot resurrect a finished preview.
local admitted: { [string]: boolean } = {}
local function progress(state: State, reply: DesktopProgress)
	local current = state.current
	if reply.seq == "1" then
		if admitted[reply.request] or (current and current.request == reply.request) then return end
		if reply.state == "accepted" then
			admitted[reply.request] = true
		elseif reply.state == "failed" then
			if active(current) then
				state.rejection = errors[reply.code or ""] or "Couldn’t play the new file."
				return
			end
		else
			return
		end
		state.rejection = nil
		state.stopping = false
	elseif current and active(current) and current.request == reply.request and current.op == reply.op then
		if reply.seq == "2" then
			if current.seq ~= "1" or reply.state ~= "running" then return end
		elseif reply.seq == "3" and not active(reply) then
			state.rejection = nil
			state.stopping = false
		else
			return
		end
	else
		return
	end
	state.current = reply
end

local function presentation(state: State, ready: boolean): (IconName, string, string)
	local current = state.current
	if not ready then
		return "headphones", "File drops unavailable", "Select a WAV file in Cabinet and choose Play with Player."
	elseif not current then
		return "audio-lines", "Drop a WAV file here", "Drag one file from Cabinet or your file manager to play it."
	elseif active(current) then
		local title = if state.stopping then "Stopping…" elseif current.state == "accepted" then "Loading…" else "Playing"
		return "audio-waveform", title, state.rejection or "WAV preview"
	elseif current.state == "failed" then
		return "triangle-alert", "Couldn’t play this file", errors[current.code or ""] or "Try another WAV file."
	elseif current.state == "unknown" then
		return "triangle-alert", "Lost contact with Player", "Check playback before dropping the file again."
	end
	local title = if current.state == "completed" then "Playback finished" else "Stopped"
	return "circle-check", title, "Drop another WAV file here to play it."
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
	subscribe = { "provider/desktop" },
	-- A reload ends ownership of the previous operation.
	init = function(): State
		return { enabled = false, stopping = false }
	end,
	update = function(state: State, msg)
		if type(msg) ~= "table" then return end
		if msg.topic == "provider/desktop" then
			state.enabled = enabled(msg.value)
			if not state.enabled then
				state.current, state.rejection, state.stopping = nil, nil, false
			end
		elseif state.enabled and type(msg.desktop) == "table" and msg.desktop.request and msg.desktop.op then
			progress(state, msg.desktop)
		elseif state.enabled and msg.action == "desktop.cancel" then
			local current = state.current
			if not current or msg.id ~= current.request or not active(current) or state.stopping then return end
			state.stopping = true
			return state, { { to = "app:desktop", msg = {
				method = "cancel", request = current.request, op = current.op,
			} } }
		end
	end,
	view = function(state: State, app)
		local ready = enabled(app.desktop)
		local icon, title, detail = presentation(state, ready)
		local current = state.current
		return ui.column {
			grow = true, padding = "large",
			drop = if ready then { desktop_command = "audio.play-object" } else nil,
			ui.column {
				grow = true, align = "center", justify = "center", padding = "large",
				style = { background = "accent/4", border = true, border_color = "accent/25", radius = 16, gap = 12 },
				ui.row {
					style = { background = "accent/12", radius = 32, padding = 16 },
					ui.icon { name = icon, size = 32, tone = if icon == "triangle-alert" then "warning" else "accent" },
				},
				ui.text { title, size = "title", weight = "semibold" },
				ui.text { detail, tone = if state.rejection then "warning" else "muted" },
				if ready and current and active(current) then ui.button {
					"Stop", icon = "square", variant = "primary", disabled = state.stopping,
					msg = { action = "desktop.cancel", id = current.request },
				} else nil,
			},
		}
	end,
}
