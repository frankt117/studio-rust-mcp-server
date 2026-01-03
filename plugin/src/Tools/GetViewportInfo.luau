local Main = script:FindFirstAncestor("MCPStudioPlugin")
local Types = require(Main.Types)

local HttpService = game:GetService("HttpService")
local Workspace = game:GetService("Workspace")

local function getViewportInfo(): string
	local camera = Workspace.CurrentCamera
	if not camera then
		return HttpService:JSONEncode({
			error = "No camera found in workspace"
		})
	end

	-- Get camera properties
	local cameraInfo = {
		position = {
			x = camera.CFrame.Position.X,
			y = camera.CFrame.Position.Y,
			z = camera.CFrame.Position.Z,
		},
		lookVector = {
			x = camera.CFrame.LookVector.X,
			y = camera.CFrame.LookVector.Y,
			z = camera.CFrame.LookVector.Z,
		},
		fieldOfView = camera.FieldOfView,
		viewportSize = {
			width = camera.ViewportSize.X,
			height = camera.ViewportSize.Y,
		},
		cameraType = camera.CameraType.Name,
		focus = {
			x = camera.Focus.Position.X,
			y = camera.Focus.Position.Y,
			z = camera.Focus.Position.Z,
		},
	}

	-- Raycast from camera center to find what's in focus
	local centerRay = camera:ViewportPointToRay(
		camera.ViewportSize.X / 2,
		camera.ViewportSize.Y / 2
	)

	local raycastParams = RaycastParams.new()
	raycastParams.FilterType = Enum.RaycastFilterType.Exclude
	raycastParams.FilterDescendantsInstances = {}

	local raycastResult = Workspace:Raycast(centerRay.Origin, centerRay.Direction * 1000, raycastParams)

	if raycastResult then
		cameraInfo.centerFocus = {
			instance = raycastResult.Instance:GetFullName(),
			position = {
				x = raycastResult.Position.X,
				y = raycastResult.Position.Y,
				z = raycastResult.Position.Z,
			},
			distance = raycastResult.Distance,
			material = raycastResult.Material.Name,
		}
	else
		cameraInfo.centerFocus = nil
	end

	-- Get visible objects count (rough estimate based on what's near camera)
	local nearbyParts = 0
	local nearbyModels = 0
	local nearbyLights = 0

	for _, descendant in Workspace:GetDescendants() do
		if descendant:IsA("BasePart") then
			local distance = (descendant.Position - camera.CFrame.Position).Magnitude
			if distance < 500 then
				nearbyParts = nearbyParts + 1
			end
		elseif descendant:IsA("Model") then
			nearbyModels = nearbyModels + 1
		elseif descendant:IsA("Light") then
			nearbyLights = nearbyLights + 1
		end
	end

	cameraInfo.sceneStats = {
		nearbyParts = nearbyParts,
		totalModels = nearbyModels,
		totalLights = nearbyLights,
	}

	return HttpService:JSONEncode(cameraInfo)
end

local function handleGetViewportInfo(args: Types.ToolArgs): string?
	if not args["GetViewportInfo"] then
		return nil
	end

	return getViewportInfo()
end

return handleGetViewportInfo :: Types.ToolFunction
