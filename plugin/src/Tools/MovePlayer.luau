local Main = script:FindFirstAncestor("MCPStudioPlugin")
local Types = require(Main.Types)

local Players = game:GetService("Players")
local RunService = game:GetService("RunService")

local function getPlayerCharacter()
	-- Try to find the local player's character
	local player = Players.LocalPlayer
	if player and player.Character then
		return player.Character
	end

	-- Fallback: find any character in workspace
	for _, obj in workspace:GetChildren() do
		if obj:IsA("Model") and obj:FindFirstChild("Humanoid") and obj:FindFirstChild("HumanoidRootPart") then
			return obj
		end
	end

	-- Last resort: check Players for any player with a character
	for _, p in Players:GetPlayers() do
		if p.Character then
			return p.Character
		end
	end

	return nil
end

local function handleMovePlayer(args: Types.ToolArgs): string?
	if not args["MovePlayer"] then
		return nil
	end

	local moveArgs: Types.MovePlayerArgs = args["MovePlayer"]
	local action = moveArgs.action
	local duration = moveArgs.duration or 0.5

	-- Check if we're in play mode by checking for LocalPlayer (more reliable than IsRunning in plugin context)
	local player = Players.LocalPlayer
	if not player then
		return "Error: MovePlayer only works in Play mode. Please press Play first."
	end

	local character = getPlayerCharacter()
	if not character then
		return "Error: No player character found. Make sure you're in Play mode with a spawned character."
	end

	local humanoid = character:FindFirstChild("Humanoid")
	local hrp = character:FindFirstChild("HumanoidRootPart")

	if not humanoid or not hrp then
		return "Error: Character is missing Humanoid or HumanoidRootPart"
	end

	local result = ""

	if action == "position" then
		-- Teleport to specific position
		local x = moveArgs.x or 0
		local y = moveArgs.y or 5
		local z = moveArgs.z or 0
		hrp.CFrame = CFrame.new(x, y, z)
		result = string.format("Teleported player to position (%.1f, %.1f, %.1f)", x, y, z)

	elseif action == "jump" then
		-- Make the character jump
		humanoid.Jump = true
		result = "Player jumped!"

	elseif action == "stop" then
		-- Stop all movement
		local existingBV = hrp:FindFirstChild("MCPMovement")
		if existingBV then
			existingBV:Destroy()
		end
		hrp.Velocity = Vector3.new(0, hrp.Velocity.Y, 0)
		result = "Player movement stopped"

	elseif action == "forward" or action == "backward" or action == "left" or action == "right" then
		-- Direction-based movement
		local directions = {
			forward = Vector3.new(0, 0, 1),
			backward = Vector3.new(0, 0, -1),
			left = Vector3.new(-1, 0, 0),
			right = Vector3.new(1, 0, 0),
		}

		local dir = directions[action]
		local speed = 30

		-- Remove existing movement
		local existingBV = hrp:FindFirstChild("MCPMovement")
		if existingBV then
			existingBV:Destroy()
		end

		-- Create BodyVelocity for smooth movement
		local bv = Instance.new("BodyVelocity")
		bv.Name = "MCPMovement"
		bv.Velocity = dir * speed
		bv.MaxForce = Vector3.new(10000, 0, 10000)
		bv.Parent = hrp

		result = string.format("Player moving %s for %.1f seconds at speed %d", action, duration, speed)

		-- Schedule removal after duration
		task.delay(duration, function()
			if bv and bv.Parent then
				bv:Destroy()
			end
		end)

	elseif action == "autorun" then
		-- Start auto-running forward continuously
		local existingBV = hrp:FindFirstChild("MCPMovement")
		if existingBV then
			existingBV:Destroy()
		end

		local bv = Instance.new("BodyVelocity")
		bv.Name = "MCPMovement"
		bv.Velocity = Vector3.new(0, 0, 40)
		bv.MaxForce = Vector3.new(0, 0, 15000)
		bv.Parent = hrp

		-- Keep facing forward
		local existingBG = hrp:FindFirstChild("MCPGyro")
		if existingBG then
			existingBG:Destroy()
		end

		local bg = Instance.new("BodyGyro")
		bg.Name = "MCPGyro"
		bg.CFrame = CFrame.new()
		bg.MaxTorque = Vector3.new(0, 10000, 0)
		bg.Parent = hrp

		result = "Auto-run enabled! Player is now running forward continuously. Use 'stop' to halt."

	else
		result = string.format("Unknown action: %s. Valid actions: forward, backward, left, right, jump, stop, position, autorun", action)
	end

	-- Add current position to result
	local pos = hrp.Position
	result = result .. string.format("\nCurrent position: (%.1f, %.1f, %.1f)", pos.X, pos.Y, pos.Z)

	return result
end

return handleMovePlayer :: Types.ToolFunction
