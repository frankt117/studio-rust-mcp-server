export type InsertModelArgs = {
	query: string,
}

export type RunCodeArgs = {
	command: string,
}

export type GetViewportInfoArgs = {
	-- No arguments needed, but we need a placeholder
	_placeholder: string?,
}

export type MovePlayerArgs = {
	action: string, -- "forward", "backward", "left", "right", "jump", "stop", "position"
	duration: number?, -- optional duration in seconds for movement
	x: number?, -- optional x position for "position" action
	y: number?, -- optional y position for "position" action
	z: number?, -- optional z position for "position" action
}

export type ToolArgs = { InsertModel: InsertModelArgs } | { RunCode: RunCodeArgs } | { GetViewportInfo: GetViewportInfoArgs } | { MovePlayer: MovePlayerArgs }

export type ToolFunction = (ToolArgs) -> string?

return {}
