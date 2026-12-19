//! Turning a surface's raw message into a checked [`Envelope`].

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use ts_rs::TS;

use crate::call::{Call, Envelope};
use crate::surface::{Namespace, Surface, allowed};

/// The largest message a surface may send, in bytes.
pub const MAX_MESSAGE_BYTES: usize = 65_536;

/// The most [`Call::RingerDismiss`] may carry: there are at most 100 alarms and 20 timers.
const MAX_DISMISSED: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "error", content = "namespace", rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/gen/")]
pub enum BridgeError {
    /// Over [`MAX_MESSAGE_BYTES`]; refused before any parsing.
    TooBig,
    /// Not exactly one known call with exactly its fields, or a list that is too long.
    Malformed,
    /// A real call, but not one this surface may make.
    NotAllowed(Namespace),
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BridgeError::TooBig => f.write_str("message too big"),
            BridgeError::Malformed => f.write_str("malformed message"),
            BridgeError::NotAllowed(ns) => {
                let name = serde_json::to_value(ns)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default();
                write!(f, "not allowed: {name}")
            }
        }
    }
}

impl std::error::Error for BridgeError {}

/// Decodes one message from surface `s`: size first, then the exact shape,
/// then the surface's permission for the call's namespace.
///
/// "Exact shape" means the message is the canonical JSON the generated
/// TypeScript types describe. serde alone would also take structs written
/// as arrays (`[7, {...}]`), `"args": null` on calls without arguments and
/// other spellings; so after a strict decode (unknown fields and duplicate
/// keys rejected) the result is written back out and must equal the
/// message as parsed, except that a key whose value is `null` may be left
/// out. Key order and whitespace stay free.
pub fn decode(s: Surface, raw: &str) -> Result<Envelope, BridgeError> {
    if raw.len() > MAX_MESSAGE_BYTES {
        return Err(BridgeError::TooBig);
    }
    let env: Envelope = parse_exact(raw)?;
    if matches!(&env.body, Call::RingerDismiss { ids } if ids.len() > MAX_DISMISSED) {
        return Err(BridgeError::Malformed);
    }
    let ns = env.body.namespace();
    if !allowed(s, ns) {
        return Err(BridgeError::NotAllowed(ns));
    }
    Ok(env)
}

/// A strict decode of `raw` as `T`, which must also be exactly what `T`
/// writes back out (see [`decode`]).
fn parse_exact<T: DeserializeOwned + Serialize>(raw: &str) -> Result<T, BridgeError> {
    let value: T = serde_json::from_str(raw).map_err(|_| BridgeError::Malformed)?;
    let as_sent: Value = serde_json::from_str(raw).map_err(|_| BridgeError::Malformed)?;
    let canonical = serde_json::to_value(&value).map_err(|_| BridgeError::Malformed)?;
    if !same_shape(&canonical, &as_sent) {
        return Err(BridgeError::Malformed);
    }
    Ok(value)
}

/// Whether the message as sent is the canonical form. The one allowance
/// (ruling P9): a key missing from an object counts as present with `null`
/// when the canonical value there is `null`, because browsers' JSON.stringify
/// drops fields whose value is `undefined`. Any other missing or extra key,
/// and any other difference, fails.
fn same_shape(canonical: &Value, sent: &Value) -> bool {
    match (canonical, sent) {
        (Value::Object(c), Value::Object(s)) => {
            s.keys().all(|k| c.contains_key(k))
                && c.iter().all(|(k, cv)| match s.get(k) {
                    Some(sv) => same_shape(cv, sv),
                    None => cv.is_null(),
                })
        }
        (Value::Array(c), Value::Array(s)) => {
            c.len() == s.len() && c.iter().zip(s).all(|(cv, sv)| same_shape(cv, sv))
        }
        _ => canonical == sent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    // Call has no Option field yet; this stand-in has the shapes later calls
    // will (an optional field at the top and nested, a defaulted one).
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Standin {
        id: u32,
        label: Option<String>,
        inner: Inner,
        #[serde(default)]
        flag: bool,
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Inner {
        n: u32,
        note: Option<String>,
    }

    fn parse(raw: &str) -> Result<Standin, BridgeError> {
        parse_exact::<Standin>(raw)
    }

    /// Browsers' JSON.stringify drops fields whose value is `undefined`, and
    /// serde reads a missing Option as None: so a missing key counts as null.
    #[test]
    fn omitted_optional_equals_null() {
        let full = Standin {
            id: 1,
            label: None,
            inner: Inner { n: 2, note: None },
            flag: false,
        };
        for raw in [
            r#"{"id":1,"label":null,"inner":{"n":2,"note":null},"flag":false}"#,
            r#"{"id":1,"inner":{"n":2,"note":null},"flag":false}"#,
            r#"{"id":1,"label":null,"inner":{"n":2},"flag":false}"#,
            r#"{"id":1,"inner":{"n":2},"flag":false}"#,
        ] {
            assert_eq!(parse(raw), Ok(full.clone()), "{raw}");
        }
        let with_label = r#"{"id":1,"label":"x","inner":{"n":2},"flag":true}"#;
        assert_eq!(parse(with_label).unwrap().label.as_deref(), Some("x"));
    }

    #[test]
    fn omitted_non_null_key_still_fails() {
        // `flag` would be filled in by serde, but it writes back `false`, not null.
        assert_eq!(
            parse(r#"{"id":1,"label":null,"inner":{"n":2,"note":null}}"#),
            Err(BridgeError::Malformed)
        );
        // Extra keys, null where a key must be absent, and arrays still fail.
        for raw in [
            r#"{"id":1,"inner":{"n":2},"flag":false,"x":null}"#,
            r#"{"id":1,"inner":{"n":2,"x":null},"flag":false}"#,
            r#"{"id":1,"inner":[2,null],"flag":false}"#,
            r#"[1,null,{"n":2,"note":null},false]"#,
        ] {
            assert_eq!(parse(raw), Err(BridgeError::Malformed), "{raw}");
        }
    }
}
