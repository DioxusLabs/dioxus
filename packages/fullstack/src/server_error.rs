use axum::response::{IntoResponse, Response};
use dioxus_fullstack_core::{HttpError, RequestError, ServerFnError};
use std::fmt;

/// A [`ServerFnError`] that can be returned from a hand-written axum handler.
///
/// `ServerFnError` lives in `dioxus-fullstack-core`, which does not depend on axum, so it cannot
/// implement [`IntoResponse`] itself. `ServerFnError`, [`HttpError`], `anyhow::Error` and the other
/// error types `ServerFnError` converts from also convert into `ServerError`, so `?` works in
/// handlers returning `Result<T, ServerError>`, and `ServerError` converts back into `ServerFnError`.
///
/// ```rust, no_run
/// # use dioxus_fullstack::{ServerError, ServerFnError};
/// async fn handler() -> Result<String, ServerError> {
///     let value: u32 = "42".parse().map_err(ServerFnError::new)?;
///     Ok(value.to_string())
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerError(pub ServerFnError);

impl ServerError {
    /// Get the inner [`ServerFnError`].
    pub fn into_inner(self) -> ServerFnError {
        self.0
    }
}

macro_rules! impl_from_for_server_error {
    ($($ty:ty),*) => {
        $(
            impl From<$ty> for ServerError {
                fn from(value: $ty) -> Self {
                    Self(value.into())
                }
            }
        )*
    };
}

impl_from_for_server_error!(
    ServerFnError,
    HttpError,
    RequestError,
    anyhow::Error,
    serde_json::Error
);

impl From<ServerError> for ServerFnError {
    fn from(value: ServerError) -> Self {
        value.0
    }
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for ServerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

impl IntoResponse for ServerError {
    fn into_response(self) -> Response {
        self.0.into_http_response().into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::StatusCode;

    fn response_parts(err: ServerError) -> (StatusCode, String, String) {
        let resp = err.into_response();
        let status = resp.status();
        let content_type = resp.headers()[http::header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .to_string();
        let body = futures::executor::block_on(axum::body::to_bytes(resp.into_body(), usize::MAX))
            .unwrap();
        (
            status,
            content_type,
            String::from_utf8(body.to_vec()).unwrap(),
        )
    }

    #[test]
    fn into_response_keeps_status() {
        let err = ServerError::from(HttpError::new(StatusCode::CONFLICT, "taken"));
        let (status, content_type, body) = response_parts(err);
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(content_type, "application/json");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&body).unwrap(),
            serde_json::json!({ "error": "taken" })
        );
    }

    #[test]
    fn anyhow_into_response_is_500() {
        let err = ServerError::from(anyhow::anyhow!("boom"));
        let (status, _, body) = response_parts(err);
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&body).unwrap(),
            serde_json::json!({ "error": "boom" })
        );
    }

    #[test]
    fn round_trips_through_server_fn_error() {
        fn inner() -> Result<(), ServerError> {
            Err(HttpError::new(StatusCode::NOT_FOUND, "missing"))?
        }
        fn outer() -> Result<(), ServerFnError> {
            inner()?;
            Ok(())
        }
        assert_eq!(
            outer().unwrap_err(),
            ServerFnError::ServerError {
                message: "missing".into(),
                code: 404,
                details: None,
            }
        );
    }
}
