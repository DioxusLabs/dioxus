use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use serde::ser::{Impossible, Serializer};
use std::fmt::{self, Display};

/// RFC 3986 unreserved characters (`ALPHA / DIGIT / "-" / "." / "_" / "~"`) stay
/// unescaped; everything else (including `/`, `?`, `#`, `%`, spaces, and non-ASCII
/// UTF-8 bytes) is percent-encoded so a path capture stays a single segment and
/// round-trips through axum's `Path` percent-decoding.
const PATH_SEGMENT_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

fn percent_encode_segment(raw: &str) -> String {
    utf8_percent_encode(raw, PATH_SEGMENT_ENCODE_SET).to_string()
}

fn percent_encode_wildcard(raw: &str) -> String {
    raw.split('/')
        .map(percent_encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

#[derive(Debug)]
struct PathParamSerializeError(String);

impl Display for PathParamSerializeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PathParamSerializeError {}

impl serde::ser::Error for PathParamSerializeError {
    fn custom<T: Display>(msg: T) -> Self {
        Self(msg.to_string())
    }
}

fn unsupported(kind: &str) -> PathParamSerializeError {
    PathParamSerializeError(format!(
        "path parameter type `{kind}` cannot be serialized as a plain-text path segment"
    ))
}

struct PathParamSerializer;

impl Serializer for PathParamSerializer {
    type Ok = String;
    type Error = PathParamSerializeError;

    type SerializeSeq = Impossible<String, PathParamSerializeError>;
    type SerializeTuple = Impossible<String, PathParamSerializeError>;
    type SerializeTupleStruct = Impossible<String, PathParamSerializeError>;
    type SerializeTupleVariant = Impossible<String, PathParamSerializeError>;
    type SerializeMap = Impossible<String, PathParamSerializeError>;
    type SerializeStruct = Impossible<String, PathParamSerializeError>;
    type SerializeStructVariant = Impossible<String, PathParamSerializeError>;

    fn serialize_bool(self, v: bool) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_i8(self, v: i8) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_i16(self, v: i16) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_i32(self, v: i32) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_i64(self, v: i64) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_i128(self, v: i128) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_u8(self, v: u8) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_u16(self, v: u16) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_u32(self, v: u32) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_u64(self, v: u64) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_u128(self, v: u128) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_f32(self, v: f32) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_f64(self, v: f64) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_char(self, v: char) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_str(self, v: &str) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_string())
    }

    fn serialize_bytes(self, _v: &[u8]) -> Result<Self::Ok, Self::Error> {
        Err(unsupported("bytes"))
    }

    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        Err(unsupported("None"))
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<Self::Ok, Self::Error> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        Err(unsupported("unit"))
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<Self::Ok, Self::Error> {
        Err(unsupported("unit struct"))
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        Ok(variant.to_string())
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(unsupported("newtype variant"))
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Err(unsupported("seq"))
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        Err(unsupported("tuple"))
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        Err(unsupported("tuple struct"))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        Err(unsupported("tuple variant"))
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Err(unsupported("map"))
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Err(unsupported("struct"))
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        Err(unsupported("struct variant"))
    }
}

fn serialize_path_value<T: Serialize + ?Sized>(
    value: &T,
) -> Result<String, PathParamSerializeError> {
    value.serialize(PathParamSerializer)
}

#[doc(hidden)]
pub struct PathParamEncoder<'a, T: ?Sized>(pub &'a T);

#[doc(hidden)]
pub trait EncodePathParam {
    fn encode_path_segment(&self) -> String;
    fn encode_wildcard_path(&self) -> String;
}

impl<T: Serialize + Display + ?Sized> EncodePathParam for &&PathParamEncoder<'_, T> {
    fn encode_path_segment(&self) -> String {
        let raw = serialize_path_value(self.0).unwrap_or_else(|_| self.0.to_string());
        percent_encode_segment(&raw)
    }

    fn encode_wildcard_path(&self) -> String {
        let raw = serialize_path_value(self.0).unwrap_or_else(|_| self.0.to_string());
        percent_encode_wildcard(&raw)
    }
}

impl<T: Serialize + ?Sized> EncodePathParam for &PathParamEncoder<'_, T> {
    fn encode_path_segment(&self) -> String {
        let raw = serialize_path_value(self.0)
            .expect("path parameter must serialize to a plain-text scalar value");
        percent_encode_segment(&raw)
    }

    fn encode_wildcard_path(&self) -> String {
        let raw = serialize_path_value(self.0)
            .expect("wildcard path parameter must serialize to a plain-text scalar value");
        percent_encode_wildcard(&raw)
    }
}

impl<T: Display + ?Sized> EncodePathParam for PathParamEncoder<'_, T> {
    fn encode_path_segment(&self) -> String {
        percent_encode_segment(&self.0.to_string())
    }

    fn encode_wildcard_path(&self) -> String {
        percent_encode_wildcard(&self.0.to_string())
    }
}

#[cfg(test)]
#[allow(clippy::needless_borrow)]
mod tests {
    use super::*;
    use serde::Serialize;

    #[test]
    fn encodes_reserved_characters_in_single_segment() {
        let encode = |s: &str| (&&&PathParamEncoder(&s)).encode_path_segment();

        assert_eq!(encode("plain"), "plain");
        assert_eq!(encode("foo-bar_1.2~3"), "foo-bar_1.2~3");
        assert_eq!(encode("a b"), "a%20b");
        assert_eq!(encode("a/b"), "a%2Fb");
        assert_eq!(encode("a?b"), "a%3Fb");
        assert_eq!(encode("a#b"), "a%23b");
        assert_eq!(encode("100%"), "100%25");
        assert_eq!(encode("a%2Fb"), "a%252Fb");
        assert_eq!(encode("a+b"), "a%2Bb");
        assert_eq!(encode("héllo/世界"), "h%C3%A9llo%2F%E4%B8%96%E7%95%8C");
    }

    #[test]
    fn encodes_wildcard_segments_preserving_slashes() {
        let encode = |s: &str| (&&&PathParamEncoder(&s)).encode_wildcard_path();

        assert_eq!(encode("dir/sub/file.txt"), "dir/sub/file.txt");
        assert_eq!(
            encode("dir/a?b/c#d/100%/a%2Fb/hello world"),
            "dir/a%3Fb/c%23d/100%25/a%252Fb/hello%20world"
        );
    }

    #[test]
    fn prefers_serde_over_display_for_unit_enum() {
        #[derive(Serialize)]
        #[serde(rename_all = "kebab-case")]
        enum SortOrder {
            CreatedAt,
        }

        impl Display for SortOrder {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("DISPLAY_VALUE")
            }
        }

        let order = SortOrder::CreatedAt;
        assert_eq!(
            (&&&PathParamEncoder(&order)).encode_path_segment(),
            "created-at"
        );
    }

    #[test]
    fn supports_serde_only_types_without_display() {
        #[derive(Serialize)]
        #[serde(rename_all = "snake_case")]
        enum Kind {
            #[serde(rename = "a/b")]
            SlashKind,
        }

        #[derive(Serialize)]
        struct ItemSlug(String);

        let kind = Kind::SlashKind;
        assert_eq!((&&&PathParamEncoder(&kind)).encode_path_segment(), "a%2Fb");

        let slug = ItemSlug("hello/world?x=1".to_string());
        assert_eq!(
            (&&&PathParamEncoder(&slug)).encode_path_segment(),
            "hello%2Fworld%3Fx%3D1"
        );
    }

    #[test]
    fn falls_back_to_display_for_display_only_and_struct_types() {
        struct DisplayOnly(&'static str);
        impl Display for DisplayOnly {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.0)
            }
        }

        #[derive(Serialize)]
        struct StructWithDisplay {
            key: String,
        }
        impl Display for StructWithDisplay {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.key)
            }
        }

        let d = DisplayOnly("x/y?z");
        assert_eq!((&&&PathParamEncoder(&d)).encode_path_segment(), "x%2Fy%3Fz");

        let s = StructWithDisplay {
            key: "a#b%20c".to_string(),
        };
        assert_eq!(
            (&&&PathParamEncoder(&s)).encode_path_segment(),
            "a%23b%2520c"
        );
    }
}
