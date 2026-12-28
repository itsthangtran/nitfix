//! Typed messages from a feature's input filter to its `on_signal`. The host carries them as JSON.

use crate::{FeatureId, Host};
use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

pub type Poster<M> = Box<dyn Fn(M) + Send + Sync>;

/// Each message arrives as `Signal::Custom`, for [`read`].
pub fn poster<M: Serialize + 'static>(host: &dyn Host, id: FeatureId) -> Poster<M> {
    let send = host.poster(id);
    // One that cannot be written arrives as null, which no message reads as.
    Box::new(move |message| send(serde_json::to_value(message).unwrap_or_default()))
}

pub fn read<M: DeserializeOwned>(message: &Value) -> Result<M> {
    M::deserialize(message).context("A message from the input filter could not be read")
}
