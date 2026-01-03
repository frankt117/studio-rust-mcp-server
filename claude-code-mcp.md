# Claude Code MCP Server Configuration

This document explains where MCP server configurations are located for Claude Code.

## Configuration Locations (Priority Order)

Claude Code checks for MCP server configs in this order:

### 1. Project-level `.mcp.json`

Location: `<project-root>/.mcp.json`

```json
{
  "mcpServers": {
    "my-server": {
      "type": "stdio",
      "command": "path/to/executable",
      "args": ["--stdio"],
      "env": {}
    }
  }
}
```

### 2. Project-specific settings in Claude Code

Location: `~/.claude/settings.json` under `projects.<path>.mcpServers`

```json
{
  "projects": {
    "C:/Users/Code/my-project": {
      "mcpServers": {
        "my-server": {
          "type": "stdio",
          "command": "path/to/executable",
          "args": ["--stdio"]
        }
      }
    }
  }
}
```

### 3. Global Claude Code settings

Location: `~/.claude.json` (root-level `mcpServers`)

```json
{
  "mcpServers": {
    "roblox-studio": {
      "type": "stdio",
      "command": "C:\\Users\\Code\\studio-rust-mcp-server\\target\\debug\\rbx-studio-mcp.exe",
      "args": ["--stdio"],
      "env": {}
    }
  }
}
```

This is the **global config** that applies to all projects.

### 4. Claude Desktop config (fallback)

Location: `%APPDATA%\Claude\claude_desktop_config.json` (Windows)

```json
{
  "mcpServers": {
    "Roblox Studio": {
      "command": "C:\\path\\to\\rbx-studio-mcp.exe",
      "args": ["--stdio"]
    }
  }
}
```

## File Paths by OS

| Config | Windows | macOS |
|--------|---------|-------|
| Global Claude Code | `%USERPROFILE%\.claude.json` | `~/.claude.json` |
| Claude Code settings | `%USERPROFILE%\.claude\settings.json` | `~/.claude/settings.json` |
| Claude Desktop | `%APPDATA%\Claude\claude_desktop_config.json` | `~/Library/Application Support/Claude/claude_desktop_config.json` |

## After Changing Config

Restart Claude Code to pick up configuration changes.

## Debugging

Check MCP server connection logs in:
```
~/.claude/debug/<session-id>.txt
```
