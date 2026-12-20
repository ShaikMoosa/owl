//! `owl://v1/<action-id>` automation grammar.
//!
//! This is Owl's own namespace. Every URI is resolved through the same Rust
//! action registry as menus, IPC and global shortcuts. Unknown actions or
//! parameters fail closed before any UI event is emitted.

use crate::actions::{ActionCategory, find};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;
use url::Url;

pub const DEEP_LINK_SCHEME: &str = "owl";
pub const DEEP_LINK_VERSION: &str = "v1";
pub const MAX_URI_LENGTH: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeepLinkPolicy {
    /// Safe to route to the renderer immediately.
    Allowed,
    /// The renderer must show explicit confirmation before executing.
    RequiresConfirmation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepLinkRequest {
    pub api_version: String,
    pub action_id: String,
    pub parameters: BTreeMap<String, String>,
    pub policy: DeepLinkPolicy,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DeepLinkError {
    #[error("URI is too long")]
    TooLong,
    #[error("URI is not valid: {0}")]
    InvalidUri(String),
    #[error("unsupported scheme; only owl is accepted")]
    WrongScheme,
    #[error("URI user information, ports and fragments are not allowed")]
    ForbiddenComponent,
    #[error("unsupported Owl automation version {0}")]
    UnsupportedVersion(String),
    #[error("unknown Owl action: {0}")]
    UnknownAction(String),
    #[error("parameter {key:?} is not allowed for {action_id}")]
    UnknownParameter { action_id: String, key: String },
    #[error("parameter {key:?} is repeated")]
    DuplicateParameter { key: String },
    #[error("parameter {key:?} has an invalid value: {reason}")]
    InvalidParameter { key: String, reason: String },
}

pub fn parse_deep_link(input: &str) -> Result<DeepLinkRequest, DeepLinkError> {
    if input.len() > MAX_URI_LENGTH {
        return Err(DeepLinkError::TooLong);
    }
    let url = Url::parse(input).map_err(|error| DeepLinkError::InvalidUri(error.to_string()))?;
    if url.scheme() != DEEP_LINK_SCHEME {
        return Err(DeepLinkError::WrongScheme);
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return Err(DeepLinkError::ForbiddenComponent);
    }
    let version = url.host_str().unwrap_or_default();
    if version != DEEP_LINK_VERSION {
        return Err(DeepLinkError::UnsupportedVersion(version.to_string()));
    }
    let path = url.path().strip_prefix('/').unwrap_or(url.path());
    if path.is_empty() || path.contains('/') || path.contains('%') {
        return Err(DeepLinkError::UnknownAction(path.to_string()));
    }
    let action = find(path).ok_or_else(|| DeepLinkError::UnknownAction(path.to_string()))?;
    let mut parameters = BTreeMap::new();
    for (key, value) in url.query_pairs() {
        let key = key.into_owned();
        let value = value.into_owned();
        if parameters.contains_key(&key) {
            return Err(DeepLinkError::DuplicateParameter { key });
        }
        if !parameter_allowed(action.category, &key) {
            return Err(DeepLinkError::UnknownParameter {
                action_id: action.id.to_string(),
                key,
            });
        }
        validate_parameter(&key, &value)?;
        parameters.insert(key, value);
    }
    let policy = if action.mutates_data || action.id == "app.quit" {
        DeepLinkPolicy::RequiresConfirmation
    } else {
        DeepLinkPolicy::Allowed
    };
    Ok(DeepLinkRequest {
        api_version: DEEP_LINK_VERSION.into(),
        action_id: action.id.to_string(),
        parameters,
        policy,
    })
}

/// Encode a valid registry action into the canonical Owl URI. Round-trips
/// through the same validation used for incoming requests.
pub fn encode_deep_link(
    action_id: &str,
    parameters: &BTreeMap<String, String>,
) -> Result<String, DeepLinkError> {
    if find(action_id).is_none() {
        return Err(DeepLinkError::UnknownAction(action_id.to_string()));
    }
    let mut url = Url::parse(&format!("{DEEP_LINK_SCHEME}://{DEEP_LINK_VERSION}/"))
        .map_err(|error| DeepLinkError::InvalidUri(error.to_string()))?;
    url.set_path(action_id);
    if !parameters.is_empty() {
        let mut query = url.query_pairs_mut();
        for (key, value) in parameters {
            query.append_pair(key, value);
        }
    }
    let rendered = url.to_string();
    parse_deep_link(&rendered)?;
    Ok(rendered)
}

fn parameter_allowed(category: ActionCategory, key: &str) -> bool {
    match key {
        "asset" => matches!(
            category,
            ActionCategory::Overlay
                | ActionCategory::Library
                | ActionCategory::Editor
                | ActionCategory::Recording
        ),
        "display" | "delay" | "format" | "label" => {
            matches!(
                category,
                ActionCategory::Capture | ActionCategory::Recording
            )
        }
        _ => false,
    }
}

fn validate_parameter(key: &str, value: &str) -> Result<(), DeepLinkError> {
    let invalid = |reason: &str| {
        Err(DeepLinkError::InvalidParameter {
            key: key.to_string(),
            reason: reason.to_string(),
        })
    };
    if value.is_empty() || value.chars().any(char::is_control) {
        return invalid("empty or control characters are not allowed");
    }
    match key {
        "asset" => {
            if value.len() > 128
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return invalid("asset must be 1-128 letters, digits, dash or underscore");
            }
        }
        "display" => {
            let valid = matches!(value, "active" | "all")
                || value.parse::<u8>().is_ok_and(|index| index <= 32);
            if !valid {
                return invalid("display must be active, all or an index from 0 to 32");
            }
        }
        "delay" => {
            if !value.parse::<u8>().is_ok_and(|seconds| seconds <= 60) {
                return invalid("delay must be 0-60 seconds");
            }
        }
        "format" => {
            if !matches!(value, "png" | "jpeg" | "webp") {
                return invalid("format must be png, jpeg or webp");
            }
        }
        "label" => {
            if value.chars().count() > 120 {
                return invalid("label must be at most 120 characters");
            }
        }
        _ => return invalid("unsupported parameter"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn valid_uri_maps_to_same_registry_action() {
        let parsed =
            parse_deep_link("owl://v1/capture.all_in_one?display=2&delay=3&format=png").unwrap();
        assert_eq!(parsed.action_id, "capture.all_in_one");
        assert!(find(&parsed.action_id).is_some());
        assert_eq!(parsed.parameters["display"], "2");
        assert_eq!(parsed.api_version, "v1");
        assert_eq!(parsed.policy, DeepLinkPolicy::Allowed);
    }

    #[test]
    fn dangerous_and_mutating_actions_require_confirmation() {
        assert_eq!(
            parse_deep_link("owl://v1/overlay.upload?asset=abc_123")
                .unwrap()
                .policy,
            DeepLinkPolicy::RequiresConfirmation
        );
        assert_eq!(
            parse_deep_link("owl://v1/app.quit").unwrap().policy,
            DeepLinkPolicy::RequiresConfirmation
        );
    }

    #[test]
    fn invalid_actions_scheme_and_parameters_fail_closed() {
        assert_eq!(
            parse_deep_link("cleanshot://capture.area").unwrap_err(),
            DeepLinkError::WrongScheme
        );
        assert_eq!(
            parse_deep_link("owl://v1/shell.exec").unwrap_err(),
            DeepLinkError::UnknownAction("shell.exec".into())
        );
        assert!(matches!(
            parse_deep_link("owl://v1/capture.area?path=etc"),
            Err(DeepLinkError::UnknownParameter { .. })
        ));
        assert!(matches!(
            parse_deep_link("owl://v1/capture.area?delay=999"),
            Err(DeepLinkError::InvalidParameter { .. })
        ));
        assert!(matches!(
            parse_deep_link("owl://v1/capture.area?delay=1&delay=2"),
            Err(DeepLinkError::DuplicateParameter { .. })
        ));
        assert_eq!(
            parse_deep_link("owl://v2/capture.area").unwrap_err(),
            DeepLinkError::UnsupportedVersion("v2".into())
        );
        assert_eq!(
            parse_deep_link("owl://user@v1/capture.area").unwrap_err(),
            DeepLinkError::ForbiddenComponent
        );
    }

    #[test]
    fn encode_roundtrips_quoted_unicode_and_parameters() {
        let encoded = encode_deep_link(
            "capture.window",
            &params(&[("label", "Owl — 截屏 / QA & launch"), ("delay", "3")]),
        )
        .unwrap();
        assert!(encoded.contains("%20") || encoded.contains("+"));
        let decoded = parse_deep_link(&encoded).unwrap();
        assert_eq!(decoded.parameters["label"], "Owl — 截屏 / QA & launch");
        assert_eq!(decoded.parameters["delay"], "3");
        assert_eq!(decoded.action_id, "capture.window");
    }

    #[test]
    fn oversized_or_control_character_input_is_rejected() {
        assert_eq!(
            parse_deep_link(&format!(
                "owl://v1/capture.area?label={}",
                "a".repeat(MAX_URI_LENGTH)
            ))
            .unwrap_err(),
            DeepLinkError::TooLong
        );
        assert!(matches!(
            parse_deep_link("owl://v1/capture.area?label=bad%00label"),
            Err(DeepLinkError::InvalidParameter { .. })
        ));
        assert!(matches!(
            encode_deep_link("not.real", &BTreeMap::new()),
            Err(DeepLinkError::UnknownAction(_))
        ));
    }
}
