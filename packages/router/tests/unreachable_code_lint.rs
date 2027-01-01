//! Regression test for deriving `Routable` on routes whose segment error type is
//! uninhabited (e.g. `String` and `Vec<String>`). The generated `FromStr`
//! implementation must not trigger the `unreachable_code` lint.
#![deny(unreachable_code)]

use dioxus::prelude::*;
use std::str::FromStr;

#[component]
fn EchoString(s: String) -> Element {
    unimplemented!()
}

#[component]
fn CatchAll(segments: Vec<String>) -> Element {
    unimplemented!()
}

#[test]
fn string_dynamic_segment_derives_without_unreachable_code() {
    #[derive(Routable, Clone, PartialEq, Debug)]
    enum Route {
        #[route("/:s")]
        EchoString { s: String },
    }

    assert_eq!(
        Route::from_str("/hello").unwrap(),
        Route::EchoString {
            s: "hello".to_string()
        }
    );
}

#[test]
fn catch_all_segment_derives_without_unreachable_code() {
    #[derive(Routable, Clone, PartialEq, Debug)]
    enum Route {
        #[route("/:..segments")]
        CatchAll { segments: Vec<String> },
    }

    assert_eq!(
        Route::from_str("/a/b").unwrap(),
        Route::CatchAll {
            segments: vec!["a".to_string(), "b".to_string()]
        }
    );
}
