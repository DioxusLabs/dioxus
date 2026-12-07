use dioxus_vdom::Event;

pub type FocusEvent = Event<FocusData>;

pub struct FocusData {
    inner: Box<dyn HasFocusData>,
}

impl<E: HasFocusData> From<E> for FocusData {
    fn from(e: E) -> Self {
        Self { inner: Box::new(e) }
    }
}

impl std::fmt::Debug for FocusData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FocusData").finish()
    }
}

impl PartialEq for FocusData {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl FocusData {
    /// Create a new FocusData
    pub fn new(inner: impl HasFocusData + 'static) -> Self {
        Self {
            inner: Box::new(inner),
        }
    }

    /// Downcast this event data to a specific type
    #[inline(always)]
    pub fn downcast<T: 'static>(&self) -> Option<&T> {
        self.inner.as_any().downcast_ref::<T>()
    }

    /// Get the other element involved in this focus transition, if available.
    ///
    /// This is the browser's `FocusEvent.relatedTarget`. It is `None` when
    /// the renderer cannot provide a mounted element or the related target is
    /// not an element.
    #[inline]
    pub fn related_target(&self) -> Option<crate::MountedData> {
        self.inner.related_target()
    }
}

#[cfg(feature = "serialize")]
/// A serialized version of FocusData
#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq, Clone, Default)]
pub struct SerializedFocusData {}

#[cfg(feature = "serialize")]
impl From<&FocusData> for SerializedFocusData {
    fn from(_: &FocusData) -> Self {
        Self {}
    }
}

#[cfg(feature = "serialize")]
impl HasFocusData for SerializedFocusData {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(feature = "serialize")]
impl serde::Serialize for FocusData {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SerializedFocusData::from(self).serialize(serializer)
    }
}

#[cfg(feature = "serialize")]
impl<'de> serde::Deserialize<'de> for FocusData {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let data = SerializedFocusData::deserialize(deserializer)?;
        Ok(Self {
            inner: Box::new(data),
        })
    }
}

pub trait HasFocusData: std::any::Any {
    /// Return the other element involved in this focus transition, if available.
    fn related_target(&self) -> Option<crate::MountedData> {
        None
    }

    /// Return self as Any.
    fn as_any(&self) -> &dyn std::any::Any;
}

#[cfg(all(test, feature = "serialize"))]
mod tests {
    use super::{FocusData, SerializedFocusData};

    #[test]
    fn serialized_focus_data_has_no_related_target() {
        let data = FocusData::new(SerializedFocusData::default());

        assert!(data.related_target().is_none());
    }
}
