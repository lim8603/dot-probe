//! WASM bindings for `probe-event`.
//!
//! Activated by the `wasm` feature flag. Exposes `EventLog` and `RunBundle`
//! to JavaScript via `wasm-bindgen` + `serde-wasm-bindgen`.

// JS-facing FFI layer — pedantic Rust-doc and #[must_use] rules don't apply.
#![allow(
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::new_without_default
)]

use wasm_bindgen::prelude::*;

use crate::event_log::EventLog;
use crate::run_bundle::RunBundle;
use crate::types::SimTime;

/// JS-facing wrapper around [`EventLog`].
#[wasm_bindgen]
pub struct WasmEventLog {
    inner: EventLog,
}

#[wasm_bindgen]
impl WasmEventLog {
    /// Create an empty event log.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            inner: EventLog::new(),
        }
    }

    /// Deserialize events from a JSON array string.
    #[wasm_bindgen(js_name = "fromJson")]
    pub fn from_json(json: &str) -> Result<WasmEventLog, JsError> {
        let log = EventLog::from_json(json).map_err(|e| JsError::new(&e.to_string()))?;
        Ok(Self { inner: log })
    }

    /// Serialize all events to a JSON array string.
    #[wasm_bindgen(js_name = "toJson")]
    pub fn to_json(&self) -> Result<String, JsError> {
        self.inner
            .to_json()
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Number of recorded events.
    #[wasm_bindgen(getter)]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Whether the log is empty.
    #[wasm_bindgen(js_name = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Last recorded sim time in milliseconds.
    #[wasm_bindgen(js_name = "lastSimTimeMs")]
    pub fn last_sim_time_ms(&self) -> u64 {
        self.inner.last_sim_time().as_ms()
    }

    /// All events as a JS array.
    #[wasm_bindgen(js_name = "allEvents")]
    pub fn all_events(&self) -> Result<JsValue, JsError> {
        serde_wasm_bindgen::to_value(self.inner.events())
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Events within a sim time range (inclusive), in milliseconds.
    ///
    /// Rejects `from_ms > to_ms` with an error rather than silently
    /// returning an empty slice — client-supplied bounds reach this code
    /// directly, and the underlying slice indexing would otherwise panic.
    #[wasm_bindgen(js_name = "eventsInRange")]
    pub fn events_in_range(&self, from_ms: u64, to_ms: u64) -> Result<JsValue, JsError> {
        let events = self
            .inner
            .events_in_range(SimTime::from_ms(from_ms), SimTime::from_ms(to_ms))
            .map_err(|e| JsError::new(&e.to_string()))?;
        serde_wasm_bindgen::to_value(&events).map_err(|e| JsError::new(&e.to_string()))
    }

    /// Events matching a specific type name (e.g. `"MissionStarted"`).
    #[wasm_bindgen(js_name = "eventsByType")]
    pub fn events_by_type(&self, type_name: &str) -> Result<JsValue, JsError> {
        let events = self.inner.events_by_type(type_name);
        serde_wasm_bindgen::to_value(&events).map_err(|e| JsError::new(&e.to_string()))
    }
}

/// Parse a `RunBundle` JSON string into a JS object.
#[wasm_bindgen(js_name = "parseRunBundle")]
pub fn parse_run_bundle(json: &str) -> Result<JsValue, JsError> {
    let bundle: RunBundle =
        serde_json::from_str(json).map_err(|e| JsError::new(&e.to_string()))?;
    serde_wasm_bindgen::to_value(&bundle).map_err(|e| JsError::new(&e.to_string()))
}
