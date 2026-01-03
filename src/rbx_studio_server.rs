use crate::error::Result;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{extract::State, Json};
use chrono::Local;
use color_eyre::eyre::{Error, OptionExt};
use rmcp::{
    handler::server::tool::Parameters,
    model::{
        CallToolResult, Content, Implementation, ProtocolVersion, ServerCapabilities, ServerInfo,
    },
    schemars, tool, tool_handler, tool_router, ErrorData, ServerHandler,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::oneshot::Receiver;
use tokio::sync::{mpsc, watch, Mutex};
use tokio::time::Duration;
use uuid::Uuid;

#[cfg(target_os = "windows")]
use windows::Win32::{
    Foundation::{BOOL, HWND, LPARAM, RECT, CloseHandle, MAX_PATH},
    Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
        GetDIBits, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        GetDC, ReleaseDC, HDC,
    },
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, PROCESS_NAME_WIN32},
    UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        VIRTUAL_KEY, VK_F5, VK_SHIFT,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
        GetWindowThreadProcessId, ShowWindow, GetWindowPlacement, SetWindowPlacement,
        SetForegroundWindow, WINDOWPLACEMENT, SW_MAXIMIZE, SW_RESTORE, SW_SHOWMAXIMIZED,
    },
};

// PrintWindow FFI - not always exported by windows crate depending on features
#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, hdc: HDC, flags: u32) -> BOOL;
}

pub const STUDIO_PLUGIN_PORT: u16 = 44755;
const LONG_POLL_DURATION: Duration = Duration::from_secs(15);

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct ToolArguments {
    args: ToolArgumentValues,
    id: Option<Uuid>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct RunCommandResponse {
    response: String,
    id: Uuid,
}

pub struct AppState {
    process_queue: VecDeque<ToolArguments>,
    output_map: HashMap<Uuid, mpsc::UnboundedSender<Result<String>>>,
    waiter: watch::Receiver<()>,
    trigger: watch::Sender<()>,
}
pub type PackedState = Arc<Mutex<AppState>>;

impl AppState {
    pub fn new() -> Self {
        let (trigger, waiter) = watch::channel(());
        Self {
            process_queue: VecDeque::new(),
            output_map: HashMap::new(),
            waiter,
            trigger,
        }
    }
}

impl ToolArguments {
    fn new(args: ToolArgumentValues) -> (Self, Uuid) {
        Self { args, id: None }.with_id()
    }
    fn with_id(self) -> (Self, Uuid) {
        let id = Uuid::new_v4();
        (
            Self {
                args: self.args,
                id: Some(id),
            },
            id,
        )
    }
}
#[derive(Clone)]
pub struct RBXStudioServer {
    state: PackedState,
    tool_router: rmcp::handler::server::tool::ToolRouter<Self>,
}

#[tool_handler]
impl ServerHandler for RBXStudioServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            protocol_version: ProtocolVersion::V_2025_03_26,
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            server_info: Implementation::from_build_env(),
            instructions: Some(
                "User run_command to query data from Roblox Studio place or to change it"
                    .to_string(),
            ),
        }
    }
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
struct RunCode {
    #[schemars(description = "Code to run")]
    command: String,
}
#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
struct InsertModel {
    #[schemars(description = "Query to search for the model")]
    query: String,
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
struct CaptureScreenshot {
    #[schemars(description = "Optional output directory for the screenshot. If not provided, saves to a temp directory.")]
    output_dir: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
struct GetViewportInfo {}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
struct MovePlayer {
    #[schemars(description = "Action to perform: 'forward', 'backward', 'left', 'right', 'jump', 'stop', 'position', or 'autorun'")]
    action: String,
    #[schemars(description = "Duration in seconds for movement actions (default: 0.5)")]
    duration: Option<f64>,
    #[schemars(description = "X coordinate for 'position' action")]
    x: Option<f64>,
    #[schemars(description = "Y coordinate for 'position' action")]
    y: Option<f64>,
    #[schemars(description = "Z coordinate for 'position' action")]
    z: Option<f64>,
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
struct PlayGame {}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
struct StopGame {}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema, Clone)]
enum ToolArgumentValues {
    RunCode(RunCode),
    InsertModel(InsertModel),
    GetViewportInfo(GetViewportInfo),
    MovePlayer(MovePlayer),
}
#[tool_router]
impl RBXStudioServer {
    pub fn new(state: PackedState) -> Self {
        Self {
            state,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Runs a command in Roblox Studio and returns the printed output. Can be used to both make changes and retrieve information"
    )]
    async fn run_code(
        &self,
        Parameters(args): Parameters<RunCode>,
    ) -> Result<CallToolResult, ErrorData> {
        self.generic_tool_run(ToolArgumentValues::RunCode(args))
            .await
    }

    #[tool(
        description = "Inserts a model from the Roblox marketplace into the workspace. Returns the inserted model name."
    )]
    async fn insert_model(
        &self,
        Parameters(args): Parameters<InsertModel>,
    ) -> Result<CallToolResult, ErrorData> {
        self.generic_tool_run(ToolArgumentValues::InsertModel(args))
            .await
    }

    #[tool(
        description = "Captures a screenshot of the Roblox Studio window. Returns the file path to the saved PNG image. Use this to visually validate the current state of the scene."
    )]
    async fn capture_screenshot(
        &self,
        Parameters(args): Parameters<CaptureScreenshot>,
    ) -> Result<CallToolResult, ErrorData> {
        // This tool runs directly on the server - doesn't need plugin communication
        let result = capture_roblox_studio_window(args.output_dir);
        match result {
            Ok(output) => Ok(CallToolResult::success(vec![Content::text(output)])),
            Err(err) => Ok(CallToolResult::error(vec![Content::text(err)])),
        }
    }

    #[tool(
        description = "Gets information about the current viewport/camera in Roblox Studio. Returns camera position, direction, field of view, what the camera is looking at, and scene statistics."
    )]
    async fn get_viewport_info(
        &self,
        Parameters(_args): Parameters<GetViewportInfo>,
    ) -> Result<CallToolResult, ErrorData> {
        self.generic_tool_run(ToolArgumentValues::GetViewportInfo(GetViewportInfo {}))
            .await
    }

    #[tool(
        description = "Controls the player character in Roblox Studio during Play mode. Actions: 'forward', 'backward', 'left', 'right' (move for duration), 'jump' (single jump), 'stop' (halt movement), 'autorun' (continuous forward), 'position' (teleport to x,y,z)."
    )]
    async fn move_player(
        &self,
        Parameters(args): Parameters<MovePlayer>,
    ) -> Result<CallToolResult, ErrorData> {
        self.generic_tool_run(ToolArgumentValues::MovePlayer(args))
            .await
    }

    #[tool(
        description = "Starts Play mode in Roblox Studio by pressing F5. Use this to test the game."
    )]
    async fn play_game(
        &self,
        Parameters(_args): Parameters<PlayGame>,
    ) -> Result<CallToolResult, ErrorData> {
        let result = send_play_keystroke();
        match result {
            Ok(msg) => Ok(CallToolResult::success(vec![Content::text(msg)])),
            Err(err) => Ok(CallToolResult::error(vec![Content::text(err)])),
        }
    }

    #[tool(
        description = "Stops Play mode in Roblox Studio by pressing Shift+F5. Use this to exit testing and return to edit mode."
    )]
    async fn stop_game(
        &self,
        Parameters(_args): Parameters<StopGame>,
    ) -> Result<CallToolResult, ErrorData> {
        let result = send_stop_keystroke();
        match result {
            Ok(msg) => Ok(CallToolResult::success(vec![Content::text(msg)])),
            Err(err) => Ok(CallToolResult::error(vec![Content::text(err)])),
        }
    }

    async fn generic_tool_run(
        &self,
        args: ToolArgumentValues,
    ) -> Result<CallToolResult, ErrorData> {
        let (command, id) = ToolArguments::new(args);
        tracing::debug!("Running command: {:?}", command);
        let (tx, mut rx) = mpsc::unbounded_channel::<Result<String>>();
        let trigger = {
            let mut state = self.state.lock().await;
            state.process_queue.push_back(command);
            state.output_map.insert(id, tx);
            state.trigger.clone()
        };
        trigger
            .send(())
            .map_err(|e| ErrorData::internal_error(format!("Unable to trigger send {e}"), None))?;
        let result = rx
            .recv()
            .await
            .ok_or(ErrorData::internal_error("Couldn't receive response", None))?;
        {
            let mut state = self.state.lock().await;
            state.output_map.remove_entry(&id);
        }
        tracing::debug!("Sending to MCP: {result:?}");
        match result {
            Ok(result) => Ok(CallToolResult::success(vec![Content::text(result)])),
            Err(err) => Ok(CallToolResult::error(vec![Content::text(err.to_string())])),
        }
    }
}

pub async fn request_handler(State(state): State<PackedState>) -> Result<impl IntoResponse> {
    let timeout = tokio::time::timeout(LONG_POLL_DURATION, async {
        loop {
            let mut waiter = {
                let mut state = state.lock().await;
                if let Some(task) = state.process_queue.pop_front() {
                    return Ok::<ToolArguments, Error>(task);
                }
                state.waiter.clone()
            };
            waiter.changed().await?
        }
    })
    .await;
    match timeout {
        Ok(result) => Ok(Json(result?).into_response()),
        _ => Ok((StatusCode::LOCKED, String::new()).into_response()),
    }
}

pub async fn response_handler(
    State(state): State<PackedState>,
    Json(payload): Json<RunCommandResponse>,
) -> Result<impl IntoResponse> {
    tracing::debug!("Received reply from studio {payload:?}");
    let mut state = state.lock().await;
    let tx = state
        .output_map
        .remove(&payload.id)
        .ok_or_eyre("Unknown ID")?;
    Ok(tx.send(Ok(payload.response))?)
}

pub async fn proxy_handler(
    State(state): State<PackedState>,
    Json(command): Json<ToolArguments>,
) -> Result<impl IntoResponse> {
    let id = command.id.ok_or_eyre("Got proxy command with no id")?;
    tracing::debug!("Received request to proxy {command:?}");
    let (tx, mut rx) = mpsc::unbounded_channel();
    {
        let mut state = state.lock().await;
        state.process_queue.push_back(command);
        state.output_map.insert(id, tx);
    }
    let response = rx.recv().await.ok_or_eyre("Couldn't receive response")??;
    {
        let mut state = state.lock().await;
        state.output_map.remove_entry(&id);
    }
    tracing::debug!("Sending back to dud: {response:?}");
    Ok(Json(RunCommandResponse { response, id }))
}

pub async fn dud_proxy_loop(state: PackedState, exit: Receiver<()>) {
    let client = reqwest::Client::new();

    let mut waiter = { state.lock().await.waiter.clone() };
    while exit.is_empty() {
        let entry = { state.lock().await.process_queue.pop_front() };
        if let Some(entry) = entry {
            let res = client
                .post(format!("http://127.0.0.1:{STUDIO_PLUGIN_PORT}/proxy"))
                .json(&entry)
                .send()
                .await;
            if let Ok(res) = res {
                let tx = {
                    state
                        .lock()
                        .await
                        .output_map
                        .remove(&entry.id.unwrap())
                        .unwrap()
                };
                let res = res
                    .json::<RunCommandResponse>()
                    .await
                    .map(|r| r.response)
                    .map_err(Into::into);
                tx.send(res).unwrap();
            } else {
                tracing::error!("Failed to proxy: {res:?}");
            };
        } else {
            waiter.changed().await.unwrap();
        }
    }
}

/// Helper to get process name from window handle
#[cfg(target_os = "windows")]
unsafe fn get_process_name_from_hwnd(hwnd: HWND) -> Option<String> {
    let mut process_id: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    if process_id == 0 {
        return None;
    }

    let process_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;

    let mut name_buf: Vec<u16> = vec![0; MAX_PATH as usize];
    let mut size = name_buf.len() as u32;

    let result = QueryFullProcessImageNameW(process_handle, PROCESS_NAME_WIN32, windows::core::PWSTR(name_buf.as_mut_ptr()), &mut size);
    let _ = CloseHandle(process_handle);

    if result.is_ok() && size > 0 {
        let name = String::from_utf16_lossy(&name_buf[..size as usize]);
        // Extract just the filename from the full path
        name.rsplit('\\').next().map(|s| s.to_string())
    } else {
        None
    }
}

/// Windows-specific: Find window handle for Roblox Studio (largest matching window)
/// Checks both window title and process name for robustness
#[cfg(target_os = "windows")]
fn find_roblox_studio_window() -> std::result::Result<(HWND, String), String> {
    use std::sync::Mutex;

    // Store best match (largest window area)
    #[allow(dead_code)]
    struct WindowMatch {
        hwnd: HWND,
        title: String,
        area: i64,
    }

    let found: Arc<Mutex<Option<WindowMatch>>> = Arc::new(Mutex::new(None));
    let found_clone = Arc::clone(&found);

    unsafe extern "system" fn enum_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        #[allow(dead_code)]
        struct WindowMatch {
            hwnd: HWND,
            title: String,
            area: i64,
        }

        let found = &*(lparam.0 as *const Mutex<Option<WindowMatch>>);

        // Skip invisible windows
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1); // Continue enumeration
        }

        // Get window title
        let title_len = GetWindowTextLengthW(hwnd);
        let title = if title_len > 0 {
            let mut title_buf: Vec<u16> = vec![0; (title_len + 1) as usize];
            let copied = GetWindowTextW(hwnd, &mut title_buf);
            if copied > 0 {
                String::from_utf16_lossy(&title_buf[..copied as usize])
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        // Check if this is a Roblox Studio window by title OR by process name
        let title_match = title.contains("Roblox Studio") || title.contains("RobloxStudio");

        let process_match = if !title_match {
            // Only check process name if title doesn't match (more expensive)
            if let Some(proc_name) = get_process_name_from_hwnd(hwnd) {
                let proc_lower = proc_name.to_lowercase();
                proc_lower.contains("robloxstudio") || proc_lower.contains("roblox studio")
            } else {
                false
            }
        } else {
            false
        };

        if title_match || process_match {
            // Get window size to prefer the main window over toolbars
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_ok() {
                let width = (rect.right - rect.left) as i64;
                let height = (rect.bottom - rect.top) as i64;
                let area = width * height;

                // Only consider windows larger than 100x100
                if width > 100 && height > 100 {
                    let display_title = if title.is_empty() {
                        "(Roblox Studio - no title)".to_string()
                    } else {
                        title
                    };

                    if let Ok(mut guard) = found.lock() {
                        let should_update = match &*guard {
                            None => true,
                            Some(existing) => area > existing.area,
                        };
                        if should_update {
                            *guard = Some(WindowMatch { hwnd, title: display_title, area });
                        }
                    }
                }
            }
        }

        BOOL(1) // Continue to find all matching windows
    }

    unsafe {
        let _ = EnumWindows(
            Some(enum_callback),
            LPARAM(&*found_clone as *const _ as isize),
        );
    }

    let guard = found.lock().map_err(|e| format!("Lock error: {}", e))?;
    match &*guard {
        Some(m) => Ok((m.hwnd, m.title.clone())),
        None => Err("Roblox Studio window not found. Make sure Roblox Studio is open and not minimized.".to_string()),
    }
}

/// Windows-specific: Capture window to RGBA buffer using PrintWindow
#[cfg(target_os = "windows")]
fn capture_window_to_rgba(hwnd: HWND) -> std::result::Result<(Vec<u8>, u32, u32), String> {
    unsafe {
        // Get window dimensions
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect)
            .map_err(|e| format!("Failed to get window rect: {}", e))?;

        let width = (rect.right - rect.left) as u32;
        let height = (rect.bottom - rect.top) as u32;

        if width == 0 || height == 0 {
            return Err(format!(
                "Window has invalid dimensions ({}x{}). Make sure Roblox Studio is not minimized.",
                width, height
            ));
        }

        tracing::info!("Window dimensions: {}x{}", width, height);

        // Get device contexts - use None for screen DC to ensure compatibility
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err("Failed to get screen DC".to_string());
        }

        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_invalid() {
            ReleaseDC(None, screen_dc);
            return Err("Failed to create compatible DC".to_string());
        }

        // Create bitmap
        let bitmap = CreateCompatibleBitmap(screen_dc, width as i32, height as i32);
        if bitmap.is_invalid() {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return Err("Failed to create compatible bitmap".to_string());
        }

        let old_bitmap = SelectObject(mem_dc, bitmap);

        // Use PrintWindow with PW_RENDERFULLCONTENT (0x2) for DWM compatibility
        // This asks the window to render itself to our DC, which works with composition
        const PW_RENDERFULLCONTENT: u32 = 2;
        let pw_result = PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT);
        if !pw_result.as_bool() {
            // Fallback info - PrintWindow may have partially worked
            tracing::warn!("PrintWindow returned false, attempting to continue...");
        }

        // Setup bitmap info for getting pixels
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // Negative for top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [Default::default()],
        };

        // Allocate buffer for pixel data (BGRA format)
        let mut pixels: Vec<u8> = vec![0; (width * height * 4) as usize];

        let result = GetDIBits(
            mem_dc,
            bitmap,
            0,
            height,
            Some(pixels.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        // Cleanup
        SelectObject(mem_dc, old_bitmap);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);

        if result == 0 {
            return Err("Failed to get bitmap bits".to_string());
        }

        // Convert BGRA to RGBA
        for chunk in pixels.chunks_exact_mut(4) {
            chunk.swap(0, 2); // Swap B and R
        }

        Ok((pixels, width, height))
    }
}

/// Captures a screenshot of the Roblox Studio window using Windows API
/// Automatically maximizes the window before capture and restores it after
/// Always saves to a file and returns the absolute path
#[cfg(target_os = "windows")]
fn capture_roblox_studio_window(output_dir: Option<String>) -> std::result::Result<String, String> {
    // Find Roblox Studio window
    let (hwnd, title) = find_roblox_studio_window()?;
    tracing::info!("Found Roblox Studio window: {}", title);

    // Save current window placement so we can restore it later
    let original_placement = unsafe {
        let mut placement = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if GetWindowPlacement(hwnd, &mut placement).is_err() {
            tracing::warn!("Failed to get window placement, will not restore after screenshot");
            None
        } else {
            Some(placement)
        }
    };

    // Check if window is already maximized
    let was_maximized = original_placement
        .as_ref()
        .map(|p| p.showCmd == SW_SHOWMAXIMIZED.0 as u32)
        .unwrap_or(false);

    // Maximize the window if not already maximized
    if !was_maximized {
        tracing::info!("Maximizing Roblox Studio window for screenshot...");
        unsafe {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        }
        // Wait for the window to finish maximizing and rendering
        std::thread::sleep(std::time::Duration::from_millis(500));
    }

    // Capture window to RGBA buffer
    let capture_result = capture_window_to_rgba(hwnd);

    // Restore the window to its original state if we maximized it
    if !was_maximized {
        if let Some(placement) = original_placement {
            tracing::info!("Restoring Roblox Studio window to original state...");
            unsafe {
                let _ = SetWindowPlacement(hwnd, &placement);
            }
        } else {
            // Fallback: just restore the window
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
        }
    }

    // Now handle the capture result
    let (pixels, width, height) = capture_result?;
    tracing::info!("Captured image dimensions: {}x{}", width, height);

    // Create image from raw pixels
    let image = image::RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| "Failed to create image from captured pixels".to_string())?;

    // Save to file
    let timestamp = Local::now().format("%Y%m%d_%H%M%S");
    let filename = format!("roblox_studio_screenshot_{}.png", timestamp);

    let output_path = if let Some(dir) = output_dir {
        PathBuf::from(dir).join(&filename)
    } else {
        // Default to system temp directory for reliable access
        std::env::temp_dir().join(&filename)
    };

    image
        .save(&output_path)
        .map_err(|e| format!("Failed to save screenshot ({}x{}): {}", width, height, e))?;

    let absolute_path = output_path
        .canonicalize()
        .unwrap_or(output_path.clone());

    // Return just the path for easy parsing
    Ok(absolute_path.display().to_string())
}

/// Fallback for non-Windows platforms
#[cfg(not(target_os = "windows"))]
fn capture_roblox_studio_window(_output_dir: Option<String>) -> std::result::Result<String, String> {
    Err("Screenshot capture is only supported on Windows".to_string())
}

/// Helper function to send a key press using SendInput
#[cfg(target_os = "windows")]
fn send_key(vk: VIRTUAL_KEY, key_up: bool) -> std::result::Result<(), String> {
    use std::mem::zeroed;

    unsafe {
        let mut input: INPUT = zeroed();
        input.r#type = INPUT_KEYBOARD;
        input.Anonymous.ki = KEYBDINPUT {
            wVk: vk,
            wScan: 0,
            dwFlags: if key_up { KEYEVENTF_KEYUP } else { Default::default() },
            time: 0,
            dwExtraInfo: 0,
        };

        let inputs = [input];
        let sent = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);

        if sent != 1 {
            return Err(format!("SendInput failed to send key"));
        }
    }

    Ok(())
}

/// Sends F5 keystroke to Roblox Studio to start Play mode
#[cfg(target_os = "windows")]
fn send_play_keystroke() -> std::result::Result<String, String> {
    // Find Roblox Studio window
    let (hwnd, title) = find_roblox_studio_window()?;
    tracing::info!("Found Roblox Studio window for play: {}", title);

    // Bring window to foreground
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }

    // Small delay to ensure window is focused
    std::thread::sleep(std::time::Duration::from_millis(100));

    // Send F5 key press
    send_key(VK_F5, false)?;  // Key down
    std::thread::sleep(std::time::Duration::from_millis(50));
    send_key(VK_F5, true)?;   // Key up

    // Wait for play mode to start
    std::thread::sleep(std::time::Duration::from_millis(500));

    Ok(format!("Started Play mode in Roblox Studio (sent F5 to '{}')", title))
}

/// Sends Shift+F5 keystroke to Roblox Studio to stop Play mode
#[cfg(target_os = "windows")]
fn send_stop_keystroke() -> std::result::Result<String, String> {
    // Find Roblox Studio window
    let (hwnd, title) = find_roblox_studio_window()?;
    tracing::info!("Found Roblox Studio window for stop: {}", title);

    // Bring window to foreground
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }

    // Small delay to ensure window is focused
    std::thread::sleep(std::time::Duration::from_millis(100));

    // Send Shift+F5 key combination
    send_key(VK_SHIFT, false)?;  // Shift down
    std::thread::sleep(std::time::Duration::from_millis(30));
    send_key(VK_F5, false)?;     // F5 down
    std::thread::sleep(std::time::Duration::from_millis(50));
    send_key(VK_F5, true)?;      // F5 up
    std::thread::sleep(std::time::Duration::from_millis(30));
    send_key(VK_SHIFT, true)?;   // Shift up

    // Wait for stop to complete
    std::thread::sleep(std::time::Duration::from_millis(500));

    Ok(format!("Stopped Play mode in Roblox Studio (sent Shift+F5 to '{}')", title))
}

/// Fallback for non-Windows platforms
#[cfg(not(target_os = "windows"))]
fn send_play_keystroke() -> std::result::Result<String, String> {
    Err("Play/Stop game is only supported on Windows".to_string())
}

/// Fallback for non-Windows platforms
#[cfg(not(target_os = "windows"))]
fn send_stop_keystroke() -> std::result::Result<String, String> {
    Err("Play/Stop game is only supported on Windows".to_string())
}
