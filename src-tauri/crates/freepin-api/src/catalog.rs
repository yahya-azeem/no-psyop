//! Static inventory of the endpoints observed in the handoff captures.
//! `method: None` marks entries that appeared only in the URL-level trace,
//! where the HTTP method was not captured.

use crate::http::Method;

#[derive(Clone, Copy, Debug)]
pub struct EndpointSpec {
    pub host: &'static str,
    pub method: Option<Method>,
    pub path: &'static str,
    pub query_keys: &'static [&'static str],
    pub purpose: &'static str,
}

const WWW: &str = "www.freepin.com";

pub const ENDPOINTS: &[EndpointSpec] = &[
    // Voyager GraphQL
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/graphql",
        query_keys: &["queryId", "queryName", "variables"],
        purpose: "Voyager GraphQL GET (17 observed operations)",
    },
    // Voyager REST / actions
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/voyagerConfiguration",
        query_keys: &[],
        purpose: "Client configuration (deduped protobuf)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/voyagerMe",
        query_keys: &[],
        purpose: "Current viewer profile (deduped protobuf)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/voyagerContactsDashMemberEmailAddress",
        query_keys: &["count", "decorationId", "q", "start"],
        purpose: "Email verification lookup",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/voyagerLaunchpadDashLaunchpadViews",
        query_keys: &["count", "decorationId", "launchpadContext", "q", "start"],
        purpose: "Launchpad views",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/voyagerLegoDashPageContents",
        query_keys: &["decorationId", "pageKey", "q"],
        purpose: "Lego page slot contents",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/voyagerFeedPackageRecommendations",
        query_keys: &["count", "q", "start", "supportedEntityTypes"],
        purpose: "Entity recommendations",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/voyagerIdentityDashProfiles",
        query_keys: &["count", "decorationId", "memberIdentity", "q"],
        purpose: "Profile top-card secondary data",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/voyagerPremiumFeatureAccess",
        query_keys: &["decorationId"],
        purpose: "Premium feature access",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/voyager/api/voyagerSegmentsDashChameleonConfig",
        query_keys: &["decorationId"],
        purpose: "Segment/chameleon config",
    },
    EndpointSpec {
        host: WWW,
        method: None,
        path: "/voyager/api/voyagerRelationshipsDashConnections",
        query_keys: &["count", "decorationId", "q", "sortType", "start"],
        purpose: "Connections collection (URL trace only)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/voyager/api/voyagerOnboardingDashOnboardingStep",
        query_keys: &["action"],
        purpose: "Action: checkResumeOnboarding",
    },
    EndpointSpec {
        host: WWW,
        method: None,
        path: "/voyager/api/voyagerOnboardingDashAppActivationEncryption",
        query_keys: &["action"],
        purpose: "Action: encryptViewerMemberId (URL trace only)",
    },
    EndpointSpec {
        host: WWW,
        method: None,
        path: "/voyager/api/voyagerMessagingDashMessengerMessageDeliveryAcknowledgements",
        query_keys: &["action"],
        purpose: "Action: sendDeliveryAcknowledgement (URL trace only)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/voyager/api/voyagerLegoDashWidgetImpressionEvents",
        query_keys: &[],
        purpose: "Create widget impression events (201)",
    },
    // SDUI
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/sdui/flagship/screenApi/getScreen",
        query_keys: &["sduiid"],
        purpose: "SDUI ScreenRequest (application/x-protobuf)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/sdui/flagship/componentApi/getComponent",
        query_keys: &["sduiid"],
        purpose: "SDUI ComponentRequest",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/sdui/flagship/pageApi/getPage",
        query_keys: &["sduiid"],
        purpose: "SDUI PageRequest",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/sdui/flagship/actionApi/getAction",
        query_keys: &["sduiid"],
        purpose: "SDUI ActionRequest",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/sdui/flagship/sticky/actionApi/getActionStream",
        query_keys: &["sduiid"],
        purpose: "SDUI ActionRequest with protobuf stream",
    },
    EndpointSpec {
        host: WWW,
        method: None,
        path: "/sdui/flagship/screenApi/getAppConfig",
        query_keys: &["sduiid"],
        purpose: "SDUI App Config screen (URL trace only)",
    },
    EndpointSpec {
        host: WWW,
        method: None,
        path: "/checkpoint/pk/initiateLogin",
        query_keys: &[],
        purpose: "Login initiation (URL trace only)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/mob/sso/you",
        query_keys: &[],
        purpose: "SSO profile summary JSON",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/apfc/config",
        query_keys: &[],
        purpose: "JSON config",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/globalalerts/v1/alerts",
        query_keys: &["count"],
        purpose: "Global alerts JSON",
    },
    EndpointSpec {
        host: WWW,
        method: None,
        path: "/uas/authenticate",
        query_keys: &[],
        purpose: "Authenticate (URL trace only)",
    },
    EndpointSpec {
        host: WWW,
        method: None,
        path: "/mob/tracking",
        query_keys: &[],
        purpose: "Startup tracking (URL trace only)",
    },
    EndpointSpec {
        host: WWW,
        method: None,
        path: "/transactional-routing/deferreddeeplink",
        query_keys: &[],
        purpose: "Deferred deep link (URL trace only)",
    },
    // Telemetry / realtime
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/li/track",
        query_keys: &[],
        purpose: "Event proxy: JSON or protobuf2, gzip",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/li/tscp/sct",
        query_keys: &[],
        purpose: "Event proxy: protobuf2, gzip",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/sensorCollect/",
        query_keys: &["action"],
        purpose: "Metrics collection: action=reportMetrics, protobuf2",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/rest/trackingApiService/track",
        query_keys: &[],
        purpose: "Tracking envelope JSON batch (gzip)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/rest/trackLixApi/trackLix",
        query_keys: &[],
        purpose: "Lix tracking envelope JSON batch (gzip)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/rest/trackO11yApi/trackO11y",
        query_keys: &[],
        purpose: "O11y tracking envelope JSON batch (gzip)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/rest/trackMediaApi/trackMedia",
        query_keys: &[],
        purpose: "Media tracking envelope JSON batch (gzip)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/rest/trackObserveApi/trackObserve",
        query_keys: &[],
        purpose: "Observe metrics JSON (gzip)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/lix/lixFrontendTreatmentsV2",
        query_keys: &["action"],
        purpose: "Treatments: action=batchGet, protobuf2 (symbol lixfrontend-69)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/realtime/realtimeFrontendTimestamp",
        query_keys: &[],
        purpose: "Realtime server timestamp JSON",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Get),
        path: "/realtime/connect",
        query_keys: &[],
        purpose: "Realtime SSE stream",
    },
    EndpointSpec {
        host: WWW,
        method: None,
        path: "/realtime/realtimeFrontendSubscriptions",
        query_keys: &[],
        purpose: "Realtime subscriptions (URL trace only)",
    },
    EndpointSpec {
        host: WWW,
        method: Some(Method::Post),
        path: "/realtime/realtimeFrontendClientConnectivityTracking",
        query_keys: &["action"],
        purpose: "Realtime heartbeat: action=sendHeartbeat",
    },
    // Other hosts
    EndpointSpec {
        host: "mid4.freepin.com",
        method: Some(Method::Get),
        path: "/ipv4_app_event",
        query_keys: &[],
        purpose: "Empty 200 beacon",
    },
    EndpointSpec {
        host: "s2s.singular.net",
        method: Some(Method::Get),
        path: "/api/v1/launch",
        query_keys: &[
            "a",
            "p",
            "idfa",
            "i",
            "ve",
            "umilisec",
            "use_ip",
            "lc",
            "bd",
            "ma",
            "mo",
            "idfv",
            "att_authorization_status",
            "app_v",
            "install_receipt",
            "attribution_token",
            "custom_user_id",
        ],
        purpose: "Attribution launch beacon",
    },
    EndpointSpec {
        host: "s2s.singular.net",
        method: Some(Method::Get),
        path: "/api/v1/evt",
        query_keys: &[
            "a",
            "p",
            "idfa",
            "i",
            "ve",
            "umilisec",
            "use_ip",
            "lc",
            "bd",
            "ma",
            "mo",
            "idfv",
            "att_authorization_status",
            "n",
            "e",
            "custom_user_id",
        ],
        purpose: "Attribution event beacon",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_sdui_profile_post_paths() {
        assert!(
            ENDPOINTS
                .iter()
                .any(|e| e.path == "/sdui/flagship/screenApi/getScreen")
        );
        assert!(
            ENDPOINTS
                .iter()
                .any(|e| e.path == "/sdui/flagship/pageApi/getPage")
        );
        assert!(
            ENDPOINTS
                .iter()
                .any(|e| e.path == "/sdui/flagship/componentApi/getComponent")
        );
        assert!(
            ENDPOINTS
                .iter()
                .any(|e| e.path == "/sdui/flagship/actionApi/getAction")
        );
        assert!(ENDPOINTS.iter().any(|e| e.path == "/voyager/api/graphql"));
    }
}
