use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, put};

use crate::storage::Storage;
use crate::{api, files, pages, upload};

#[derive(Clone)]
pub struct AppState {
    pub storage: Arc<Storage>,
    pub max_upload_bytes: u64,
}

impl AppState {
    pub fn limit_mb(&self) -> u64 {
        self.max_upload_bytes / (1024 * 1024)
    }
}

pub fn build_router(state: AppState) -> Router {
    let body_limit = usize::try_from(state.max_upload_bytes).unwrap_or(usize::MAX);
    Router::new()
        .route("/", get(pages::index))
        .route("/projects/{project}", get(pages::project))
        .route("/usage", get(api::usage))
        .route("/api/version", get(api::version))
        .route("/api/projects", get(api::list_projects))
        .route("/api/projects/{project}", delete(api::delete_project))
        .route(
            "/api/projects/{project}/uploads",
            get(api::list_uploads).post(upload::create_upload),
        )
        .route("/api/projects/{project}/uploads/{id}", delete(api::delete_upload))
        .route("/api/projects/{project}/snapshots", get(api::list_snapshots))
        .route("/api/projects/{project}/snapshots/{id}", delete(api::delete_snapshot))
        .route(
            "/api/projects/{project}/comparisons",
            get(api::list_comparisons).post(api::create_comparison),
        )
        .route(
            "/api/projects/{project}/comparisons/{id}",
            delete(api::delete_comparison),
        )
        .route(
            "/api/projects/{project}/comparisons/{id}/favourite",
            put(api::set_favourite),
        )
        .route("/api/projects/{project}/uploads/{id}/thumbnail", get(files::thumbnail))
        .route("/p/{project}", get(files::serve))
        .route("/p/{project}/", get(files::serve))
        .route("/p/{project}/{*rest}", get(files::serve))
        .layer(DefaultBodyLimit::max(body_limit))
        .with_state(state)
}
