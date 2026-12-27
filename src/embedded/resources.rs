use super::{Account, Error, host::Bytes};
use serde::Deserialize;
use serde_json::Value;
use std::fmt;
use zeroize::Zeroize;

/// Confidential JSON returned by the official core. Wiped on drop.
/// Operations without a result may return an empty body.
pub struct Response(pub(super) Bytes);
redacted_debug!(Response);

impl Response {
    /// Borrow the raw JSON. Treat its contents as plaintext secrets.
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
    /// Deserialize into a caller-selected type. The caller owns any copies.
    pub fn decode<'a, T: Deserialize<'a>>(&'a self) -> Result<T, Error> {
        serde_json::from_slice(&self.0).map_err(|_| Error::Decode)
    }
}

#[derive(serde::Serialize)]
#[serde(transparent)]
struct Payload(Value);
impl Drop for Payload {
    fn drop(&mut self) {
        fn wipe(value: &mut Value) {
            match value {
                Value::String(text) => text.zeroize(),
                Value::Array(entries) => entries.iter_mut().for_each(wipe),
                Value::Object(fields) => fields.values_mut().for_each(wipe),
                _ => {}
            }
        }
        wipe(&mut self.0)
    }
}

impl Account {
    pub(super) async fn resource(
        &self,
        method: &'static str,
        params: Value,
    ) -> Result<Response, Error> {
        self.invoke(method, Payload(params)).await.map(Response)
    }
}
