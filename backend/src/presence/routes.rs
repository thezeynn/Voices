use axum::routing::put;
use axum::Router;

use crate::presence::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/", put(handlers::update_presence))
}
