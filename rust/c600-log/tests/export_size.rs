//! A legal export must never change carrier or bytes, or become unreadable.
//! Crossing the decoded limit must never lose the exact attempted byte count
//! (including escapes and LF), or mistake a different refusal for that limit.

use c600_kernel::json::Value;
use c600_log::{code, wire, Gate};

#[test]
fn existing_bytes_round_trip() {
    for n in [250_000, 250_001] {
        let text = "a".repeat(n - 3);
        let raw = format!("\"{text}\"\n").into_bytes();
        let old = if n == 250_000 { raw } else { wire::gzip_stored(&raw) };
        let value = Value::String(text);
        assert_eq!(wire::decode(&old).unwrap(), value);
        assert!(wire::encode(&value).unwrap() == old);
    }
}

#[test]
fn exact_attempt_after_escaping() {
    let mut text = "x".repeat(67_108_864 - 3);
    text.push_str("é\n");
    let refusal = wire::encode(&Value::String(text)).unwrap_err();
    assert_eq!((refusal.code, refusal.gate), (code::PERSISTENCE_SIZE, Gate::Format));
    let size = refusal.decoded_bytes.unwrap();
    assert_eq!((size.attempted, size.limit), (67_108_868, 67_108_864));
    let deep = (0..65).fold(Value::Null, |item, _| Value::Array(vec![item]));
    assert_eq!(wire::encode(&deep).unwrap_err().decoded_bytes, None);
}
