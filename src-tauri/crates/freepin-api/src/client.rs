//! High-level live client: API builders + direct HTTPS transport + JSON/protobuf
//! response extraction for profile posts and other app data.

use std::fmt;

use serde_json::Value;

use crate::api::Api;
use crate::auth::Session;
use crate::gql::{GqlValue, Operation};
use crate::http::{Method, RequestSpec};
use crate::sdui::{PageContext, SCREEN_FEED};
use crate::sdui_decode::{
    Post, ProfilePosts, decode_feed_posts_json_with_base, decode_profile_posts_json_with_base,
};
use crate::transport::{DirectTransport, Response, Transport, TransportError};
use crate::wire::WireProfile;
use crate::{gql, sdui};

#[derive(Debug)]
pub enum ClientError {
    Config(String),
    Transport(TransportError),
    HttpStatus { status: u16, body: String },
    Json(String),
    Decode(String),
    Auth(String),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClientError::Config(e) => write!(f, "config error: {e}"),
            ClientError::Transport(e) => write!(f, "transport error: {e:?}"),
            ClientError::HttpStatus { status, body } => {
                write!(f, "HTTP {status}: {body}")
            }
            ClientError::Json(e) => write!(f, "JSON error: {e}"),
            ClientError::Decode(e) => write!(f, "decode error: {e}"),
            ClientError::Auth(e) => write!(f, "auth error: {e}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<TransportError> for ClientError {
    fn from(value: TransportError) -> Self {
        Self::Transport(value)
    }
}

/// A live client bound to direct HTTPS + the authenticated session.
pub struct LiveClient {
    pub api: Api,
    pub transport: DirectTransport,
}

impl LiveClient {
    /// Build a live client using the local wire profile (including its direct
    /// `base_url`), direct HTTPS, and JSON negotiation for GraphQL, Voyager REST
    /// and SDUI.
    pub fn connect(session: Session) -> Result<Self, ClientError> {
        let api = Api::live(session)
            .map_err(ClientError::Config)?
            .with_json_negotiation(true);
        let transport = DirectTransport::default_https();
        Ok(Self { api, transport })
    }

    /// Build a live client with an explicit wire profile (useful in tests).
    pub fn with_wire_profile(session: Session, wire: WireProfile) -> Result<Self, ClientError> {
        let api = Api::new(session)
            .with_wire_profile(wire)
            .with_json_negotiation(true);
        let transport = DirectTransport::default_https();
        Ok(Self { api, transport })
    }

    pub fn send(&self, request: &RequestSpec) -> Result<Response, ClientError> {
        Ok(self.transport.send(request)?)
    }

    fn ensure_ok(response: &Response) -> Result<(), ClientError> {
        if (200..300).contains(&response.status) {
            return Ok(());
        }
        let preview_len = response.body.len().min(300);
        let body = String::from_utf8_lossy(&response.body[..preview_len]).into_owned();
        Err(ClientError::HttpStatus {
            status: response.status,
            body,
        })
    }

    pub fn get_json(&self, request: &RequestSpec) -> Result<Value, ClientError> {
        let response = self.send(request)?;
        Self::ensure_ok(&response)?;
        serde_json::from_slice(&response.body)
            .map_err(|e| ClientError::Json(format!("{e} (body {} bytes)", response.body.len())))
    }

    fn get_json_ok(&self, request: &RequestSpec) -> Result<Value, ClientError> {
        self.get_json(request)
    }

    pub fn get_bytes(&self, url: &str) -> Result<Response, ClientError> {
        let request = RequestSpec::new(Method::Get, url);
        let response = self.send(&request)?;
        Self::ensure_ok(&response)?;
        Ok(response)
    }

    // ------------------------------------------------------------------
    // Session validation, cookie-jar refresh, and login
    // ------------------------------------------------------------------

    /// Build a client from an Apple `Cookies.binarycookies` file and verify the
    /// session with `/mob/sso/you`.
    pub fn connect_with_cookie_jar(path: impl AsRef<std::path::Path>) -> Result<Self, ClientError> {
        let session = Session::from_binarycookies_file(path).map_err(ClientError::Decode)?;
        let client = Self::connect(session)?;
        if !client.validate_session()? {
            return Err(ClientError::Auth(
                "cookie jar did not yield a valid session".to_owned(),
            ));
        }
        Ok(client)
    }

    /// Check whether the current session is accepted by `/mob/sso/you`.
    pub fn validate_session(&self) -> Result<bool, ClientError> {
        let response = self.send(&self.api.get("/mob/sso/you", &[]))?;
        match response.status {
            200..=299 => Ok(true),
            401 | 403 => Ok(false),
            status => {
                let preview_len = response.body.len().min(200);
                Err(ClientError::HttpStatus {
                    status,
                    body: String::from_utf8_lossy(&response.body[..preview_len]).into_owned(),
                })
            }
        }
    }

    /// Replace the current session cookies/CSRF with fresh ones parsed from
    /// Apple `Cookies.binarycookies` bytes, then validate via `/mob/sso/you`.
    pub fn refresh_session_from_binarycookies(&mut self, bytes: &[u8]) -> Result<(), ClientError> {
        let session = Session::from_binarycookies(bytes).map_err(ClientError::Decode)?;
        self.api.session = session;
        if self.validate_session()? {
            Ok(())
        } else {
            Err(ClientError::Auth(
                "cookie jar session was rejected by /mob/sso/you".to_owned(),
            ))
        }
    }

    /// Refresh cookies from an Apple `Cookies.binarycookies` file (e.g. one
    /// pulled from the running app with `lcctl get`).
    pub fn refresh_session_from_cookie_jar(
        &mut self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<(), ClientError> {
        let bytes = std::fs::read(path.as_ref()).map_err(|e| {
            ClientError::Decode(format!("read cookie jar {}: {e}", path.as_ref().display()))
        })?;
        self.refresh_session_from_binarycookies(&bytes)
    }

    fn complete_login(&mut self, request: &RequestSpec) -> Result<Session, ClientError> {
        let response = self.send(request)?;
        if !(200..400).contains(&response.status) {
            let preview_len = response.body.len().min(300);
            return Err(ClientError::HttpStatus {
                status: response.status,
                body: String::from_utf8_lossy(&response.body[..preview_len]).into_owned(),
            });
        }
        let session =
            Session::from_set_cookie_headers(&response.headers).map_err(ClientError::Decode)?;
        self.api.session = session.clone();
        if self.validate_session()? {
            Ok(session)
        } else {
            Err(ClientError::Auth(
                "login response cookies were rejected by /mob/sso/you".to_owned(),
            ))
        }
    }

    /// Email/password direct login via `POST /uas/authenticate`; captures
    /// `Set-Cookie` headers into a new session and verifies it.
    ///
    /// Request form shape comes from the app binary strings; credential login
    /// was not exercised live because no account credentials are stored here.
    pub fn login_with_password(
        &mut self,
        session_key: &str,
        session_password: &str,
        session_redirect: &str,
        login_flow: Option<&str>,
    ) -> Result<Session, ClientError> {
        let request = self.api.uas_login_password(
            session_key,
            session_password,
            session_redirect,
            login_flow,
        );
        self.complete_login(&request)
    }

    /// Google ID-token direct login via `POST /uas/authenticate`.
    pub fn login_with_google_id_token(
        &mut self,
        session_key: &str,
        google_id_token: &str,
        session_redirect: &str,
    ) -> Result<Session, ClientError> {
        let request =
            self.api
                .uas_login_google_id_token(session_key, google_id_token, session_redirect);
        self.complete_login(&request)
    }

    /// Mid-token + password login via `POST /uas/authenticate`.
    pub fn login_with_mid_token(
        &mut self,
        session_mid_token: &str,
        session_password: &str,
        session_redirect: &str,
    ) -> Result<Session, ClientError> {
        let request =
            self.api
                .uas_login_mid_token(session_mid_token, session_password, session_redirect);
        self.complete_login(&request)
    }

    /// Apple credential login via `POST /uas/authenticate`.
    pub fn login_with_apple(
        &mut self,
        session_key: Option<&str>,
        session_password: Option<&str>,
        apple_id_token: &str,
        apple_auth_code: &str,
        session_redirect: &str,
    ) -> Result<Session, ClientError> {
        let request = self.api.uas_login_apple(
            session_key,
            session_password,
            apple_id_token,
            apple_auth_code,
            session_redirect,
        );
        self.complete_login(&request)
    }

    /// Complete the captured login-token exchange:
    /// `GET loginToken` followed by `POST upgrade`.
    pub fn login_with_token_exchange(
        &mut self,
        hashed_application_token: &str,
        redirect: &str,
    ) -> Result<Session, ClientError> {
        let first = self
            .api
            .checkpoint_login_token_exchange(hashed_application_token, redirect);
        let first_response = self.send(&first)?;
        Self::ensure_ok(&first_response)?;
        let token_value: Value = serde_json::from_slice(&first_response.body)
            .map_err(|e| ClientError::Json(format!("token exchange response: {e}")))?;
        let login_token = find_key_string(&token_value, "loginToken")
            .ok_or_else(|| ClientError::Decode("loginToken not found".to_owned()))?;
        let application_token = find_key_string(&token_value, "applicationToken")
            .unwrap_or_else(|| hashed_application_token.to_owned());
        let upgrade = self
            .api
            .checkpoint_login_token_upgrade(&application_token, &login_token);
        self.complete_login(&upgrade)
    }

    /// Call `POST /uas/directLogout` with a logout reason.
    pub fn logout_direct(&mut self, logout_reason: &str) -> Result<Response, ClientError> {
        let request = self.api.uas_direct_logout(logout_reason);
        self.send(&request)
    }

    // ------------------------------------------------------------------
    // Public JSON endpoints
    // ------------------------------------------------------------------

    pub fn apfc_config_raw(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.get("/apfc/config", &[]))
    }

    /// Decode the base64 `response` field of `/apfc/config` into its JSON object.
    pub fn apfc_config(&self) -> Result<Value, ClientError> {
        let outer = self.apfc_config_raw()?;
        let encoded = outer
            .get("response")
            .and_then(Value::as_str)
            .ok_or_else(|| ClientError::Decode("apfc config response missing".to_owned()))?;
        let decoded = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, encoded)
            .map_err(|e| ClientError::Decode(format!("apfc config base64: {e}")))?;
        serde_json::from_slice(&decoded)
            .map_err(|e| ClientError::Decode(format!("apfc config JSON: {e}")))
    }

    pub fn alerts(&self, count: u32) -> Result<Value, ClientError> {
        let request = self
            .api
            .get("/globalalerts/v1/alerts", &[("count", count.to_string())]);
        self.get_json_ok(&request)
    }

    pub fn realtime_timestamp(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.realtime_timestamp())
    }

    // ------------------------------------------------------------------
    // Session / viewer profile
    // ------------------------------------------------------------------

    pub fn sso_profile(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.get("/mob/sso/you", &[]))
    }

    pub fn voyager_me(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_me())
    }

    pub fn configuration(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_configuration())
    }

    /// Resolve the logged-in viewer's `urn:li:fsd_profile:...` URN.
    pub fn own_profile_urn(&self) -> Result<String, ClientError> {
        if let Ok(me) = self.voyager_me()
            && let Some(slug) = find_key_string(&me, "dashEntityUrn")
        {
            return Ok(slug);
        }
        let mirror = self.graphql_json(gql::DASH_MIRROR_PROFILE_BY_ME, None)?;
        find_key_string(&mirror, "entityUrn")
            .ok_or_else(|| ClientError::Decode("entityUrn not found".to_owned()))
    }

    /// Resolve the logged-in viewer's member identity (URN suffix used by
    /// `ProfileWithEntitiesByMemberIdentity` and REST profile queries).
    pub fn own_member_identity(&self) -> Result<String, ClientError> {
        let urn = self.own_profile_urn()?;
        urn.rsplit(':')
            .next()
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .ok_or_else(|| ClientError::Decode("member identity not found".to_owned()))
    }

    /// Resolve the logged-in viewer's public profile identifier (vanity slug).
    pub fn own_vanity(&self) -> Result<String, ClientError> {
        if let Ok(me) = self.voyager_me()
            && let Some(slug) = find_key_string(&me, "publicIdentifier")
        {
            return Ok(slug);
        }
        let mirror = self.graphql_json(gql::DASH_MIRROR_PROFILE_BY_ME, None)?;
        find_key_string(&mirror, "publicIdentifier")
            .ok_or_else(|| ClientError::Decode("publicIdentifier not found".to_owned()))
    }

    // ------------------------------------------------------------------
    // GraphQL JSON
    // ------------------------------------------------------------------

    pub fn graphql_json(
        &self,
        operation: Operation,
        variables: Option<GqlValue>,
    ) -> Result<Value, ClientError> {
        let request = self.api.graphql(operation, variables);
        self.get_json_ok(&request)
    }

    pub fn dash_mirror_profile_by_me(&self) -> Result<Value, ClientError> {
        self.graphql_json(gql::DASH_MIRROR_PROFILE_BY_ME, None)
    }

    pub fn profile_with_entities(&self, member_identity: &str) -> Result<Value, ClientError> {
        self.get_json_ok(
            &self
                .api
                .profile_with_entities_by_member_identity(member_identity),
        )
    }

    pub fn profile_tab_initial_cards(&self, profile_urn: &str) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.profile_tab_initial_cards(profile_urn))
    }

    pub fn profile_tab_deferred_cards(&self, profile_urn: &str) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.profile_tab_deferred_cards(profile_urn))
    }

    pub fn my_settings(&self) -> Result<Value, ClientError> {
        self.graphql_json(gql::MY_SETTINGS, None)
    }

    pub fn identity_privacy_settings(&self) -> Result<Value, ClientError> {
        self.graphql_json(gql::IDENTITY_PRIVACY_SETTINGS, None)
    }

    pub fn messaging_settings(&self) -> Result<Value, ClientError> {
        self.graphql_json(gql::GET_MESSAGING_SETTINGS, None)
    }

    pub fn notification_badge_counts(&self) -> Result<Value, ClientError> {
        self.graphql_json(gql::NOTIFICATIONS_DASH_BADGING_ITEM_COUNTS_ALL, None)
    }

    pub fn premium_super_like_status(&self) -> Result<Value, ClientError> {
        self.graphql_json(gql::DASH_PREMIUM_SUPER_LIKE_STATUS, None)
    }

    pub fn identity_module(&self) -> Result<Value, ClientError> {
        let vars = GqlValue::object(vec![("count", GqlValue::Int(10))]);
        self.graphql_json(gql::GET_IDENTITY_MODULE_BY_MODULE_TYPE, Some(vars))
    }

    pub fn recipient_suggestions(&self) -> Result<Value, ClientError> {
        let vars = GqlValue::object(vec![
            ("start", GqlValue::Int(0)),
            ("selectedRecipientUrns", GqlValue::List(Vec::new())),
            ("count", GqlValue::Int(40)),
        ]);
        self.graphql_json(
            gql::GET_RECIPIENT_SUGGESTIONS_BY_SELECTED_RECIPIENTS,
            Some(vars),
        )
    }

    pub fn organization_companies(&self) -> Result<Value, ClientError> {
        let vars = GqlValue::object(vec![
            ("start", GqlValue::Int(0)),
            (
                "viewerPermissions",
                GqlValue::object(vec![("canCreateOrganicShare", GqlValue::Bool(true))]),
            ),
            ("count", GqlValue::Int(50)),
        ]);
        self.graphql_json(
            gql::ORGANIZATION_COMPANIES_BY_VIEWER_PERMISSIONS,
            Some(vars),
        )
    }

    pub fn premium_feature_access(&self) -> Result<Value, ClientError> {
        let vars = GqlValue::object(vec![(
            "featureAccessTypes",
            GqlValue::list(vec![GqlValue::bare("CAN_ACCESS_MY_PREMIUM_V2")]),
        )]);
        self.graphql_json(
            gql::PREMIUM_FEATURE_ACCESS_BY_FEATURE_ACCESS_TYPES,
            Some(vars),
        )
    }

    pub fn premium_cancel_winback(&self) -> Result<Value, ClientError> {
        let vars = GqlValue::object(vec![
            (
                "upsellSlotType",
                GqlValue::bare("POST_CANCELLATION_IOS_WINBACK"),
            ),
            ("count", GqlValue::Int(10)),
        ]);
        self.graphql_json(gql::PREMIUM_CANCEL_FLOW_WINBACK_BY_UPSELL, Some(vars))
    }

    pub fn premium_upsell_by_slot_type(&self) -> Result<Value, ClientError> {
        let vars = GqlValue::object(vec![
            ("count", GqlValue::Int(10)),
            ("slotType", GqlValue::bare("FEED_BOTTOM_SHEET")),
        ]);
        self.graphql_json(gql::PREMIUM_UPSELL_SLOT_CONTENT_BY_SLOT_TYPE, Some(vars))
    }

    pub fn premium_upsell_by_slot_urn(&self, slot_urn: &str) -> Result<Value, ClientError> {
        let vars = GqlValue::object(vec![(
            "slotUrns",
            GqlValue::list(vec![GqlValue::bare(slot_urn)]),
        )]);
        self.graphql_json(gql::PREMIUM_UPSELL_SLOT_CONTENT_BY_SLOT_URNS, Some(vars))
    }

    pub fn sync_conversations(
        &self,
        mailbox_urn: &str,
        sync_token: &str,
    ) -> Result<Value, ClientError> {
        let vars = GqlValue::object(vec![
            ("count", GqlValue::Int(10)),
            ("mailboxUrn", GqlValue::bare(mailbox_urn)),
            ("syncToken", GqlValue::bare(sync_token)),
        ]);
        self.graphql_json(gql::SYNC_CONVERSATIONS, Some(vars))
    }

    // ------------------------------------------------------------------
    // Voyager REST JSON
    // ------------------------------------------------------------------

    pub fn contacts_member_email(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_contacts_member_email())
    }

    pub fn launchpad_views(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_launchpad_views())
    }

    pub fn lego_page_contents(&self, page_key: &str) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_lego_page_contents(page_key))
    }

    pub fn feed_package_recommendations(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_feed_package_recommendations())
    }

    pub fn identity_profile(&self, member_identity: &str) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_identity_profile(member_identity))
    }

    pub fn relationships_connections(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_relationships_connections())
    }

    pub fn premium_feature_access_rest(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_premium_feature_access())
    }

    pub fn chameleon_config(&self) -> Result<Value, ClientError> {
        self.get_json_ok(&self.api.voyager_segments_chameleon_config())
    }

    // ------------------------------------------------------------------
    // Profile posts / home feed (full decoded Post records)
    // ------------------------------------------------------------------

    /// Retrieve the all-posts screen for a profile and decode every post with
    /// author, text, article/media links, age/edited flags, reaction breakdown,
    /// comment/repost counts, and viewer state.
    pub fn profile_posts(&self, vanity_name: &str) -> Result<ProfilePosts, ClientError> {
        let plan = self.api.profile_posts_plan(vanity_name, None);
        let response = self.send(&plan.recent_activity_all_screen)?;
        Self::ensure_ok(&response)?;
        decode_profile_posts_json_with_base(&response.body, &self.api.base_url)
            .map_err(ClientError::Decode)
    }

    pub fn profile_posts_for_self(&self) -> Result<ProfilePosts, ClientError> {
        let vanity = self.own_vanity()?;
        self.profile_posts(&vanity)
    }

    /// Retrieve the main home feed screen and decode its posts.
    pub fn home_feed(&self) -> Result<Vec<Post>, ClientError> {
        let pages = PageContext::derived("p_flagship3_feed");
        let no_args: &[(String, crate::sdui::ArgValue)] = &[];
        let request = self
            .api
            .sdui_get_screen(&pages, SCREEN_FEED, no_args, false);
        let response = self.send(&request)?;
        Self::ensure_ok(&response)?;
        decode_feed_posts_json_with_base(&response.body, &self.api.base_url)
            .map_err(ClientError::Decode)
    }

    /// Decode posts from raw SDUI JSON body (e.g. a feed screen response).
    pub fn decode_posts_from_screen_json(&self, body: &[u8]) -> Result<Vec<Post>, ClientError> {
        decode_feed_posts_json_with_base(body, &self.api.base_url).map_err(ClientError::Decode)
    }

    /// Raw SDUI screen request builder helper for other screens.
    pub fn screen_json(&self, screen_name: &str, page_key: &str) -> Result<Value, ClientError> {
        let pages = PageContext::derived(page_key);
        let no_args: &[(String, crate::sdui::ArgValue)] = &[];
        let request = self
            .api
            .sdui_get_screen(&pages, screen_name, no_args, false);
        self.get_json_ok(&request)
    }

    /// Send any SDUI request built by `api` and return its decoded JSON body.
    pub fn sdui_json(&self, request: &RequestSpec) -> Result<Value, ClientError> {
        self.get_json_ok(request)
    }

    /// Reference to the underlying request factory.
    pub fn api(&self) -> &Api {
        &self.api
    }

    /// Reference to the underlying direct transport.
    pub fn transport(&self) -> &DirectTransport {
        &self.transport
    }
}

fn find_key_string(value: &Value, key: &str) -> Option<String> {
    match value {
        Value::Object(map) => {
            if let Some(found) = map.get(key).and_then(Value::as_str) {
                return Some(found.to_owned());
            }
            map.values().find_map(|v| find_key_string(v, key))
        }
        Value::Array(arr) => arr.iter().find_map(|v| find_key_string(v, key)),
        _ => None,
    }
}

// Re-export for convenience in callers that only use LiveClient helpers.
pub use sdui::SCREEN_FEED as FEED_SCREEN;
