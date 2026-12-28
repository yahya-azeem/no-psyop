//! High-level offline request builders for the captured freepin API.
//!
//! Every method returns a [`RequestSpec`]; nothing here opens a connection.
//! The auth/session values are supplied by the caller.

use crate::auth::{ClientMetadata, Session};
use crate::gql::{GqlValue, Operation};
use crate::http::{Method, RequestSpec, build_url};
use crate::sdui::{
    self, ACTION_LOAD_MAIN_PROFILE_ACTIVITY_POSTS, ArgValue, COMPONENT_PROFILE_CARDS_ACTIVITY,
    PAGE_FEED_LIST, PAGE_PROFILE_ALL_CONTENT, PAGE_PROFILE_RECENT_ACTIVITY, PAGE_PROFILE_VIEW,
    PAGER_ACTIVITY_DETAIL, PROFILE_ACTIVITY_ALL_SCREEN_INSTANCE, PROFILE_ACTIVITY_SCREEN_INSTANCE,
    PROFILE_SCREEN_INSTANCE, PageContext, PageRef, SCREEN_PROFILE,
    SCREEN_PROFILE_RECENT_ACTIVITY_ALL, SduiClientHeader,
};
use crate::wire::WireProfile;
use crate::{gql, http};

pub const DEFAULT_BASE_URL: &str = "https://www.freepin.com";

pub const VOYAGER_SYMBOL_TABLE: &str = "voyager-22270";
pub const LIX_SYMBOL_TABLE: &str = "lixfrontend-69";

pub const ACCEPT_VOYAGER_PB: &str = "application/vnd.freepin.deduped+x-protobuf";
pub const ACCEPT_VOYAGER_GQL: &str = "application/vnd.freepin.deduped+x-protobuf+2.0+gql";
pub const ACCEPT_SDUI_PB: &str = "application/x-protobuf";
pub const ACCEPT_SDUI_STREAM: &str = "application/x-protobuf,application/x-li-protobuf-stream";
pub const SDUI_DESCRIPTOR_URL: &str = "https://www.freepin.com/sdui/flagship/dev/main.desc";

/// Opaque per-SDUI-call header material. Defaults are placeholders for dry-run
/// construction; populate from the client state if the requests are ever sent.
#[derive(Clone, Debug)]
pub struct SduiHttpContext {
    pub page_instance_suffix: String,
    pub page_forest_id: String,
    pub traceparent: String,
    pub tracestate: String,
    pub actor: String,
}

impl Default for SduiHttpContext {
    fn default() -> Self {
        Self {
            page_instance_suffix: "AAAAAAAAAAAAAAAAAAAAAA==".to_owned(),
            page_forest_id: "0000000000000000000000".to_owned(),
            traceparent: "00-00000000000000000000000000000000-0000000000000000-00".to_owned(),
            tracestate: "freepin=0000000000000000".to_owned(),
            actor: String::new(),
        }
    }
}

impl SduiHttpContext {
    pub fn page_instance(&self, page_key: &str) -> String {
        format!("urn:li:page:{page_key};{}", self.page_instance_suffix)
    }
}

/// Offline API client/request factory.
#[derive(Clone, Debug)]
pub struct Api {
    pub base_url: String,
    pub session: Session,
    pub metadata: ClientMetadata,
    pub sdui_client: SduiClientHeader,
    pub sdui_http: SduiHttpContext,
    pub wire: WireProfile,
    /// When true, GraphQL/REST/SDUI request JSON responses instead of protobuf.
    pub json_negotiation: bool,
}

impl Api {
    pub fn new(session: Session) -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_owned(),
            session,
            metadata: ClientMetadata::default(),
            sdui_client: SduiClientHeader::default(),
            sdui_http: SduiHttpContext::default(),
            wire: WireProfile::default(),
            json_negotiation: false,
        }
    }

    /// Convenience entry point for live direct use: builds the request factory
    /// and applies `~/.config/freepin-api/wire.json` if present (including its
    /// direct `base_url` and wire values).
    pub fn live(session: Session) -> Result<Self, String> {
        Self::new(session).with_local_wire_profile()
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn with_metadata(mut self, metadata: ClientMetadata) -> Self {
        self.metadata = metadata;
        self
    }

    pub fn with_sdui_client(mut self, client: SduiClientHeader) -> Self {
        self.sdui_client = client;
        self
    }

    pub fn with_sdui_http(mut self, http: SduiHttpContext) -> Self {
        self.sdui_http = http;
        self
    }

    /// Apply a wire-value profile (namespace/content types/descriptor/bundle id).
    /// Ask GraphQL/REST/SDUI endpoints for JSON responses where supported.
    pub fn with_json_negotiation(mut self, enabled: bool) -> Self {
        self.json_negotiation = enabled;
        self
    }

    pub fn with_wire_profile(mut self, wire: WireProfile) -> Self {
        self.metadata.app_id = wire.x_li_track_app_id.clone();
        self.sdui_client.bundle_id = wire.app_bundle_id.clone();
        self.base_url = wire.base_url.clone();
        self.wire = wire;
        self
    }

    /// Load `~/.config/freepin-api/wire.json` if present, else keep normalized defaults.
    pub fn with_local_wire_profile(self) -> Result<Self, String> {
        let wire = WireProfile::load_local()?;
        Ok(self.with_wire_profile(wire))
    }

    fn common_headers(&self, accept: &str) -> Vec<(String, String)> {
        let mut headers = vec![("accept".to_owned(), accept.to_owned())];
        headers.extend(self.session.headers());
        headers.push(("x-li-track".to_owned(), self.metadata.x_li_track()));
        headers.push(("x-restli-protocol-version".to_owned(), "2.0.0".to_owned()));
        headers
    }

    fn voyager_headers(&self, accept: &str) -> Vec<(String, String)> {
        let accept = if self.json_negotiation {
            "application/json"
        } else {
            accept
        };
        let mut headers = self.common_headers(accept);
        headers.push((
            "x-restli-symbol-table-name".to_owned(),
            VOYAGER_SYMBOL_TABLE.to_owned(),
        ));
        headers
    }

    // ------------------------------------------------------------------
    // Voyager GraphQL
    // ------------------------------------------------------------------

    pub fn graphql(&self, op: Operation, variables: Option<GqlValue>) -> RequestSpec {
        self.graphql_with_page_instance(op, variables, None)
    }

    pub fn graphql_with_page_instance(
        &self,
        op: Operation,
        variables: Option<GqlValue>,
        page_instance: Option<&str>,
    ) -> RequestSpec {
        let mut query = vec![
            ("queryId", op.query_id.to_owned()),
            ("queryName", op.query_name.to_owned()),
        ];
        if let Some(vars) = variables {
            query.push(("variables", vars.render()));
        }
        let url = build_url(&self.base_url, "/voyager/api/graphql", &query);
        let mut headers = self.voyager_headers(&self.wire.voyager_accept_gql);
        headers.push(("x-li-graphql-pegasus-client".to_owned(), "true".to_owned()));
        if let Some(pi) = page_instance {
            headers.push(("x-li-page-instance".to_owned(), pi.to_owned()));
        }
        RequestSpec::new(Method::Get, url).headers(headers)
    }

    pub fn dash_mirror_profile_by_me(&self) -> RequestSpec {
        self.graphql(gql::DASH_MIRROR_PROFILE_BY_ME, None)
    }

    pub fn profile_with_entities_by_member_identity(&self, member_identity: &str) -> RequestSpec {
        let vars = GqlValue::object(vec![
            ("memberIdentity", GqlValue::bare(member_identity)),
            ("count", GqlValue::Int(1)),
        ]);
        self.graphql(gql::PROFILE_WITH_ENTITIES_BY_MEMBER_IDENTITY, Some(vars))
    }

    pub fn profile_tab_initial_cards(&self, profile_urn: &str) -> RequestSpec {
        let vars = GqlValue::object(vec![
            ("count", GqlValue::Int(50)),
            ("profileUrn", GqlValue::bare(profile_urn)),
        ]);
        self.graphql(gql::PROFILE_TAB_INITIAL_CARDS, Some(vars))
    }

    pub fn profile_tab_deferred_cards(&self, profile_urn: &str) -> RequestSpec {
        let vars = GqlValue::object(vec![
            ("count", GqlValue::Int(50)),
            ("profileUrn", GqlValue::bare(profile_urn)),
        ]);
        self.graphql(gql::PROFILE_TAB_DEFERRED_CARDS, Some(vars))
    }

    // ------------------------------------------------------------------
    // Voyager REST GET
    // ------------------------------------------------------------------

    pub fn voyager_get(&self, path: &str, query: &[(&str, String)], accept: &str) -> RequestSpec {
        let url = build_url(&self.base_url, path, query);
        RequestSpec::new(Method::Get, url).headers(self.voyager_headers(accept))
    }

    pub fn voyager_configuration(&self) -> RequestSpec {
        self.voyager_get(
            "/voyager/api/voyagerConfiguration",
            &[],
            &self.wire.voyager_accept_pb,
        )
    }

    pub fn voyager_me(&self) -> RequestSpec {
        self.voyager_get("/voyager/api/voyagerMe", &[], &self.wire.voyager_accept_pb)
    }

    pub fn voyager_contacts_member_email(&self) -> RequestSpec {
        self.voyager_get(
            "/voyager/api/voyagerContactsDashMemberEmailAddress",
            &[
                ("count", "10".to_owned()),
                (
                    "decorationId",
                    self.wire.resolve_name(
                        "com.freepin.voyager.dash.deco.contacts.MemberEmailAddress-1",
                    ),
                ),
                ("q", "findEmailForVerification".to_owned()),
                ("start", "0".to_owned()),
            ],
            &self.wire.voyager_accept_gql,
        )
    }

    pub fn voyager_launchpad_views(&self) -> RequestSpec {
        self.voyager_get(
            "/voyager/api/voyagerLaunchpadDashLaunchpadViews",
            &[
                ("count", "10".to_owned()),
                (
                    "decorationId",
                    self.wire
                        .resolve_name("com.freepin.voyager.dash.deco.launchpad.LaunchpadView-88"),
                ),
                ("launchpadContext", "TAKEOVER".to_owned()),
                ("q", "context".to_owned()),
                ("start", "0".to_owned()),
            ],
            &self.wire.voyager_accept_gql,
        )
    }

    pub fn voyager_lego_page_contents(&self, page_key: &str) -> RequestSpec {
        self.voyager_get(
            "/voyager/api/voyagerLegoDashPageContents",
            &[
                (
                    "decorationId",
                    self.wire
                        .resolve_name("com.freepin.voyager.dash.deco.segments.PageContent-1"),
                ),
                ("pageKey", page_key.to_owned()),
                ("q", "pageKeyAndSlotId".to_owned()),
            ],
            &self.wire.voyager_accept_gql,
        )
    }

    pub fn voyager_feed_package_recommendations(&self) -> RequestSpec {
        self.voyager_get(
            "/voyager/api/voyagerFeedPackageRecommendations",
            &[
                ("count", "10".to_owned()),
                ("q", "entityCriteriaRecommendations".to_owned()),
                ("start", "0".to_owned()),
                (
                    "supportedEntityTypes",
                    "List(ORGANIZATION,GROUP)".to_owned(),
                ),
            ],
            &self.wire.voyager_accept_pb,
        )
    }

    pub fn voyager_identity_profile(&self, member_identity: &str) -> RequestSpec {
        self.voyager_get(
            "/voyager/api/voyagerIdentityDashProfiles",
            &[
                ("count", "1".to_owned()),
                (
                    "decorationId",
                    self.wire.resolve_name(
                        "com.freepin.voyager.dash.deco.identity.profile.TopCardSecondaryData-57",
                    ),
                ),
                ("memberIdentity", member_identity.to_owned()),
                ("q", "memberIdentity".to_owned()),
            ],
            &self.wire.voyager_accept_gql,
        )
    }

    pub fn voyager_premium_feature_access(&self) -> RequestSpec {
        self.voyager_get(
            "/voyager/api/voyagerPremiumFeatureAccess",
            &[(
                "decorationId",
                self.wire
                    .resolve_name("com.freepin.voyager.deco.premium.JobAnalyticsFeatureAccess-10"),
            )],
            &self.wire.voyager_accept_gql,
        )
    }

    pub fn voyager_segments_chameleon_config(&self) -> RequestSpec {
        self.voyager_get(
            "/voyager/api/voyagerSegmentsDashChameleonConfig",
            &[(
                "decorationId",
                self.wire
                    .resolve_name("com.freepin.voyager.dash.deco.segments.ChameleonConfigItem-1"),
            )],
            &self.wire.voyager_accept_gql,
        )
    }

    pub fn voyager_relationships_connections(&self) -> RequestSpec {
        self.voyager_get(
            "/voyager/api/voyagerRelationshipsDashConnections",
            &[
                ("count", "50".to_owned()),
                (
                    "decorationId",
                    self.wire.resolve_name(
                        "com.freepin.voyager.dash.deco.relationships.ConnectionsCollection-15",
                    ),
                ),
                ("q", "search".to_owned()),
                ("sortType", "RECENTLY_ADDED".to_owned()),
                ("start", "0".to_owned()),
            ],
            &self.wire.voyager_accept_gql,
        )
    }

    /// POST action with `x-restli-method: ACTION`.
    pub fn voyager_action(
        &self,
        path: &str,
        action: &str,
        accept: &str,
        body: Vec<u8>,
        body_kind: http::BodyKind,
    ) -> RequestSpec {
        let url = build_url(&self.base_url, path, &[("action", action.to_owned())]);
        let mut headers = self.voyager_headers(accept);
        headers.push(("x-restli-method".to_owned(), "ACTION".to_owned()));
        RequestSpec::new(Method::Post, url)
            .headers(headers)
            .body(body, body_kind)
    }

    pub fn voyager_onboarding_check_resume(&self) -> RequestSpec {
        self.voyager_action(
            "/voyager/api/voyagerOnboardingDashOnboardingStep",
            "checkResumeOnboarding",
            &self.wire.voyager_accept_gql,
            Vec::new(),
            http::BodyKind::Empty,
        )
    }

    /// POST create for widget impression events; returns 201 in the capture.
    pub fn voyager_widget_impression_events(&self, protobuf2_body: Vec<u8>) -> RequestSpec {
        let url = build_url(
            &self.base_url,
            "/voyager/api/voyagerLegoDashWidgetImpressionEvents",
            &[],
        );
        let mut headers = self.voyager_headers(&self.wire.voyager_accept_gql);
        headers.push(("x-restli-method".to_owned(), "CREATE".to_owned()));
        headers.push((
            "content-type".to_owned(),
            "application/x-protobuf2; symbol-table=voyager-22270".to_owned(),
        ));
        RequestSpec::new(Method::Post, url)
            .headers(headers)
            .body(protobuf2_body, http::BodyKind::Protobuf2)
    }

    // ------------------------------------------------------------------
    // SDUI requests
    // ------------------------------------------------------------------

    fn sdui_headers(
        &self,
        accept: &str,
        message_type: &str,
        entity_kind: &str,
        name: &str,
        page_key: &str,
        include_trace: bool,
    ) -> Vec<(String, String)> {
        let effective_accept = if self.json_negotiation && accept != ACCEPT_SDUI_STREAM {
            "application/json"
        } else {
            accept
        };
        let mut headers = self.common_headers(effective_accept);
        headers.push((
            "content-type".to_owned(),
            format!(
                "application/x-protobuf;desc=\"{}\";messageType=\"proto.sdui.{message_type}\"",
                self.wire.sdui_descriptor_url
            ),
        ));
        headers.push((
            "x-li-page-instance".to_owned(),
            self.sdui_http.page_instance(page_key),
        ));
        headers.push((
            "x-li-entity-urn".to_owned(),
            format!("urn:li:{entity_kind}:{name}"),
        ));
        if include_trace {
            headers.push((
                "x-li-pageforestid".to_owned(),
                self.sdui_http.page_forest_id.clone(),
            ));
            headers.push(("x-li-actor".to_owned(), self.sdui_http.actor.clone()));
            headers.push((
                "x-li-traceparent".to_owned(),
                self.sdui_http.traceparent.clone(),
            ));
            headers.push((
                "x-li-tracestate".to_owned(),
                self.sdui_http.tracestate.clone(),
            ));
        }
        headers
    }

    #[allow(clippy::too_many_arguments)]
    fn sdui_post(
        &self,
        api_path: &str,
        name: &str,
        entity_kind: &str,
        message_type: &str,
        accept: &str,
        page_key: &str,
        body: Vec<u8>,
        include_trace: bool,
    ) -> RequestSpec {
        let url = build_url(&self.base_url, api_path, &[("sduiid", name.to_owned())]);
        let headers = self.sdui_headers(
            accept,
            message_type,
            entity_kind,
            name,
            page_key,
            include_trace,
        );
        RequestSpec::new(Method::Post, url)
            .headers(headers)
            .body(body, http::BodyKind::Protobuf)
    }

    pub fn sdui_get_screen(
        &self,
        pages: &PageContext,
        screen_name: &str,
        args: &[(impl AsRef<str>, ArgValue)],
        prefetch: bool,
    ) -> RequestSpec {
        let screen_name = self.wire.resolve_name(screen_name);
        let body =
            sdui::encode_screen_request(&self.sdui_client, pages, &screen_name, args, prefetch);
        self.sdui_post(
            "/sdui/flagship/screenApi/getScreen",
            &screen_name,
            "sduiScreen",
            "ScreenRequest",
            ACCEPT_SDUI_PB,
            &pages.current.page_key,
            body,
            true,
        )
    }

    pub fn sdui_get_component(
        &self,
        pages: &PageContext,
        component_name: &str,
        args: &[(impl AsRef<str>, ArgValue)],
        parent_screen: &str,
        screen_instance: &str,
    ) -> RequestSpec {
        let component_name = self.wire.resolve_name(component_name);
        let parent_screen = self.wire.resolve_name(parent_screen);
        let screen_instance = self.wire.resolve_name(screen_instance);
        let body = sdui::encode_component_request(
            &self.sdui_client,
            pages,
            &component_name,
            args,
            &parent_screen,
            &screen_instance,
        );
        self.sdui_post(
            "/sdui/flagship/componentApi/getComponent",
            &component_name,
            "sduiComponent",
            "ComponentRequest",
            ACCEPT_SDUI_PB,
            &pages.current.page_key,
            body,
            true,
        )
    }

    pub fn sdui_get_action(
        &self,
        pages: &PageContext,
        action_name: &str,
        args: &[(impl AsRef<str>, ArgValue)],
        parent_screen: &str,
        screen_instance: &str,
    ) -> RequestSpec {
        let action_name = self.wire.resolve_name(action_name);
        let parent_screen = self.wire.resolve_name(parent_screen);
        let screen_instance = self.wire.resolve_name(screen_instance);
        let body = sdui::encode_action_request(
            &self.sdui_client,
            pages,
            &action_name,
            args,
            &parent_screen,
            &screen_instance,
        );
        self.sdui_post(
            "/sdui/flagship/actionApi/getAction",
            &action_name,
            "sduiAction",
            "ActionRequest",
            ACCEPT_SDUI_PB,
            &pages.current.page_key,
            body,
            true,
        )
    }

    pub fn sdui_get_action_stream(
        &self,
        pages: &PageContext,
        action_name: &str,
        args: &[(impl AsRef<str>, ArgValue)],
        parent_screen: &str,
        screen_instance: &str,
    ) -> RequestSpec {
        let action_name = self.wire.resolve_name(action_name);
        let parent_screen = self.wire.resolve_name(parent_screen);
        let screen_instance = self.wire.resolve_name(screen_instance);
        let body = sdui::encode_action_request(
            &self.sdui_client,
            pages,
            &action_name,
            args,
            &parent_screen,
            &screen_instance,
        );
        self.sdui_post(
            "/sdui/flagship/sticky/actionApi/getActionStream",
            &action_name,
            "sduiAction",
            "ActionRequest",
            ACCEPT_SDUI_STREAM,
            &pages.current.page_key,
            body,
            false,
        )
    }

    pub fn sdui_get_page(
        &self,
        pages: &PageContext,
        pager_name: &str,
        args: &[(impl AsRef<str>, ArgValue)],
        parent_screen: &str,
        screen_instances: &[String],
    ) -> RequestSpec {
        let pager_name = self.wire.resolve_name(pager_name);
        let parent_screen = self.wire.resolve_name(parent_screen);
        let screen_instances: Vec<String> = screen_instances
            .iter()
            .map(|s| self.wire.resolve_name(s))
            .collect();
        let body = sdui::encode_page_request(
            &self.sdui_client,
            pages,
            &pager_name,
            args,
            &parent_screen,
            &screen_instances,
        );
        self.sdui_post(
            "/sdui/flagship/pageApi/getPage",
            &pager_name,
            "sduiPager",
            "PageRequest",
            ACCEPT_SDUI_PB,
            &pages.current.page_key,
            body,
            true,
        )
    }

    // ------------------------------------------------------------------
    // Logged-in profile posts
    // ------------------------------------------------------------------

    /// Build the full offline request plan for the logged-in account's profile
    /// and its posts.
    ///
    /// Captured facts driving this plan:
    /// * `ProfileRecentActivityAll` is the SDUI screen that loaded the all-posts
    ///   view in the capture (7 distinct activity/share post pairs).
    /// * `profileCardsActivity` and the `loadMainProfileActivityPosts` action
    ///   returned the latest post preview on the main profile screen.
    /// * `ProfileRecentActivityAll` screen args only need `vanityName`; the
    ///   `ActivityDetail` pager accepts the cursor token and page counts.
    pub fn profile_posts_plan(
        &self,
        vanity_name: &str,
        pager_cursor: Option<&str>,
    ) -> ProfilePostsPlan {
        // 1. Resolve own profile identity (public identifier / profile URN)
        //    from the logged-in viewer's profile.
        let identity = self.dash_mirror_profile_by_me();
        let voyager_me = self.voyager_me();

        // 2. Main profile screen.
        let profile_pages =
            PageContext::derived(PAGE_PROFILE_VIEW).with_previous(PageRef::derived(PAGE_FEED_LIST));
        let profile_screen = self.sdui_get_screen(
            &profile_pages,
            SCREEN_PROFILE,
            &[
                ("vanityName", ArgValue::string("me")),
                ("vanityNameOrProfileId", ArgValue::string("me")),
            ],
            false,
        );

        // 3. Main profile activity card: returns the latest post preview.
        let component_pages = PageContext::derived(PAGE_PROFILE_VIEW)
            .with_previous(PageRef::derived(PAGE_FEED_LIST))
            .with_flag("zen", "true");
        let profile_activity_component = self.sdui_get_component(
            &component_pages,
            COMPONENT_PROFILE_CARDS_ACTIVITY,
            &sdui::profile_cards_activity_args(vanity_name),
            SCREEN_PROFILE,
            PROFILE_SCREEN_INSTANCE,
        );

        // 4. Explicit action to load the main-profile activity posts.
        let action_pages = PageContext::derived(PAGE_PROFILE_VIEW)
            .with_previous(PageRef::derived(PAGE_PROFILE_RECENT_ACTIVITY))
            .with_flag("zen", "true")
            .with_flag("messengerNile", "false");
        let load_main_profile_posts = self.sdui_get_action(
            &action_pages,
            ACTION_LOAD_MAIN_PROFILE_ACTIVITY_POSTS,
            &[
                ("cardStyle", ArgValue::string("Classic")),
                ("vanityName", ArgValue::string(vanity_name)),
            ],
            SCREEN_PROFILE,
            PROFILE_SCREEN_INSTANCE,
        );

        // 5. All-posts view: the screen that embeds every profile post.
        let all_posts_pages = PageContext::derived(PAGE_PROFILE_ALL_CONTENT)
            .with_previous(PageRef::derived(PAGE_PROFILE_VIEW));
        let recent_activity_all_screen = self.sdui_get_screen(
            &all_posts_pages,
            SCREEN_PROFILE_RECENT_ACTIVITY_ALL,
            &[("vanityName", ArgValue::string(vanity_name))],
            false,
        );

        // 6. Pager for pagination; only build when a cursor token is supplied.
        let pager = pager_cursor.map(|cursor| {
            let pager_pages = PageContext::derived(PAGE_PROFILE_ALL_CONTENT)
                .with_previous(PageRef::derived(PAGE_PROFILE_RECENT_ACTIVITY))
                .with_flag("zen", "false");
            let parent_screen = sdui::SCREEN_PROFILE_RECENT_ACTIVITY_ALL;
            let args = vec![
                (
                    "feedType",
                    ArgValue::string("FeedType_CREATOR_PROFILE_ALL_CONTENT_VIEW"),
                ),
                ("startIndex", ArgValue::number(10.0)),
                (
                    "contentType",
                    ArgValue::string("ProfileActivityContentType_ALL_POSTS"),
                ),
                ("vanityName", ArgValue::string(vanity_name)),
                (
                    "collectionReferenceId",
                    ArgValue::string(format!("ProfileRecentActivityAll-{vanity_name}")),
                ),
                ("token", ArgValue::string(cursor)),
                ("count", ArgValue::number(10.0)),
                ("boostableOnly", ArgValue::boolean(false)),
            ];
            self.sdui_get_page(
                &pager_pages,
                PAGER_ACTIVITY_DETAIL,
                &args,
                parent_screen,
                &[
                    PROFILE_ACTIVITY_SCREEN_INSTANCE.to_owned(),
                    PROFILE_ACTIVITY_ALL_SCREEN_INSTANCE.to_owned(),
                ],
            )
        });

        ProfilePostsPlan {
            identity,
            voyager_me,
            profile_screen,
            profile_activity_component,
            load_main_profile_posts,
            recent_activity_all_screen,
            pager,
        }
    }

    // ------------------------------------------------------------------
    // Generic / telemetry helpers
    // ------------------------------------------------------------------

    /// `GET /voyager/api/graphql`-style raw GET for any catalogued endpoint.
    pub fn get(&self, path: &str, query: &[(&str, String)]) -> RequestSpec {
        let url = build_url(&self.base_url, path, query);
        RequestSpec::new(Method::Get, url).headers(self.common_headers("*/*"))
    }

    /// Generic JSON/protobuf POST with common headers. The caller supplies the
    /// body bytes (the capture gzips telemetry bodies; compress outside if the
    /// eventual transport requires it).
    #[allow(clippy::too_many_arguments)]
    pub fn post(
        &self,
        path: &str,
        query: &[(&str, String)],
        content_type: &str,
        accept: &str,
        extra_headers: &[(&str, &str)],
        body: Vec<u8>,
        body_kind: http::BodyKind,
    ) -> RequestSpec {
        let url = build_url(&self.base_url, path, query);
        let mut headers = self.common_headers(accept);
        headers.push(("content-type".to_owned(), content_type.to_owned()));
        for (k, v) in extra_headers {
            headers.push(((*k).to_owned(), (*v).to_owned()));
        }
        RequestSpec::new(Method::Post, url)
            .headers(headers)
            .body(body, body_kind)
    }

    // ------------------------------------------------------------------
    // Login / auth flows (form bodies from the app's auth library strings)
    // ------------------------------------------------------------------

    /// Generic form-encoded POST (`application/x-www-form-urlencoded`).
    pub fn form_post(&self, path: &str, fields: &[(&str, &str)]) -> RequestSpec {
        self.post(
            path,
            &[],
            "application/x-www-form-urlencoded",
            "*/*",
            &[],
            http::encode_form(fields.iter().copied()).into_bytes(),
            http::BodyKind::Text,
        )
    }

    /// `GET /uas/authenticate` — session/auth status check. With an active
    /// cookie session it returns `{"status":"success"}`.
    pub fn uas_authenticate_status(&self) -> RequestSpec {
        RequestSpec::new(
            Method::Get,
            build_url(&self.base_url, "/uas/authenticate", &[]),
        )
        .headers(self.common_headers("application/json"))
    }

    /// Direct email/password login form POSTed to `/uas/authenticate`.
    ///
    /// Observed app form template:
    /// `session_key=%@&session_password=%@&session_redirect=%@[&loginFlow=%@]`.
    pub fn uas_login_password(
        &self,
        session_key: &str,
        session_password: &str,
        session_redirect: &str,
        login_flow: Option<&str>,
    ) -> RequestSpec {
        let mut fields = vec![
            ("session_key", session_key),
            ("session_password", session_password),
            ("session_redirect", session_redirect),
        ];
        if let Some(flow) = login_flow {
            fields.push(("loginFlow", flow));
        }
        self.form_post("/uas/authenticate", &fields)
    }

    /// Direct Google login form: `session_key=%@&googleIdToken=%@&session_redirect=%@`.
    pub fn uas_login_google_id_token(
        &self,
        session_key: &str,
        google_id_token: &str,
        session_redirect: &str,
    ) -> RequestSpec {
        self.form_post(
            "/uas/authenticate",
            &[
                ("session_key", session_key),
                ("googleIdToken", google_id_token),
                ("session_redirect", session_redirect),
            ],
        )
    }

    /// Direct mid-token login form: `session_midToken=%@&session_password=%@&session_redirect=%@`.
    pub fn uas_login_mid_token(
        &self,
        session_mid_token: &str,
        session_password: &str,
        session_redirect: &str,
    ) -> RequestSpec {
        self.form_post(
            "/uas/authenticate",
            &[
                ("session_midToken", session_mid_token),
                ("session_password", session_password),
                ("session_redirect", session_redirect),
            ],
        )
    }

    /// Apple login form template used by the app.
    pub fn uas_login_apple(
        &self,
        session_key: Option<&str>,
        session_password: Option<&str>,
        apple_id_token: &str,
        apple_auth_code: &str,
        session_redirect: &str,
    ) -> RequestSpec {
        let mut fields = vec![
            ("session_redirect", session_redirect),
            ("appleIdToken", apple_id_token),
            ("appleAuthCode", apple_auth_code),
        ];
        if let Some(key) = session_key {
            fields.insert(1, ("session_key", key));
        }
        if let Some(password) = session_password {
            fields.push(("session_password", password));
        }
        self.form_post("/uas/authenticate", &fields)
    }

    /// Legacy `/checkpoint/lg/login` form POST (same email/password fields).
    pub fn checkpoint_lg_login(
        &self,
        session_key: &str,
        session_password: &str,
        session_redirect: &str,
        login_flow: Option<&str>,
    ) -> RequestSpec {
        let mut fields = vec![
            ("session_key", session_key),
            ("session_password", session_password),
            ("session_redirect", session_redirect),
        ];
        if let Some(flow) = login_flow {
            fields.push(("loginFlow", flow));
        }
        self.form_post("/checkpoint/lg/login", &fields)
    }

    /// `GET /checkpoint/login/tokenExchange/loginToken?hashedApplicationToken=...&redirect=...`
    pub fn checkpoint_login_token_exchange(
        &self,
        hashed_application_token: &str,
        redirect: &str,
    ) -> RequestSpec {
        self.get(
            "/checkpoint/login/tokenExchange/loginToken",
            &[
                (
                    "hashedApplicationToken",
                    hashed_application_token.to_owned(),
                ),
                ("redirect", redirect.to_owned()),
            ],
        )
    }

    /// `POST /checkpoint/login/tokenExchange/upgrade` with
    /// `applicationToken=%@&loginToken=%@`.
    pub fn checkpoint_login_token_upgrade(
        &self,
        application_token: &str,
        login_token: &str,
    ) -> RequestSpec {
        self.form_post(
            "/checkpoint/login/tokenExchange/upgrade",
            &[
                ("applicationToken", application_token),
                ("loginToken", login_token),
            ],
        )
    }

    /// `POST /uas/directLogout` with `logout_reason=%@`.
    pub fn uas_direct_logout(&self, logout_reason: &str) -> RequestSpec {
        self.form_post("/uas/directLogout", &[("logout_reason", logout_reason)])
    }

    pub fn sensor_collect_report_metrics(&self, protobuf2_body: Vec<u8>) -> RequestSpec {
        self.post(
            "/sensorCollect/",
            &[("action", "reportMetrics".to_owned())],
            "application/x-protobuf2",
            "*/*",
            &[],
            protobuf2_body,
            http::BodyKind::Protobuf2,
        )
    }

    pub fn li_track(&self, body: Vec<u8>, content_type: &str) -> RequestSpec {
        self.post(
            "/li/track",
            &[],
            content_type,
            "*/*",
            &[("x-li-retry-context", "{\"attempt\":2,\"errorCode\":0}")],
            body,
            if content_type.contains("json") {
                http::BodyKind::Json
            } else {
                http::BodyKind::Protobuf2
            },
        )
    }

    pub fn lix_frontend_treatments_batch_get(&self, protobuf2_body: Vec<u8>) -> RequestSpec {
        self.post(
            "/lix/lixFrontendTreatmentsV2",
            &[("action", "batchGet".to_owned())],
            "application/x-protobuf2; symbol-table=lixfrontend-69",
            &self.wire.voyager_accept_pb,
            &[
                ("x-restli-method", "ACTION"),
                ("x-restli-symbol-table-name", LIX_SYMBOL_TABLE),
            ],
            protobuf2_body,
            http::BodyKind::Protobuf2,
        )
    }

    pub fn realtime_timestamp(&self) -> RequestSpec {
        self.get("/realtime/realtimeFrontendTimestamp", &[])
    }

    pub fn realtime_heartbeat(&self, json_body: Vec<u8>) -> RequestSpec {
        self.post(
            "/realtime/realtimeFrontendClientConnectivityTracking",
            &[("action", "sendHeartbeat".to_owned())],
            "application/json",
            "*/*",
            &[("x-restli-method", "ACTION")],
            json_body,
            http::BodyKind::Json,
        )
    }
}

/// All request specs needed to inspect the logged-in profile and its posts.
#[derive(Clone, Debug)]
pub struct ProfilePostsPlan {
    /// `DashMirrorProfileByMe` — resolve the logged-in profile's public
    /// identifier / URN.
    pub identity: RequestSpec,
    /// `voyagerMe` — alternate viewer profile query.
    pub voyager_me: RequestSpec,
    /// Main profile SDUI screen.
    pub profile_screen: RequestSpec,
    /// `profileCardsActivity` component — latest post preview on main profile.
    pub profile_activity_component: RequestSpec,
    /// `loadMainProfileActivityPosts` action — latest post preview.
    pub load_main_profile_posts: RequestSpec,
    /// `ProfileRecentActivityAll` screen — the all-posts view (7 posts in the
    /// captured response, with `ProfileActivityContentType_ALL_POSTS`).
    pub recent_activity_all_screen: RequestSpec,
    /// Optional `ActivityDetail` pager when a cursor token is supplied.
    pub pager: Option<RequestSpec>,
}

impl ProfilePostsPlan {
    /// All requests in a stable inspection/execution order.
    pub fn requests(&self) -> Vec<&RequestSpec> {
        let mut v = vec![
            &self.identity,
            &self.voyager_me,
            &self.profile_screen,
            &self.profile_activity_component,
            &self.recent_activity_all_screen,
            &self.load_main_profile_posts,
        ];
        if let Some(pager) = &self.pager {
            v.push(pager);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphql_url_and_headers_match_observed_shape() {
        let api = Api::new(Session::new("cookie-x", Some("csrf-x")));
        let req = api.profile_with_entities_by_member_identity("MEMBER_ID");
        assert_eq!(req.method, Method::Get);
        assert_eq!(
            req.get_header("accept"),
            Some("application/vnd.freepin.deduped+x-protobuf+2.0+gql")
        );
        assert_eq!(
            req.get_header("x-restli-symbol-table-name"),
            Some("voyager-22270")
        );
        assert_eq!(req.get_header("x-li-graphql-pegasus-client"), Some("true"));
        assert!(
            req.url
                .contains("queryName=ProfileWithEntitiesByMemberIdentity")
        );
        assert!(
            req.url
                .contains("queryId=voyagerIdentityDashProfiles.6378230c4180304f6dbaf90bb47abe11")
        );
        assert!(
            req.url
                .contains("variables=(memberIdentity:MEMBER_ID,count:1)")
        );
    }

    #[test]
    fn wire_profile_base_url_redirects_all_direct_requests() {
        let wire = crate::wire::WireProfile {
            base_url: "https://api.example.test".to_owned(),
            ..crate::wire::WireProfile::default()
        };
        let api = Api::new(Session::new("c", Some("x"))).with_wire_profile(wire);
        assert!(
            api.voyager_me()
                .url
                .starts_with("https://api.example.test/")
        );
        assert!(
            api.graphql(gql::MY_SETTINGS, None)
                .url
                .starts_with("https://api.example.test/")
        );
        let plan = api.profile_posts_plan("alice", None);
        assert!(
            plan.recent_activity_all_screen
                .url
                .starts_with("https://api.example.test/")
        );
    }

    #[test]
    fn login_form_builders_match_observed_templates() {
        let api = Api::new(Session::new("cookie", Some("csrf")));
        let pwd = api.uas_login_password("user@example.test", "p a s s", "/feed", Some("fastrack"));
        assert_eq!(pwd.method, Method::Post);
        assert_eq!(pwd.url, "https://www.freepin.com/uas/authenticate");
        assert_eq!(
            pwd.get_header("content-type"),
            Some("application/x-www-form-urlencoded")
        );
        assert_eq!(
            String::from_utf8(pwd.body.clone()).unwrap(),
            "session_key=user%40example.test&session_password=p+a+s+s&session_redirect=%2Ffeed&loginFlow=fastrack"
        );

        let google = api.uas_login_google_id_token("user@example.test", "id.token+1", "/");
        assert_eq!(
            String::from_utf8(google.body).unwrap(),
            "session_key=user%40example.test&googleIdToken=id.token%2B1&session_redirect=%2F"
        );

        let exchange = api.checkpoint_login_token_exchange("app-token", "/home");
        assert_eq!(
            exchange.url,
            "https://www.freepin.com/checkpoint/login/tokenExchange/loginToken?hashedApplicationToken=app-token&redirect=%2Fhome"
        );

        let upgrade = api.checkpoint_login_token_upgrade("app-token", "login-token");
        assert_eq!(
            String::from_utf8(upgrade.body).unwrap(),
            "applicationToken=app-token&loginToken=login-token"
        );

        let logout = api.uas_direct_logout("user");
        assert_eq!(
            String::from_utf8(logout.body).unwrap(),
            "logout_reason=user"
        );
    }

    #[test]
    fn json_negotiation_sets_json_accept_headers() {
        let api = Api::new(Session::new("c", Some("x"))).with_json_negotiation(true);
        assert_eq!(
            api.voyager_me().get_header("accept"),
            Some("application/json")
        );
        assert_eq!(
            api.dash_mirror_profile_by_me().get_header("accept"),
            Some("application/json")
        );
        let pages = PageContext::derived(PAGE_PROFILE_VIEW);
        let screen = api.sdui_get_screen(
            &pages,
            SCREEN_PROFILE,
            &[("vanityName", ArgValue::string("me"))],
            false,
        );
        assert_eq!(screen.get_header("accept"), Some("application/json"));

        let api_proto = Api::new(Session::new("c", Some("x")));
        assert_eq!(
            api_proto.voyager_me().get_header("accept"),
            Some("application/vnd.freepin.deduped+x-protobuf")
        );
    }

    #[test]
    fn wire_profile_resolves_names_in_sdui_and_rest_requests() {
        let wire = crate::wire::WireProfile {
            namespace: "com.example".to_owned(),
            base_url: "https://api.example.test".to_owned(),
            voyager_accept_pb: "application/vnd.example.deduped+x-protobuf".to_owned(),
            voyager_accept_gql: "application/vnd.example.deduped+x-protobuf+2.0+gql".to_owned(),
            sdui_descriptor_url: "https://www.example.test/sdui/main.desc".to_owned(),
            app_bundle_id: "com.example.app".to_owned(),
            x_li_track_app_id: "com.example.app".to_owned(),
        };
        let api = Api::new(Session::new("c", Some("x"))).with_wire_profile(wire);
        let plan = api.profile_posts_plan("alice", None);
        let screen = &plan.recent_activity_all_screen;
        assert!(
            screen
                .path_and_query()
                .contains("sduiid=com.example.sdui.flagshipnav.profile.ProfileRecentActivityAll")
        );
        assert_eq!(
            screen.get_header("x-li-entity-urn"),
            Some("urn:li:sduiScreen:com.example.sdui.flagshipnav.profile.ProfileRecentActivityAll")
        );
        assert_eq!(
            screen.get_header("content-type"),
            Some(
                "application/x-protobuf;desc=\"https://www.example.test/sdui/main.desc\";messageType=\"proto.sdui.ScreenRequest\""
            )
        );
        assert_eq!(
            plan.identity.get_header("accept"),
            Some("application/vnd.example.deduped+x-protobuf+2.0+gql")
        );
        let contacts = api.voyager_contacts_member_email();
        assert!(
            contacts
                .url
                .contains("com.example.voyager.dash.deco.contacts.MemberEmailAddress-1")
        );
        assert_eq!(
            contacts.get_header("accept"),
            Some("application/vnd.example.deduped+x-protobuf+2.0+gql")
        );
    }

    #[test]
    fn profile_posts_plan_has_all_expected_requests() {
        let api = Api::new(Session::new("cookie-x", Some("csrf-x")));
        let plan = api.profile_posts_plan("alice-example", Some("CURSOR_TOKEN"));
        assert_eq!(plan.requests().len(), 7);
        assert!(
            plan.identity
                .url
                .contains("queryName=DashMirrorProfileByMe")
        );
        assert_eq!(plan.recent_activity_all_screen.method, Method::Post);
        assert_eq!(
            plan.recent_activity_all_screen.path_and_query(),
            "/sdui/flagship/screenApi/getScreen?sduiid=com.freepin.sdui.flagshipnav.profile.ProfileRecentActivityAll"
        );
        assert_eq!(
            plan.recent_activity_all_screen
                .get_header("x-li-entity-urn"),
            Some("urn:li:sduiScreen:com.freepin.sdui.flagshipnav.profile.ProfileRecentActivityAll")
        );
        assert_eq!(
            plan.recent_activity_all_screen
                .get_header("x-li-page-instance"),
            Some(
                "urn:li:page:p_flagship3_profile_creator_profile_all_content_view;AAAAAAAAAAAAAAAAAAAAAA=="
            )
        );
        let pager = plan.pager.expect("cursor supplied");
        assert_eq!(
            pager.path_and_query(),
            "/sdui/flagship/pageApi/getPage?sduiid=com.freepin.sdui.pagers.profile.ActivityDetail"
        );
        assert_eq!(
            pager.get_header("content-type"),
            Some(
                "application/x-protobuf;desc=\"https://www.freepin.com/sdui/flagship/dev/main.desc\";messageType=\"proto.sdui.PageRequest\""
            )
        );
        let component = &plan.profile_activity_component;
        assert_eq!(
            component.get_header("x-li-entity-urn"),
            Some(
                "urn:li:sduiComponent:com.freepin.sdui.generated.profile.dsl.impl.profileCardsActivity"
            )
        );
        assert_eq!(
            plan.load_main_profile_posts.get_header("x-li-entity-urn"),
            Some(
                "urn:li:sduiAction:com.freepin.sdui.requests.profile.loadMainProfileActivityPosts"
            )
        );
    }
}
