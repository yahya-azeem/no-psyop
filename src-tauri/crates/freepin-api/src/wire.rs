//! Local wire-value profile.
//!
//! The handoff normalizes brand tokens to `freepin` in the public/sanitized
//! artifacts. The live service may require the literal wire spellings in
//! content types, SDUI names and decoration ids. This module keeps
//! the default profile in the normalized `freepin` form and optionally loads
//! owner-local overrides from:
//!
//! `~/.config/freepin-api/wire.json` (mode 600, not committed)
//!
//! Supported JSON keys (all optional strings):
//! `namespace`, `voyager_accept_pb`, `voyager_accept_gql`,
//! `base_url`, `sdui_descriptor_url`, `app_bundle_id`, `x_li_track_app_id`.
//! `base_url` sets the direct HTTPS host used by `Api::live` / `LiveClient`.

use std::fs;
use std::path::PathBuf;

pub const DEFAULT_NAMESPACE: &str = "com.freepin";
pub const DEFAULT_VOYAGER_ACCEPT_PB: &str = "application/vnd.freepin.deduped+x-protobuf";
pub const DEFAULT_VOYAGER_ACCEPT_GQL: &str = "application/vnd.freepin.deduped+x-protobuf+2.0+gql";
pub const DEFAULT_SDUI_DESCRIPTOR_URL: &str = "https://www.freepin.com/sdui/flagship/dev/main.desc";
pub const DEFAULT_BASE_URL: &str = "https://www.freepin.com";
pub const DEFAULT_APP_BUNDLE_ID: &str = "com.freepin.app";
pub const DEFAULT_X_LI_TRACK_APP_ID: &str = "com.freepin.app";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireProfile {
    pub namespace: String,
    pub base_url: String,
    pub voyager_accept_pb: String,
    pub voyager_accept_gql: String,
    pub sdui_descriptor_url: String,
    pub app_bundle_id: String,
    pub x_li_track_app_id: String,
}

impl Default for WireProfile {
    fn default() -> Self {
        Self {
            namespace: DEFAULT_NAMESPACE.to_owned(),
            base_url: DEFAULT_BASE_URL.to_owned(),
            voyager_accept_pb: DEFAULT_VOYAGER_ACCEPT_PB.to_owned(),
            voyager_accept_gql: DEFAULT_VOYAGER_ACCEPT_GQL.to_owned(),
            sdui_descriptor_url: DEFAULT_SDUI_DESCRIPTOR_URL.to_owned(),
            app_bundle_id: DEFAULT_APP_BUNDLE_ID.to_owned(),
            x_li_track_app_id: DEFAULT_X_LI_TRACK_APP_ID.to_owned(),
        }
    }
}

impl WireProfile {
    /// `~/.config/freepin-api/wire.json`
    pub fn local_path() -> PathBuf {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(".config/freepin-api/wire.json")
    }

    pub fn from_json_str(json: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|e| format!("wire profile JSON: {e}"))?;
        let mut profile = Self::default();
        if let Some(obj) = value.as_object() {
            for (key, target) in [
                ("namespace", &mut profile.namespace),
                ("base_url", &mut profile.base_url),
                ("voyager_accept_pb", &mut profile.voyager_accept_pb),
                ("voyager_accept_gql", &mut profile.voyager_accept_gql),
                ("sdui_descriptor_url", &mut profile.sdui_descriptor_url),
                ("app_bundle_id", &mut profile.app_bundle_id),
                ("x_li_track_app_id", &mut profile.x_li_track_app_id),
            ] {
                if let Some(v) = obj.get(key).and_then(|v| v.as_str()) {
                    *target = v.to_owned();
                }
            }
        }
        Ok(profile)
    }

    pub fn load_path(path: &std::path::Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("read wire profile {}: {e}", path.display()))?;
        Self::from_json_str(&text)
    }

    pub fn load_local() -> Result<Self, String> {
        let path = Self::local_path();
        if !path.exists() {
            return Ok(Self::default());
        }
        Self::load_path(&path)
    }

    /// Resolve a normalized `com.freepin...` name to the configured namespace.
    /// Non-brand values are returned unchanged.
    pub fn resolve_name(&self, normalized: &str) -> String {
        if self.namespace == DEFAULT_NAMESPACE {
            return normalized.to_owned();
        }
        if let Some(rest) = normalized.strip_prefix(DEFAULT_NAMESPACE) {
            format!("{}{}", self.namespace, rest)
        } else {
            normalized.to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_profile_keeps_freepin_names() {
        let p = WireProfile::default();
        assert_eq!(
            p.resolve_name("com.freepin.sdui.flagshipnav.profile.Profile"),
            "com.freepin.sdui.flagshipnav.profile.Profile"
        );
    }

    #[test]
    fn profile_overrides_prefix_and_accepts() {
        let p = WireProfile::from_json_str(
            r#"{"namespace":"com.example","app_bundle_id":"com.example.app"}"#,
        )
        .unwrap();
        assert_eq!(
            p.resolve_name("com.freepin.sdui.flagshipnav.profile.Profile"),
            "com.example.sdui.flagshipnav.profile.Profile"
        );
        assert_eq!(p.app_bundle_id, "com.example.app");
        assert_eq!(p.voyager_accept_pb, DEFAULT_VOYAGER_ACCEPT_PB);
        assert_eq!(p.base_url, DEFAULT_BASE_URL);
    }

    #[test]
    fn profile_overrides_base_url() {
        let p = WireProfile::from_json_str(r#"{"base_url":"https://api.example.test"}"#).unwrap();
        assert_eq!(p.base_url, "https://api.example.test");
    }
}
