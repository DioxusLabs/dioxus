use dioxus_vdom::Event;

pub type LoadEvent = Event<LoadData>;

pub struct LoadData {
    inner: Box<dyn HasLoadData>,
}

impl<E: HasLoadData> From<E> for LoadData {
    fn from(e: E) -> Self {
        Self { inner: Box::new(e) }
    }
}

impl std::fmt::Debug for LoadData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadData").finish()
    }
}

impl PartialEq for LoadData {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl LoadData {
    /// Create a new LoadData
    pub fn new(e: impl HasLoadData) -> Self {
        Self { inner: Box::new(e) }
    }

    /// Downcast this event to a concrete event type
    pub fn downcast<T: 'static>(&self) -> Option<&T> {
        self.inner.as_any().downcast_ref::<T>()
    }
}

#[cfg(feature = "serialize")]
/// A serialized version of LoadData
#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq, Clone)]
pub struct SerializedLoadData {}

#[cfg(feature = "serialize")]
impl From<&LoadData> for SerializedLoadData {
    fn from(_: &LoadData) -> Self {
        Self {}
    }
}

#[cfg(feature = "serialize")]
impl HasLoadData for SerializedLoadData {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(feature = "serialize")]
impl serde::Serialize for LoadData {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SerializedLoadData::from(self).serialize(serializer)
    }
}

#[cfg(feature = "serialize")]
impl<'de> serde::Deserialize<'de> for LoadData {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let data = SerializedLoadData::deserialize(deserializer)?;
        Ok(Self {
            inner: Box::new(data),
        })
    }
}

/// A trait for any object that has the data for a load or error event.
pub trait HasLoadData: std::any::Any {
    /// return self as Any
    fn as_any(&self) -> &dyn std::any::Any;
}
