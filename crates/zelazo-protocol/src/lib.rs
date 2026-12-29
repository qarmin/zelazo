mod client;
mod endpoint;
mod mcp;
mod replay;
mod rpc;
mod schema;
mod server;
mod transport;

pub use client::{Client, ClientError};
pub use endpoint::{Endpoint, EndpointError, Listener, Stream};
pub use mcp::{MCP_PROTOCOL_VERSION, McpServer, tools};
pub use replay::ReplayHooks;
pub use rpc::{
    AMBIGUOUS, DISPATCH_ERROR, HARNESS_ERROR, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, NO_SUCH_NODE,
    NO_SUCH_SCREEN, NO_WINDOW_FRAME, NOT_A_TEXT_FIELD, PARSE_ERROR, RENDER_ERROR, RpcError, TIMEOUT, WINDOW_BUSY,
    answer_requests, failure, parse_line, requests,
};
pub use schema::{
    ButtonDto, ClockParams, ClockResult, ExploreParams, ExploreResult, HelloResult, InputDto, InputResult, KeyDto,
    LintDto, LintsParams, LintsResult, LogEntryDto, LogParams, Method, ModifiersDto, PROTOCOL_FORMAT, PosesParams,
    ReferenceDiffDto, RegionDto, ReplayParams, ReplayResult, SampleParams, SampleResult, ScreenDto, ScreenShotDto,
    ScreensParams, ScreensResult, ScreenshotParams, ScreenshotResult, ScreenshotSource, SelectorDto, SetParams,
    SlowFramesParams, SlowFramesResult, ThemeDto, TreeParams, ValueDto, WINDOW_METHOD,
};
pub use server::{Server, WindowFrame};
pub use transport::{serve_lines, serve_mcp, serve_socket};
