use serde_json::{Value, json};
use zelazo_app::App;

use crate::{
    rpc::{INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, RpcError, failure, parse_line, success},
    schema::Method,
    server::Server,
};

zelazo_ir::named_enum! {
    /// The MCP methods answered here; notifications are taken by their prefix.
    enum McpMethod: "MCP method" {
        Initialize => "initialize",
        Ping => "ping",
        ToolsList => "tools/list",
        ToolsCall => "tools/call",
    }
}

const NOTIFICATIONS: &str = "notifications/";
const TOOL_PREFIX: &str = "zelazo_";

pub const MCP_PROTOCOL_VERSION: &str = "2025-06-18";

fn tool(method: Method, description: &str, mut properties: Value) -> Value {
    let mut tool = json!({"name": format!("{TOOL_PREFIX}{method}"), "description": description, "inputSchema": {"type": "object"}});
    if let Some(properties) = properties.as_object_mut() {
        properties.insert(
            "window".to_owned(),
            json!({"type": "integer", "description": "the window the call is about (hello lists them); the main one (0) without it"}),
        );
    }
    if let Some(schema) = tool.get_mut("inputSchema").and_then(Value::as_object_mut) {
        schema.insert("properties".to_owned(), properties);
    }
    tool
}

fn selector_schema() -> Value {
    json!({
        "description": "A node: {\"key\": \"save\"}, {\"idx\": [0, 1]} (child indices from the root), {\"point\": {\"x\": 10, \"y\": 20}} (window pixels), {\"at\": {\"key\": \"chart\", \"x\": 10, \"y\": 20}} (a point of that node from its top left corner) or {\"find\": {\"text\": \"Save\", \"contains\": \"Sav\", \"role\": \"button\", \"within\": \"toolbar\", \"nth\": 0}} (any of these fields; exactly one node must fit unless nth picks one)",
        "type": "object"
    })
}

/// The tools an agent sees; each maps to the method of the same name without the `zelazo_` prefix.
pub fn tools() -> Vec<Value> {
    vec![
        tool(
            Method::Tree,
            "Every node of the window with path, index path, role, name, state, rect, z order, what covers it and whether it was repainted; within cuts it to one subtree, interactive and text keep only nodes a user can press or read, visible drops hidden ones, on_screen keeps only what a user sees (not hidden and not scrolled or pushed out of the window); on_screen: false marks a node cut away whole. outline answers with a line per node (role, name, key, state, rect) indented by what it lies in, a tenth of the size: the way to read a screen, best with on_screen",
            json!({"within": selector_schema(), "interactive": {"type": "boolean"}, "text": {"type": "boolean"}, "visible": {"type": "boolean"}, "on_screen": {"type": "boolean"}, "paint": {"type": "boolean", "description": "add the fill, border and text colors each node has in this frame"}, "outline": {"type": "boolean", "description": "lines to read in place of the nodes as JSON"}}),
        ),
        tool(
            Method::Screenshot,
            "A PNG of the window, of one node, or of a region",
            json!({"target": selector_schema(), "region": {"type": "object", "properties": {"x": {"type": "integer"}, "y": {"type": "integer"}, "width": {"type": "integer"}, "height": {"type": "integer"}}}, "path": {"type": "string", "description": "write the PNG to this file and answer with its path only"}, "scene": {"type": "string", "description": "also write the whole frame's display list with its pictures to this file, for the replay tool"}, "source": {"type": "string", "enum": ["reference", "window"], "description": "reference (default): the frame of the CPU renderer; window: what the window's renderer drew, read back from the graphics card, with its distance from the reference"}, "frame": {"type": "integer", "description": "the number of a frame zelazo_frames keeps, in place of the present one (cut it with region, not target)"}, "overlay": {"type": "boolean", "description": "with source window: the debug overlay (frame times, counters) drawn over the picture"}}),
        ),
        tool(
            Method::Input,
            "Click, context_click (the right button), middle_click, back_click, forward_click (the side buttons), drag, swipe (a finger: scrolls what is under it; drag and swipe with ms are a flick that glides on), hold (a long press of ms milliseconds), hover, press_down, drag_over (the pointer moved over the target with the button of press_down held: a drag to look at half way), release, focus, pose (pose: hovered, pressed or focused - the target held in that state until pointer_leave), type_text, set_value (a number for a slider or a number box, a text in place of what a field holds), key, key_up (only the node that got the key's press hears it), scroll, pointer_leave, ime_preedit or ime_commit; the result holds every message the application took because of it; type_text without a target types into what has the focus",
            json!({
                "action": {"type": "string", "enum": ["click", "context_click", "middle_click", "back_click", "forward_click", "drag", "swipe", "hold", "hover", "press_down", "drag_over", "release", "focus", "pose", "type_text", "set_value", "key", "key_up", "scroll", "pointer_leave", "ime_preedit", "ime_commit", "hover_files", "drop_files", "pinch"]},
                "target": selector_schema(),
                "from": selector_schema(),
                "to": selector_schema(),
                "text": {"type": "string"},
                "value": {"type": ["number", "string"], "description": "set_value: the new value"},
                "ms": {"type": "integer", "description": "hold: how long the button stays down; drag and swipe: how long the move takes (a flick)"},
                "cursor": {"type": "integer", "description": "ime_preedit: byte offset of the input method's cursor in the text"},
                "cursor_end": {"type": "integer", "description": "ime_preedit: byte offset where the active segment starting at cursor ends"},
                "key": {"description": "tab, enter, space, escape, up, down, left, right, home, end, page_up, page_down, backspace, delete, insert, print_screen, context_menu, alt (pressed and let go alone), {\"f\": 5} or {\"char\": \"a\"}"},
                "modifiers": {"type": "object", "properties": {"shift": {"type": "boolean"}, "ctrl": {"type": "boolean"}, "alt": {"type": "boolean"}, "meta": {"type": "boolean"}}},
                "button": {"type": "string", "enum": ["primary", "secondary", "middle"], "description": "press_down, release and drag: the button, primary by default; another one drags only a node that takes it"},
                "clicks": {"type": "integer", "description": "2 for a double click, 3 for a triple click"},
                "dx": {"type": "number"},
                "dy": {"type": "number"},
                "pose": {"type": "string", "enum": ["hovered", "pressed", "focused"]},
                "scale": {"type": "number", "description": "pinch: how much a step of two fingers zooms, above 1 spreads, below 1 pinches"},
                "rotation": {"type": "number", "description": "pinch: how far a step of two fingers turns, in radians, positive clockwise"},
                "paths": {"type": "array", "items": {"type": "string"}, "description": "hover_files and drop_files: the files dragged from another application"}
            }),
        ),
        tool(
            Method::Diff,
            "What changed on the screen since the last zelazo_tree or zelazo_diff answer (or since the tree given as before), one sentence per change: nodes that appeared, disappeared, moved, changed size, text or state. Call it after an input instead of reading the whole tree again",
            json!({"before": {"type": "object", "description": "a whole answer of zelazo_tree to compare with"}, "paint": {"type": "boolean", "description": "also changes of the colors nodes are drawn with"}, "brief": {"type": "boolean", "description": "only the sentences, without the typed changes"}}),
        ),
        tool(
            Method::Frames,
            "The last frames that changed the picture, for what is gone before anybody can ask: call it with keep (how many) first, then do what flickers, then call it without arguments. Each frame has its number, the clock, why it was drawn, the first nodes that look otherwise than in the frame before (changed_nodes counts all) and those that went back to their look within 200 ms on their own (flickered). zelazo_screenshot with frame shows one. keep 0 stops",
            json!({"keep": {"type": "integer"}}),
        ),
        tool(
            Method::Sample,
            "An animation as a tape: does the input (optional, the arguments of zelazo_input), then moves the application clock to each moment of at_ms (milliseconds after the input, rising) and says in sentences what changed since the moment before, colors included, whether a transition is still running (animating) and whether something still glides after a flick (gliding; every frame of a glide is stepped on the way), and when the next timer of the application comes due (timer_in_ms: an animation the application drives with timers); within (a selector) keeps only one node and its inside",
            json!({"input": {"type": "object"}, "at_ms": {"type": "array", "items": {"type": "integer"}}, "within": {"type": "object"}}),
        ),
        tool(
            Method::Poses,
            "Puts every visible interactive node (or those within a selector) through hover, press and keyboard focus, one at a time, each taken back, and reports what each pose changed in sentences and what is wrong: new diagnostics, paint outside the node, a focus ring after a press, a disabled node that reacts. An empty problems list is the pass condition; path writes <path>.png (a row per node: at rest, then each pose) and <path>.json",
            json!({"within": selector_schema(), "poses": {"type": "array", "items": {"type": "string", "enum": ["hovered", "pressed", "focused"]}}, "path": {"type": "string"}, "brief": {"type": "boolean"}}),
        ),
        tool(
            Method::Lints,
            "What a user cannot read or use on the screen as it is now: text cut off, squeezed to an ellipsis or drawn over other text, controls that are out of reach, covered or without a size, a popup larger than the window, a box that should scroll and cannot, long lists built whole, faint text, oversized pictures; with rules phone also controls too small for a finger. Each with its node, numbers, what cuts or covers it and a hint; the same fault in every row of a list is one entry (also names the others). faults 0 is the pass condition; advice adds what is often meant (an ellipsis without a tooltip, a scroll inside a scroll); fit also tries text 1.25 and 1.5 times as large, a window a quarter narrower and lower, and texts a third longer, and adds what breaks only then, each with its case (the screen is put back afterwards)",
            json!({"rules": {"type": "string", "enum": ["desktop", "phone"]}, "advice": {"type": "boolean"}, "fit": {"type": "boolean"}}),
        ),
        tool(
            Method::SlowFrames,
            "Why the window stutters: the frames that took longer than a refresh of the display, slowest first, each as a sentence with the stage to blame (update, view, layout, scene, fonts, raster, paint, present), the message, node or count behind it and what mends it, and with the numbers. Call it with anew: true, do what is slow, call it again without. unchanged counts frames built for nothing. Headless there is no window's renderer, so paint and present are missing and only the application's own cost is judged; a debug build is many times slower than a release build",
            json!({"anew": {"type": "boolean"}, "budget_ms": {"type": "number"}}),
        ),
        tool(
            Method::Explore,
            "Acts the way a user can for steps (300) from seed: only controls that are shown, enabled, not covered and not marked destructive (and not in deny, and inside only when given), untried ones first; after every step checks the framework's invariants, a focus on a hidden or disabled node, a modal with no way out and the application's own check. passed with errors, warnings (a control that never does anything, an unmarked control that looks destructive, with design also text hard to read, controls too small for a finger and screens built under another), the steps before the first error and the controls never hit; report writes report.md, steps.jsonl and the tree and picture around the first error into a directory. On an application with live data live: true is required: no blind steps, unmarked destructive-looking controls are left alone and the first screen must have none unless allow_unmarked; step_ms paces the steps, max_seconds ends the run",
            json!({"seed": {"type": "integer"}, "steps": {"type": "integer"}, "deny": {"type": "array", "items": selector_schema()}, "only": {"type": "array", "items": selector_schema()}, "texts": {"type": "object", "description": "key of a field: values to type into it"}, "themes": {"type": "array", "items": {"type": "string", "enum": ["dark", "light", "neon", "high_contrast"]}}, "blind_percent": {"type": "integer"}, "keep_going": {"type": "boolean"}, "design": {"type": "string", "enum": ["desktop", "phone"]}, "live": {"type": "boolean"}, "allow_unmarked": {"type": "boolean"}, "step_ms": {"type": "integer"}, "max_seconds": {"type": "integer"}, "report": {"type": "string", "description": "a directory for the report"}}),
        ),
        tool(
            Method::Wait,
            "Block until the target names a node (gone: true - until it names none), applying results of background work meanwhile; an error of kind timeout after timeout_ms (5000). advance_ms moves the application clock before every look. still: true instead of a target moves the application clock a frame (advance_ms, 16) at a time until nothing glides after a flick and no transition runs; timeout_ms and elapsed_ms are then application milliseconds",
            json!({"target": selector_schema(), "gone": {"type": "boolean"}, "still": {"type": "boolean"}, "timeout_ms": {"type": "integer"}, "advance_ms": {"type": "integer"}}),
        ),
        tool(
            Method::Clock,
            "Advance the application clock (milliseconds) and deliver finished background tasks",
            json!({"advance_ms": {"type": "integer"}}),
        ),
        tool(
            Method::Stats,
            "Counts of the last frame: commands, repaint cost, damage, diagnostics",
            json!({}),
        ),
        tool(
            Method::Diagnostics,
            "Everything the framework complains about in the current frame, with codes, nodes and hints",
            json!({}),
        ),
        tool(
            Method::Log,
            "The messages the application received, in order, with the clock at that moment; with after only those past that seq",
            json!({"after": {"type": "integer"}}),
        ),
        tool(
            Method::Screens,
            "Without arguments lists the registered screen states; with screen and state photographs that state (PNG, tree, stats) in the current theme and window",
            json!({"screen": {"type": "string"}, "state": {"type": "string"}}),
        ),
        tool(
            Method::Record,
            "The typed message log of the application as JSON, to save and replay later",
            json!({}),
        ),
        tool(
            Method::Replay,
            "Rebuild the application from a log returned by zelazo_record: {\"log\": {...}}",
            json!({"log": {"type": "object"}}),
        ),
        tool(
            Method::Clipboard,
            "The text on the application's own clipboard (never the system's); with text it is set first, so a following Ctrl+V pastes it",
            json!({"text": {"type": "string"}}),
        ),
        tool(
            Method::Tray,
            "The icon the application keeps in the tray: its tooltip and its menu with the key of every item (null when it has none); press \"click\" presses the icon and {\"item\": \"quit\"} the item with that key, and the answer is the tray after it",
            json!({"press": {"description": "\"click\" or {\"item\": key}"}}),
        ),
        tool(
            Method::Set,
            "Switch the theme: {\"theme\": {\"builtin\": \"light\"}} (or \"system\": light, dark or high contrast as the desktop prefers), {\"theme\": {\"toml\": \"...\"}} or {\"theme\": {\"path\": \"brand.toml\"}} (a file with [light] and [dark] follows the desktop). Change a node of the running view: {\"node\": {\"target\": {\"key\": \"save\"}, \"patch\": {\"layout\": {\"gap\": 12}}}} merges into the node's name, description, state, layer, layout, style, cursor or kind and answers with the node (an empty patch only answers: the layout and style the view gave it); {\"node\": {\"target\": ..., \"reset\": true}} or {\"reset_nodes\": true} take changes back",
            json!({"theme": {"type": "object"}, "node": {"type": "object"}, "reset_nodes": {"type": "boolean"}}),
        ),
    ]
}

/// The same server seen through the Model Context Protocol: `initialize`, `tools/list` and `tools/call` over lines of JSON.
pub struct McpServer<A: App> {
    inner: Server<A>,
}

impl<A: App> McpServer<A> {
    pub fn new(inner: Server<A>) -> Self {
        Self { inner }
    }

    pub fn server_mut(&mut self) -> &mut Server<A> {
        &mut self.inner
    }

    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let request = match parse_line(line) {
            Ok(request) => request,
            Err(refused) => return Some(refused.to_string()),
        };
        let id = request.get("id").cloned();
        let Some(method) = request.get("method").and_then(Value::as_str) else {
            return Some(
                failure(
                    &id.unwrap_or(Value::Null),
                    &RpcError::new(INVALID_REQUEST, "a request needs a string `method`"),
                )
                .to_string(),
            );
        };
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        let result = self.dispatch(method, &params);
        let id = id?;
        Some(
            match result {
                Ok(value) => success(&id, &value),
                Err(error) => failure(&id, &error),
            }
            .to_string(),
        )
    }

    fn dispatch(&mut self, method: &str, params: &Value) -> Result<Value, RpcError> {
        let Ok(known) = method.parse::<McpMethod>() else {
            return if method.starts_with(NOTIFICATIONS) {
                Ok(Value::Null)
            } else {
                Err(RpcError::new(METHOD_NOT_FOUND, format!("unknown method {method:?}")))
            };
        };
        match known {
            McpMethod::Initialize => Ok(json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "zelazo", "version": env!("CARGO_PKG_VERSION")}
            })),
            McpMethod::Ping => Ok(json!({})),
            McpMethod::ToolsList => Ok(json!({"tools": tools()})),
            McpMethod::ToolsCall => self.call_tool(params),
        }
    }

    /// A failing tool is a result with `isError`, not a protocol error, so the agent can read why and try again.
    fn call_tool(&mut self, params: &Value) -> Result<Value, RpcError> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "tools/call needs a tool `name`"))?;
        let method = name
            .strip_prefix(TOOL_PREFIX)
            .and_then(|method| method.parse::<Method>().ok())
            .filter(|_| tools().iter().any(|tool| tool["name"] == name))
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, format!("unknown tool {name:?}")))?;
        let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
        Ok(match self.inner.call_method(method, arguments) {
            Ok(value) => json!({"content": content_of(method, &value), "isError": false}),
            Err(error) => {
                json!({"content": [{"type": "text", "text": format!("{} ({})", error.message, error.data.map_or(String::new(), |d| d.to_string()))}], "isError": true})
            }
        })
    }
}

fn content_of(method: Method, value: &Value) -> Value {
    if method == Method::Screenshot {
        let size = format!("{}x{}", value["width"], value["height"]);
        if let Some(path) = value["path"].as_str() {
            return json!([{"type": "text", "text": format!("{size} written to {path}")}]);
        }
        return json!([{"type": "image", "data": value["data_base64"], "mimeType": value["mime"]}, {"type": "text", "text": size}]);
    }
    if let (Method::Tree, Some(lines)) = (method, value["lines"].as_array()) {
        let lines: Vec<&str> = lines.iter().filter_map(Value::as_str).collect();
        return json!([{"type": "text", "text": lines.join("\n")}]);
    }
    json!([{"type": "text", "text": value.to_string()}])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_prefixed_name_a_description_and_an_object_schema() {
        let list = tools();
        assert_eq!(list.len(), 21);
        for entry in &list {
            assert!(entry["name"].as_str().is_some_and(|n| n.starts_with(TOOL_PREFIX)));
            assert!(entry["description"].as_str().is_some_and(|d| d.len() > 10));
            assert_eq!(entry["inputSchema"]["type"], "object");
        }
    }

    #[test]
    fn screenshot_content_is_an_image_plus_its_size() {
        let content = content_of(
            Method::Screenshot,
            &json!({"width": 3, "height": 2, "mime": "image/png", "data_base64": "AAAA"}),
        );
        assert_eq!(
            content[0],
            json!({"type": "image", "data": "AAAA", "mimeType": "image/png"})
        );
        assert_eq!(content[1]["text"], "3x2");
        assert_eq!(content_of(Method::Tree, &json!({"a": 1}))[0]["type"], "text");
    }
}
