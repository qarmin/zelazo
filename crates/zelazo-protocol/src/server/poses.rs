use std::path::Path;

use zelazo_app::App;
use zelazo_test::{PoseSweep, Selector};

use super::Server;
use crate::{
    rpc::RpcError,
    schema::{PosesParams, PosesResult},
};

impl<A: App> Server<A> {
    pub(super) fn poses(&mut self, params: PosesParams) -> Result<PosesResult, RpcError> {
        let options = PoseSweep {
            within: params.within.map(Selector::from),
            poses: params.poses,
            pictures: params.path.is_some(),
        };
        let report = self.harness.sweep_poses(&options)?;
        if let Some(path) = params.path {
            let path = Path::new(&path);
            let dir = path.parent().unwrap_or(Path::new("."));
            let stem = path.file_name().and_then(|name| name.to_str()).unwrap_or("poses");
            report.write(dir, stem)?;
        }
        Ok(PosesResult {
            visited: report.looks.len(),
            problems: report.problems(),
            looks: if params.brief { Vec::new() } else { report.looks },
        })
    }
}
