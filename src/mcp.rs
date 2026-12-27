//! Embedded Model Context Protocol server (Streamable HTTP, JSON responses).
//!
//! The GUI thread owns all application state. This module runs a tiny localhost
//! HTTP server on a background thread; `tools/call` requests are forwarded to
//! the GUI over an mpsc channel and answered on the next frame.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{self, Sender, SyncSender};
use std::thread;
use std::time::Duration;

pub const DEFAULT_ADDR: &str = "127.0.0.1:3845";
pub const PROTOCOL_VERSION: &str = "2025-06-18";
const MAX_BODY: usize = 32 * 1024 * 1024;
const TOOL_TIMEOUT: Duration = Duration::from_secs(10);

pub const TOOL_NAMES: [&str; 19] = [
    "get_state",
    "load_document",
    "add_element",
    "update_element",
    "delete_element",
    "select_element",
    "set_tool",
    "set_view",
    "set_mode",
    "set_atmosphere",
    "set_snap",
    "history",
    "save_document",
    "reset_sample",
    "format_text",
    "screenshot",
    "export_page",
    "export_city",
    "export_flythrough",
];

pub struct Request {
    pub name: String,
    pub arguments: Value,
    pub reply: SyncSender<Result<Value, String>>,
}

/// Start the MCP HTTP server. `WORDMAN_MCP_ADDR` overrides the default
/// loopback address (`127.0.0.1:3845`).
pub fn start_server(ctx: egui::Context, tx: Sender<Request>) -> Option<SocketAddr> {
    let addr = std::env::var("WORDMAN_MCP_ADDR").unwrap_or_else(|_| DEFAULT_ADDR.to_string());
    let listener = match TcpListener::bind(&addr) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("wordman mcp: could not bind {addr}: {err}");
            return None;
        }
    };
    let bound = listener.local_addr().ok();
    let label = bound
        .map(|a| a.to_string())
        .unwrap_or_else(|| addr.clone());
    let spawned = thread::Builder::new()
        .name("wordman-mcp".to_string())
        .spawn(move || {
            for incoming in listener.incoming() {
                match incoming {
                    Ok(stream) => {
                        let ctx = ctx.clone();
                        let tx = tx.clone();
                        let _ = thread::Builder::new()
                            .name("wordman-mcp-request".to_string())
                            .spawn(move || {
                                let _ = handle_connection(stream, &ctx, &tx);
                            });
                    }
                    Err(err) => eprintln!("wordman mcp: accept failed: {err}"),
                }
            }
        });
    match spawned {
        Ok(_) => {
            eprintln!("wordman mcp: listening on http://{label}/mcp");
            bound
        }
        Err(err) => {
            eprintln!("wordman mcp: could not start server thread: {err}");
            None
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    ctx: &egui::Context,
    tx: &Sender<Request>,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return write_response(&mut stream, 431, "text/plain", b"headers too large");
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
    };

    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_path = parts.next().unwrap_or("/");
    let path = raw_path.split('?').next().unwrap_or(raw_path);

    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    if content_length > MAX_BODY {
        return write_response(&mut stream, 413, "text/plain", b"request body too large");
    }

    let body_start = header_end + 4;
    let mut body = buf[body_start..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
        if body.len() > MAX_BODY {
            return write_response(&mut stream, 413, "text/plain", b"request body too large");
        }
    }
    body.truncate(content_length.min(body.len()));

    match (method, path) {
        ("OPTIONS", _) => write_response_with_headers(
            &mut stream,
            204,
            "text/plain",
            b"",
            "Access-Control-Allow-Methods: POST, GET, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Accept, MCP-Protocol-Version, MCP-Session-Id\r\n",
        ),
        ("GET", "/health") => {
            let payload = json!({
                "ok": true,
                "server": "wordman",
                "protocolVersion": PROTOCOL_VERSION,
                "endpoint": "/mcp"
            });
            write_json(&mut stream, 200, &payload)
        }
        ("POST", "/mcp") | ("POST", "/") => {
            let (status, response) = handle_rpc(&body, ctx, tx);
            match response {
                Some(payload) => write_json(&mut stream, status, &payload),
                None => write_response(&mut stream, status, "text/plain", b""),
            }
        }
        (_, "/mcp") | (_, "/") => write_response_with_headers(
            &mut stream,
            405,
            "application/json",
            br#"{"error":"Method Not Allowed. Use POST /mcp for MCP Streamable HTTP."}"#,
            "Allow: POST, OPTIONS\r\n",
        ),
        _ => write_response(&mut stream, 404, "text/plain", b"not found"),
    }
}

fn write_json(stream: &mut TcpStream, status: u16, value: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    write_response(stream, status, "application/json; charset=utf-8", &body)
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    write_response_with_headers(stream, status, content_type, body, "")
}

fn write_response_with_headers(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    extra_headers: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        _ => "OK",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n{extra_headers}\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn handle_rpc(
    body: &[u8],
    ctx: &egui::Context,
    tx: &Sender<Request>,
) -> (u16, Option<Value>) {
    let msg: Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(err) => {
            return (
                400,
                Some(rpc_error(Value::Null, -32700, &format!("Parse error: {err}"))),
            )
        }
    };

    let Some(object) = msg.as_object() else {
        return (
            400,
            Some(rpc_error(Value::Null, -32600, "Invalid JSON-RPC request")),
        );
    };
    let method = object.get("method").and_then(Value::as_str).unwrap_or("");
    let params = object.get("params").cloned().unwrap_or(Value::Null);
    let Some(id) = object.get("id").cloned() else {
        // Notifications (including notifications/initialized) need no body.
        return (202, None);
    };

    let response = match method {
        "initialize" => {
            let requested = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            let protocol = match requested {
                "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25" => requested,
                _ => PROTOCOL_VERSION,
            };
            rpc_result(
                id,
                json!({
                    "protocolVersion": protocol,
                    "capabilities": {
                        "tools": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "wordman",
                        "version": env!("CARGO_PKG_VERSION")
                    },
                    "instructions": "Controls the running WORDMAN editor and City View. Call get_state first to see the document and UI state. Coordinates are absolute page pixels (1232x1788), colors are #RRGGBB/#RRGGBBAA or [r,g,b,a], and document objects use the persisted JSON schema. Document edits are live, undoable, and autosaved after ~1.2s. City View transitions are animated; poll get_state until mode becomes city or editor."
                }),
            )
        }
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if !TOOL_NAMES.contains(&name) {
                rpc_error(id, -32602, &format!("Unknown tool: {name}"))
            } else {
                match call_app(name, arguments, ctx, tx) {
                    Ok(value) => rpc_result(id, tool_result_ok(value)),
                    Err(err) => rpc_result(id, tool_result_err(&err)),
                }
            }
        }
        other => rpc_error(id, -32601, &format!("Method not found: {other}")),
    };
    (200, Some(response))
}

fn call_app(
    name: &str,
    arguments: Value,
    ctx: &egui::Context,
    tx: &Sender<Request>,
) -> Result<Value, String> {
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    tx.send(Request {
        name: name.to_string(),
        arguments,
        reply: reply_tx,
    })
    .map_err(|_| "WORDMAN app is not running".to_string())?;
    ctx.request_repaint();
    match reply_rx.recv_timeout(TOOL_TIMEOUT) {
        Ok(result) => result,
        Err(_) => Err("WORDMAN did not answer the tool call in time".to_string()),
    }
}

fn tool_result_ok(value: Value) -> Value {
    if let Some(image) = value.get("mcp_image") {
        let summary = value
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("WORDMAN screenshot");
        return json!({
            "content": [
                {
                    "type": "image",
                    "data": image.get("data").cloned().unwrap_or(Value::Null),
                    "mimeType": image.get("mimeType").cloned().unwrap_or(json!("image/png"))
                },
                { "type": "text", "text": summary }
            ],
            "isError": false
        });
    }
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
    let structured = if value.is_object() {
        value
    } else {
        json!({ "result": value })
    };
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": structured,
        "isError": false
    })
}

fn tool_result_err(message: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": message }],
        "isError": true
    })
}

fn color_schema(description: &str) -> Value {
    json!({
        "oneOf": [
            { "type": "string", "description": "#RRGGBB or #RRGGBBAA" },
            {
                "type": "array",
                "items": { "type": "integer", "minimum": 0, "maximum": 255 },
                "minItems": 3,
                "maxItems": 4
            }
        ],
        "description": description
    })
}

fn common_props() -> serde_json::Map<String, Value> {
    let mut props = serde_json::Map::new();
    props.insert("x".into(), json!({ "type": "number", "description": "Page x in px" }));
    props.insert("y".into(), json!({ "type": "number", "description": "Page y in px" }));
    props.insert("w".into(), json!({ "type": "number", "description": "Width in px" }));
    props.insert("h".into(), json!({ "type": "number", "description": "Height in px" }));
    props.insert("bg".into(), color_schema("Box background color"));
    props.insert("fg".into(), color_schema("Text/label color"));
    props.insert("locked".into(), json!({ "type": "boolean" }));
    props
}

/// MCP tool catalog (`tools/list`).
pub fn tool_definitions() -> Value {
    let mut add_props = common_props();
    add_props.insert(
        "type".into(),
        json!({ "type": "string", "enum": ["text", "image", "shape"] }),
    );
    add_props.insert("text".into(), json!({ "type": "string", "description": "Text content (text only)" }));
    add_props.insert(
        "font_size".into(),
        json!({ "type": "number", "minimum": 4, "maximum": 200 }),
    );
    add_props.insert(
        "font_kind".into(),
        json!({ "type": "string", "enum": ["Sans", "Serif", "Mono"] }),
    );
    add_props.insert("bold".into(), json!({ "type": "boolean" }));
    add_props.insert("italic".into(), json!({ "type": "boolean" }));
    add_props.insert("underline".into(), json!({ "type": "boolean" }));
    add_props.insert("drop_cap".into(), json!({ "type": "boolean" }));
    add_props.insert("line_height".into(), json!({ "type": "number", "minimum": 0, "maximum": 3, "description": "Line-height multiplier; 0 = auto" }));
    add_props.insert("letter_spacing".into(), json!({ "type": "number", "minimum": -1, "maximum": 12, "description": "Extra letter spacing in page pixels" }));
    add_props.insert(
        "align".into(),
        json!({ "type": "string", "enum": ["left", "center", "right"] }),
    );
    add_props.insert(
        "asset_name".into(),
        json!({
            "type": "string",
            "description": "Built-in asset name (tv_static_eye.png, pressed_record.png, launch_vs_couch.png, daily_signal.png, sunset_boulevard.png, midnight_marquee.png) or a name for png_b64"
        }),
    );
    add_props.insert(
        "png_b64".into(),
        json!({ "type": "string", "description": "Base64-encoded dropped image bytes (images only)" }),
    );
    add_props.insert(
        "frame".into(),
        json!({ "type": "string", "enum": ["none", "ink", "polaroid", "tape"] }),
    );
    add_props.insert(
        "fit".into(),
        json!({ "type": "string", "enum": ["contain", "cover", "stretch"] }),
    );
    add_props.insert(
        "crop".into(),
        json!({
            "oneOf": [
                { "type": "null" },
                {
                    "type": "array",
                    "items": { "type": "number", "minimum": 0, "maximum": 1 },
                    "minItems": 4,
                    "maxItems": 4,
                    "description": "Normalized crop rectangle [u0,v0,u1,v1]"
                }
            ],
            "description": "Image crop rectangle in normalized 0..1 coordinates; null resets"
        }),
    );
    add_props.insert(
        "shape".into(),
        json!({ "type": "string", "enum": ["star", "circle", "arrow", "rect"] }),
    );
    add_props.insert(
        "label".into(),
        json!({ "type": "string", "description": "Text printed on a shape" }),
    );
    add_props.insert(
        "runs".into(),
        json!({
            "type": "array",
            "description": "Inline character-range overrides (char indices): [{start,end,bold,italic,underline,fg,font_kind,font_size}]",
            "items": {
                "type": "object",
                "properties": {
                    "start": { "type": "integer", "minimum": 0 },
                    "end": { "type": "integer", "minimum": 0 },
                    "bold": { "type": "boolean" },
                    "italic": { "type": "boolean" },
                    "underline": { "type": "boolean" },
                    "fg": color_schema("Run text color"),
                    "font_kind": { "type": "string", "enum": ["Sans", "Serif", "Mono"] },
                    "font_size": { "type": "number", "minimum": 4, "maximum": 200 }
                },
                "required": ["start", "end"]
            }
        }),
    );

    let mut update_props = add_props.clone();
    update_props.remove("type");
    update_props.insert("id".into(), json!({ "type": "integer", "minimum": 1 }));

    json!([
        {
            "name": "get_state",
            "description": "Read the complete WORDMAN state: mode, view, selection, city atmosphere, minimap data inputs, and the full persisted-shape document.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "load_document",
            "description": "Replace the open document from persisted-shape JSON ({elements:[...]}, same format as get_state.document). Pushes undo history and optionally saves immediately.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "document": { "type": "object", "description": "Document object: { elements: [...] }" },
                    "elements": { "type": "array", "items": { "type": "object" }, "description": "Alternative to document: element array" },
                    "save": { "type": "boolean", "description": "Write to wordman_document.json immediately (default false)" }
                },
                "anyOf": [{ "required": ["document"] }, { "required": ["elements"] }]
            }
        },
        {
            "name": "add_element",
            "description": "Add a text, image, or shape element. Uses the same visual style as the editor; image assets are built-ins or base64 PNG/JPEG bytes. Returns the new element id.",
            "inputSchema": {
                "type": "object",
                "properties": add_props,
                "required": ["type"]
            }
        },
        {
            "name": "update_element",
            "description": "Update any provided fields on an existing element by id (geometry, lock, fill/foreground, text properties, image fit/frame, shape kind/label).",
            "inputSchema": {
                "type": "object",
                "properties": update_props,
                "required": ["id"]
            }
        },
        {
            "name": "delete_element",
            "description": "Delete an element by id.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "integer", "minimum": 1 } },
                "required": ["id"]
            }
        },
        {
            "name": "select_element",
            "description": "Select an element by id, by a unique label/text substring, or pass id:null to clear selection.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": ["integer", "null"] },
                    "label": { "type": "string", "description": "Case-insensitive element label/text substring; must match exactly one element" }
                }
            }
        },
        {
            "name": "set_tool",
            "description": "Choose the active editor tool: select, text, image, or hand.",
            "inputSchema": {
                "type": "object",
                "properties": { "tool": { "type": "string", "enum": ["select", "text", "image", "hand"] } },
                "required": ["tool"]
            }
        },
        {
            "name": "set_view",
            "description": "Control canvas zoom/pan: action=fit|actual|center|zoom. zoom uses zoom_percent (15..250) centered on the current viewport center.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["fit", "actual", "center", "zoom"] },
                    "zoom_percent": { "type": "number", "minimum": 15, "maximum": 250 }
                },
                "required": ["action"]
            }
        },
        {
            "name": "set_mode",
            "description": "Switch between editor and City View (animated transition). Poll get_state until mode settles on editor or city.",
            "inputSchema": {
                "type": "object",
                "properties": { "mode": { "type": "string", "enum": ["editor", "city"] } },
                "required": ["mode"]
            }
        },
        {
            "name": "set_atmosphere",
            "description": "Set City View atmosphere: day_t (0..1, 0 midnight, 0.5 noon) or hour (0..24), auto day-night cycle, and cinema orbit.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "day_t": { "type": "number", "minimum": 0, "maximum": 1 },
                    "hour": { "type": "number", "minimum": 0, "maximum": 24 },
                    "day_auto": { "type": "boolean" },
                    "cinema": { "type": "boolean" }
                }
            }
        },
        {
            "name": "set_snap",
            "description": "Toggle grid snapping and/or set the snap size in page pixels (4, 8, or 16).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "enabled": { "type": "boolean" },
                    "size": { "type": "number", "enum": [4, 8, 16] }
                }
            }
        },
        {
            "name": "history",
            "description": "Step the editor undo or redo stack.",
            "inputSchema": {
                "type": "object",
                "properties": { "action": { "type": "string", "enum": ["undo", "redo"] } },
                "required": ["action"]
            }
        },
        {
            "name": "save_document",
            "description": "Save the current document now to wordman_document.json in the app's current working directory.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "reset_sample",
            "description": "Reset the document to the built-in op-ed sample (undoable).",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "format_text",
            "description": "Apply inline character-range formatting to a text element: bold, italic, underline, fg, font_kind, font_size, or clear:true to remove overrides from the range. Omitting start/end targets the whole text.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "minimum": 1 },
                    "start": { "type": "integer", "minimum": 0, "description": "Start char index (inclusive)" },
                    "end": { "type": "integer", "minimum": 0, "description": "End char index (exclusive)" },
                    "bold": { "type": "boolean" },
                    "italic": { "type": "boolean" },
                    "underline": { "type": "boolean" },
                    "fg": color_schema("Run text color"),
                    "font_kind": { "type": "string", "enum": ["Sans", "Serif", "Mono"] },
                    "font_size": { "type": "number", "minimum": 4, "maximum": 200 },
                    "clear": { "type": "boolean", "description": "Remove all inline overrides in the range first" }
                },
                "required": ["id"]
            }
        },
        {
            "name": "screenshot",
            "description": "Capture the current WORDMAN window and return it as a PNG image plus dimensions.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "export_page",
            "description": "Export the editor page as a full-resolution 1232x1788 PNG or PDF. Requires Editor mode; export is tiled asynchronously and the call returns when the file is written.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "format": { "type": "string", "enum": ["png", "pdf"] },
                    "path": { "type": "string", "description": "Destination path (defaults to <document-stem>.png/.pdf in the app working directory)" }
                },
                "required": ["format"]
            }
        },
        {
            "name": "export_city",
            "description": "Export a clean City View PNG (HUD hidden). Requires City View mode to be settled (mode == city).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Destination PNG path (defaults to <document-stem>_city.png)" }
                }
            }
        },
        {
            "name": "export_flythrough",
            "description": "Record a short clean cinematic orbit flythrough of City View as an animated GIF (HUD hidden, camera restored afterwards). Requires mode == city and waits until the GIF is written.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Destination GIF path (defaults to <document-stem>_flythrough.gif)" },
                    "duration": { "type": "number", "minimum": 2, "maximum": 15, "description": "Seconds to record (default 6)" },
                    "fps": { "type": "number", "minimum": 2, "maximum": 12, "description": "Frames per second (default 5)" }
                }
            }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rpc(ctx: &egui::Context, tx: &Sender<Request>, value: Value) -> Value {
        let (status, response) = handle_rpc(value.to_string().as_bytes(), ctx, tx);
        assert_eq!(status, 200);
        response.expect("JSON-RPC response")
    }

    #[test]
    fn initialize_and_tools_list_are_valid_mcp() {
        let ctx = egui::Context::default();
        let (tx, _rx) = mpsc::channel();
        let init = rpc(
            &ctx,
            &tx,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"} }
            }),
        );
        assert_eq!(init["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(init["result"]["serverInfo"]["name"], "wordman");
        assert!(init["result"]["capabilities"]["tools"].is_object());

        let listed = rpc(
            &ctx,
            &tx,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        );
        let tools = listed["result"]["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), TOOL_NAMES.len());
        for tool in tools {
            let name = tool["name"].as_str().expect("tool name");
            assert!(TOOL_NAMES.contains(&name), "unexpected tool {name}");
            assert_eq!(tool["inputSchema"]["type"], "object");
            assert!(tool["description"].is_string());
        }
    }

    #[test]
    fn notifications_get_202_and_unknown_methods_get_jsonrpc_error() {
        let ctx = egui::Context::default();
        let (tx, _rx) = mpsc::channel();
        let (status, response) = handle_rpc(
            br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &ctx,
            &tx,
        );
        assert_eq!(status, 202);
        assert!(response.is_none());

        let bad = rpc(
            &ctx,
            &tx,
            json!({ "jsonrpc": "2.0", "id": 9, "method": "does/not/exist" }),
        );
        assert_eq!(bad["error"]["code"], -32601);
    }
}
