use mido_protocol::{
    core_protocol_schemas, CoreEvent, JsonSchema, MIDO_PROTOCOL_VERSION, MIDO_SDK_VERSION,
};
use serde_json::Value;
use std::collections::BTreeMap;

pub fn protocol_version() -> &'static str {
    MIDO_PROTOCOL_VERSION
}
pub fn sdk_version() -> &'static str {
    MIDO_SDK_VERSION
}
pub fn schemas() -> BTreeMap<&'static str, JsonSchema> {
    core_protocol_schemas()
}

pub fn round_trip_event(event: &CoreEvent) -> Result<CoreEvent, String> {
    let value = serde_json::to_value(event).map_err(|error| error.to_string())?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn validate_json(schema_name: &str, value: &Value) -> Result<(), String> {
    let schemas = schemas();
    let schema = schemas
        .get(schema_name)
        .ok_or_else(|| format!("unknown schema: {schema_name}"))?;
    mido_protocol::validate_schema(schema, value, schema_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mido_protocol::{CoreEvent, CoreEventBase};

    #[test]
    fn exposes_versions_and_round_trips_event() {
        assert_eq!(protocol_version(), "mido.protocol.v1");
        let event = CoreEvent::TextDelta {
            base: CoreEventBase {
                event_id: "event-1".into(),
                sequence: 1,
                run_id: "run-1".into(),
                message_id: "message-1".into(),
                timestamp: "2026-12-05T00:00:00.000Z".into(),
                trace: None,
            },
            text_id: "text-1".into(),
            delta: "hello".into(),
        };
        assert_eq!(round_trip_event(&event).expect("round trip"), event);
    }

    #[test]
    fn validates_request_against_shared_schema() {
        validate_json("runStartRequest", &serde_json::json!({"messages":[]}))
            .expect("valid request");
    }
}
