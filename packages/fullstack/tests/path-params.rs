#![cfg(not(feature = "server"))]

use axum::{Json, Router, extract::Path, routing::get as axum_get};
use dioxus_fullstack::{ServerFnResult, get, payloads::Query, set_server_url};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum SortOrder {
    CreatedAt,
    #[serde(rename = "a/b")]
    SlashVariant,
}

impl fmt::Display for SortOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NOT_SERDE_NAME")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SerdeOnlyKind {
    FastTrack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ItemSlug(String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct TaggedItem {
    id: String,
    tag: String,
}

#[derive(Debug, Deserialize)]
struct TagQuery {
    tag: String,
}

#[get("/api/items/:id")]
async fn echo_item(id: String) -> ServerFnResult<String> {
    Ok(id)
}

#[get("/api/scalars/{num}/{flag}")]
async fn echo_scalars(num: i32, flag: bool) -> ServerFnResult<(i32, bool)> {
    Ok((num, flag))
}

#[get("/api/tagged/{id}?tag")]
async fn echo_tagged_item(id: String, tag: String) -> ServerFnResult<TaggedItem> {
    Ok(TaggedItem { id, tag })
}

#[get("/api/files/*path")]
async fn echo_wildcard(path: String) -> ServerFnResult<String> {
    Ok(path)
}

#[get("/api/sort/{order}")]
async fn echo_sort(order: SortOrder) -> ServerFnResult<SortOrder> {
    Ok(order)
}

#[get("/api/kind/{kind}")]
async fn echo_kind(kind: SerdeOnlyKind) -> ServerFnResult<SerdeOnlyKind> {
    Ok(kind)
}

#[get("/api/slug/{slug}")]
async fn echo_slug(slug: ItemSlug) -> ServerFnResult<ItemSlug> {
    Ok(slug)
}

#[tokio::test]
async fn path_params_round_trip_through_axum() {
    let app = Router::new()
        .route(
            "/api/items/{id}",
            axum_get(|Path((id,)): Path<(String,)>| async move { Json(id) }),
        )
        .route(
            "/api/scalars/{num}/{flag}",
            axum_get(|Path((num, flag)): Path<(i32, bool)>| async move { Json((num, flag)) }),
        )
        .route(
            "/api/tagged/{id}",
            axum_get(
                |Path((id,)): Path<(String,)>, Query(query): Query<TagQuery>| async move {
                    Json(TaggedItem { id, tag: query.tag })
                },
            ),
        )
        .route(
            "/api/files/{*path}",
            axum_get(|Path((path,)): Path<(String,)>| async move { Json(path) }),
        )
        .route(
            "/api/sort/{order}",
            axum_get(|Path((order,)): Path<(SortOrder,)>| async move { Json(order) }),
        )
        .route(
            "/api/kind/{kind}",
            axum_get(|Path((kind,)): Path<(SerdeOnlyKind,)>| async move { Json(kind) }),
        )
        .route(
            "/api/slug/{slug}",
            axum_get(|Path((slug,)): Path<(ItemSlug,)>| async move { Json(slug) }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let server_url: &'static str = Box::leak(format!("http://{addr}").into_boxed_str());
    set_server_url(server_url);

    // Reserved characters, spaces, percent escapes, and non-ASCII UTF-8
    for value in [
        "plain",
        "foo-bar_1.2~3",
        "a b",
        "a/b",
        "a?b",
        "a#b",
        "100%",
        "a%2Fb",
        "a+b",
        "héllo/世界",
    ] {
        let got = echo_item(value.to_string()).await.unwrap();
        assert_eq!(got, value, "failed to round-trip path capture {value:?}");
    }

    // Scalars (signed int, bool)
    assert_eq!(echo_scalars(-42, true).await.unwrap(), (-42, true));

    // Path capture combined with query params
    let tagged = echo_tagged_item("a/b?c#d%2F".to_string(), "q=1&2".to_string())
        .await
        .unwrap();
    assert_eq!(
        tagged,
        TaggedItem {
            id: "a/b?c#d%2F".to_string(),
            tag: "q=1&2".to_string(),
        }
    );

    // Wildcard preserves slash-separated segments while encoding reserved characters
    for path in ["dir/sub/file.txt", "dir/a?b/c#d/100%/a%2Fb/hello world"] {
        let got = echo_wildcard(path.to_string()).await.unwrap();
        assert_eq!(got, path, "failed to round-trip wildcard path {path:?}");
    }

    // Enum whose Display differs from its serde representation
    assert_eq!(
        echo_sort(SortOrder::CreatedAt).await.unwrap(),
        SortOrder::CreatedAt
    );
    assert_eq!(
        echo_sort(SortOrder::SlashVariant).await.unwrap(),
        SortOrder::SlashVariant
    );

    // Serde-only enum and newtype struct without Display
    assert_eq!(
        echo_kind(SerdeOnlyKind::FastTrack).await.unwrap(),
        SerdeOnlyKind::FastTrack
    );
    assert_eq!(
        echo_slug(ItemSlug("a/b?c#d%2F".to_string())).await.unwrap(),
        ItemSlug("a/b?c#d%2F".to_string())
    );

    server.abort();
}
