# Claude Code Context for Roblox Studio MCP Server

This file helps maintain context across Claude Code sessions when working on this project.

## Project Overview

This is a **Model Context Protocol (MCP) server** that enables communication between Roblox Studio and AI assistants (Claude Desktop, Cursor, Claude Code).

### Architecture

```
┌─────────────────┐     stdio      ┌─────────────────┐    HTTP long-poll    ┌─────────────────┐
│  MCP Client     │◄──────────────►│   Rust Server   │◄───────────────────►│  Studio Plugin  │
│ (Claude/Cursor) │                │  (rmcp + axum)  │    localhost:44755   │    (Luau)       │
└─────────────────┘                └─────────────────┘                      └─────────────────┘
```

- **Rust Server** (`src/`): Handles MCP protocol via `rmcp` crate, exposes HTTP endpoints for plugin
- **Studio Plugin** (`plugin/`): Luau code that runs inside Roblox Studio, long-polls the server

### Key Files

| File | Purpose |
|------|---------|
| `src/main.rs` | Entry point, CLI args, server startup |
| `src/rbx_studio_server.rs` | MCP tool definitions, HTTP handlers, screenshot capture |
| `src/install.rs` | Plugin installation to Studio, Claude/Cursor config setup |
| `build.rs` | Uses librojo to compile plugin to `.rbxm` at build time |
| `plugin/src/Main.server.luau` | Plugin entry point, tool dispatch loop |
| `plugin/src/Tools/*.luau` | Individual tool implementations |
| `plugin/src/Types.luau` | Shared type definitions for tools |

## Available MCP Tools

| Tool | Runs On | Status | Description |
|------|---------|--------|-------------|
| `run_code` | Plugin | ✅ Working | Execute Luau code in Studio, returns printed output |
| `insert_model` | Plugin | ✅ Working | Search and insert models from Roblox marketplace |
| `get_viewport_info` | Plugin | ✅ Working | Get camera position, FOV, scene stats |
| `capture_screenshot` | Rust | ✅ Working | Screenshot Studio window via Windows API, saves to temp dir, returns file path |
| `move_player` | Plugin | ✅ Working | Control player character during Play mode (forward, backward, left, right, jump, etc.) |
| `play_game` | Rust | ✅ Working | Start Play mode by sending F5 keystroke to Studio window |
| `stop_game` | Rust | ✅ Working | Stop Play mode by sending Shift+F5 keystroke to Studio window |

## Build & Development

### Build Commands

```sh
cargo build              # Debug build
cargo build --release    # Release build
cargo run                # Build + install plugin + configure Claude/Cursor
```

### Development Workflow

1. Make changes to Rust code (`src/`) or plugin code (`plugin/src/`)
2. Run `cargo build` to compile
3. Run `cargo run` to install updated plugin to Studio
4. **Restart Roblox Studio** to load new plugin
5. **Restart MCP client** (Claude Desktop/Cursor) if changing tool definitions
6. Test tools via MCP client

### Plugin Rebuild Trigger

The `build.rs` has `cargo:rerun-if-changed=plugin`, so any changes in the `plugin/` directory trigger a rebuild of the `.rbxm` file.

## Current Issues & Status

### Recently Fixed (2025-12-31)

1. **`get_viewport_info` - Now working**
   - Returns camera position, FOV, scene stats, viewport size, and raycast info
   - Plugin was rebuilt and installed successfully

2. **`capture_screenshot` - Fixed blank screenshot issue**
   - **Original Issue**: Screenshots were returning blank/tiny images (e.g., 158x26 pixels)
   - **Root Causes**:
     - `BitBlt` from `GetDC(hwnd)` doesn't work with Windows DWM composition
     - Window enumeration was finding small toolbar windows instead of main window
   - **Fixes Applied** (in `rbx_studio_server.rs`):
     - Replaced `BitBlt` with `PrintWindow` + `PW_RENDERFULLCONTENT` flag for DWM compatibility
     - Updated `find_roblox_studio_window()` to find the largest matching window (main window vs toolbars)
     - Added minimum size filter (100x100) to skip small child windows
     - Changed from `GetDC(hwnd)` to `GetDC(None)` for screen DC compatibility
   - Uses `EnumWindows`, `GetWindowRect`, `PrintWindow`, and `GetDIBits` for capture

3. **`capture_screenshot` - Changed to return file path instead of base64**
   - **Issue**: Base64 output was ~2MB, too large for MCP response, got truncated to temp file
   - **Fix**: Now always saves PNG to `std::env::temp_dir()` and returns the absolute file path
   - Removed `return_base64` parameter (no longer needed)
   - Claude Code can now use `Read` tool directly on the returned path to view the image

4. **`capture_screenshot` - Auto-maximize window before capture**
   - **Enhancement**: Screenshots now automatically maximize the Studio window before capture
   - **Implementation** (in `rbx_studio_server.rs`):
     - Added imports: `ShowWindow`, `GetWindowPlacement`, `SetWindowPlacement`, `WINDOWPLACEMENT`, `SW_MAXIMIZE`, `SW_RESTORE`, `SW_SHOWMAXIMIZED`
     - Saves original window placement using `GetWindowPlacement`
     - Maximizes with `ShowWindow(SW_MAXIMIZE)` if not already maximized
     - Waits 500ms for rendering
     - Restores original placement with `SetWindowPlacement` after capture
   - **Benefit**: Captures full-resolution screenshot regardless of current window size

### Screenshot Usage

The `capture_screenshot` tool:
1. Automatically maximizes the Roblox Studio window (if not already maximized)
2. Waits 500ms for the window to finish rendering
3. Captures the screenshot using PrintWindow API
4. Restores the window to its original size/position
5. Saves PNG to Windows temp directory (e.g., `C:\Users\...\AppData\Local\Temp\roblox_studio_screenshot_YYYYMMDD_HHMMSS.png`)
6. Returns the absolute file path as a string
7. Claude Code can then use `Read` tool on that path to view the image

### Screenshot Implementation Details (in `rbx_studio_server.rs`)

- Uses `GetWindowPlacement` to save original window state before maximizing
- Uses `ShowWindow(SW_MAXIMIZE)` to maximize the window
- Uses `SetWindowPlacement` to restore exact original position/size after capture
- If window is already maximized, skips the maximize/restore steps

### Play/Stop Game Tools (Added 2026-01-01)

The `play_game` and `stop_game` tools allow Claude to programmatically start and stop Play mode in Roblox Studio:

**Implementation** (in `rbx_studio_server.rs`):
- Uses Windows API `SendInput` to simulate keyboard input
- `play_game`: Sends F5 keystroke (Roblox Studio's Play shortcut)
- `stop_game`: Sends Shift+F5 keystroke (Roblox Studio's Stop shortcut)
- Both tools first bring Studio window to foreground using `SetForegroundWindow`
- Added imports: `SendInput`, `INPUT`, `INPUT_KEYBOARD`, `KEYBDINPUT`, `KEYEVENTF_KEYUP`, `VK_F5`, `VK_SHIFT`

**Usage Flow**:
1. Call `play_game` to start Play mode
2. Wait ~1 second for game to initialize
3. Use `move_player` to control the character
4. Use `capture_screenshot` to see game state
5. Call `stop_game` to exit Play mode

### Known Limitations

- Screenshot requires Roblox Studio window to be visible (not minimized)
- Screenshot captures the window frame, not just the viewport
- Screenshot is taken server-side, not from within Studio's viewport
- Brief visual flash when window is maximized and restored (unavoidable)
- Play/Stop tools require Roblox Studio window to be able to receive focus

## Claude Code Notes

### CRITICAL: DO NOT run cargo build from Claude Code

**NEVER** run `cargo build` or `cargo run` from within Claude Code. The build process overwrites the MCP server binary (`rbx-studio-mcp.exe`) that Claude Code is actively using. This will cause the MCP connection to break.

Instead, when code changes are needed:
1. Make the code edits in Claude Code
2. Tell the user to run `cargo build` and `cargo run` themselves in a separate terminal
3. User will restart Claude Code after the build completes

### Session Workflow

- After code changes, user needs to:
  1. Run `cargo build` to compile (in their own terminal, NOT via Claude Code)
  2. Run `cargo run` to install plugin
  3. Restart Roblox Studio (if plugin changed)
  4. Restart Claude Code to pick up new MCP server binary (required for tool changes)

### End of Session

**IMPORTANT**: At the end of every session, update this CLAUDE.md file with:
- Any new issues discovered
- Any fixes applied
- Changes to tool implementations
- New troubleshooting entries
- Any other context that would help future sessions

This is critical because Claude Code sessions must be restarted frequently to test code changes, and context is lost between sessions.

## Adding New Tools

### 1. Rust Side (`src/rbx_studio_server.rs`)

```rust
// Add args struct
#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
struct MyNewTool {
    #[schemars(description = "Description of param")]
    my_param: String,
}

// Add to enum (if tool runs in plugin)
#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
enum ToolArgumentValues {
    RunCode(RunCode),
    InsertModel(InsertModel),
    GetViewportInfo(GetViewportInfo),
    MyNewTool(MyNewTool),  // Add here
}

// Add tool method in impl RBXStudioServer
#[tool(description = "Description for MCP clients")]
async fn my_new_tool(
    &self,
    Parameters(args): Parameters<MyNewTool>,
) -> Result<CallToolResult, ErrorData> {
    // For plugin tools:
    self.generic_tool_run(ToolArgumentValues::MyNewTool(args)).await
    // For server-side tools:
    // Ok(CallToolResult::success(vec![Content::text("result")]))
}
```

### 2. Plugin Side (`plugin/src/Tools/MyNewTool.luau`)

```lua
local Main = script:FindFirstAncestor("MCPStudioPlugin")
local Types = require(Main.Types)

local function handleMyNewTool(args: Types.ToolArgs): string?
    if not args["MyNewTool"] then
        return nil
    end

    local toolArgs = args["MyNewTool"]
    -- Implementation here
    return "result string"
end

return handleMyNewTool :: Types.ToolFunction
```

### 3. Types (`plugin/src/Types.luau`)

```lua
export type MyNewToolArgs = {
    my_param: string,
}

-- Add to union type
export type ToolArgs = { InsertModel: InsertModelArgs }
    | { RunCode: RunCodeArgs }
    | { GetViewportInfo: GetViewportInfoArgs }
    | { MyNewTool: MyNewToolArgs }  -- Add here
```

## Testing Tools

### Via Claude Code (this tool)

```
# These tools are available directly:
mcp__roblox-studio__run_code
mcp__roblox-studio__insert_model
mcp__roblox-studio__get_viewport_info
mcp__roblox-studio__capture_screenshot
mcp__roblox-studio__move_player
mcp__roblox-studio__play_game
mcp__roblox-studio__stop_game
```

### Via run_code (for debugging)

You can test Luau code directly:
```lua
print(workspace.CurrentCamera.CFrame.Position)
print(#workspace:GetDescendants())
```

## Troubleshooting

| Issue | Solution |
|-------|----------|
| "No tool found to handle request" | Plugin doesn't have handler - check `plugin/src/Tools/` and rebuild |
| Tool not appearing in MCP client | Restart MCP client (Claude/Cursor) |
| Plugin changes not taking effect | Run `cargo run` then restart Studio |
| "Roblox Studio window not found" | Make sure Studio is open and not minimized |
| Screenshot "Window has invalid dimensions" | Make sure Studio is not minimized |
| MCP server has old code | Restart Claude Code/MCP client to pick up newly compiled binary |
| `play_game`/`stop_game` not working | Make sure no dialog boxes are open in Studio; Studio must be able to receive keyboard focus |
| `move_player` returns "only works in Play mode" | Call `play_game` first and wait ~1 second before moving |

## Git Status Notes

When you see untracked files like `?? plugin/src/Tools/NewTool.luau`, it means:
- The file exists on disk
- But the compiled `.rbxm` plugin may not include it yet
- Run `cargo run` to rebuild and install
