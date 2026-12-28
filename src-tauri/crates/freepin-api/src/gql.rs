//! Rest.li GQL variable encoding and the observed GraphQL operations.

use std::fmt;

/// A Rest.li GQL value. This is not JSON: tokens are bare, lists are
/// `List(a,b)` and objects are parenthesized `(k:v,...)`.
#[derive(Clone, Debug, PartialEq)]
pub enum GqlValue {
    /// Bare token, e.g. an enum, URN, id or numeric literal.
    Bare(String),
    String(String),
    Bool(bool),
    Int(i64),
    Float(f64),
    List(Vec<GqlValue>),
    Object(Vec<(String, GqlValue)>),
}

impl GqlValue {
    pub fn bare(value: impl Into<String>) -> Self {
        Self::Bare(value.into())
    }

    pub fn string(value: impl Into<String>) -> Self {
        Self::String(value.into())
    }

    pub fn list(values: Vec<GqlValue>) -> Self {
        Self::List(values)
    }

    pub fn object(pairs: Vec<(impl Into<String>, GqlValue)>) -> Self {
        Self::Object(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    pub fn render(&self) -> String {
        match self {
            GqlValue::Bare(s) | GqlValue::String(s) => encode_token(s),
            GqlValue::Bool(b) => b.to_string(),
            GqlValue::Int(n) => n.to_string(),
            GqlValue::Float(n) => n.to_string(),
            GqlValue::List(items) => {
                let inner = items
                    .iter()
                    .map(GqlValue::render)
                    .collect::<Vec<_>>()
                    .join(",");
                format!("List({inner})")
            }
            GqlValue::Object(pairs) => {
                let inner = pairs
                    .iter()
                    .map(|(k, v)| format!("{k}:{}", v.render()))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("({inner})")
            }
        }
    }
}

fn encode_token(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for &b in value.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

impl fmt::Display for GqlValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render())
    }
}

/// A captured Voyager GraphQL operation (`queryName` + `queryId`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    pub query_name: &'static str,
    pub query_id: &'static str,
}

macro_rules! op {
    ($const:ident, $name:literal, $id:literal) => {
        pub const $const: Operation = Operation {
            query_name: $name,
            query_id: $id,
        };
    };
}

op!(
    DASH_MIRROR_PROFILE_BY_ME,
    "DashMirrorProfileByMe",
    "voyagerIdentityDashProfiles.05bfcbf798b34652caeb299b6aeff867"
);
op!(
    DASH_PREMIUM_SUPER_LIKE_STATUS,
    "DashPremiumSuperLikeStatus",
    "voyagerFeedDashPremiumSuperLikeStatus.ebb72979d751252cf25e149f99875e84"
);
op!(
    GET_IDENTITY_MODULE_BY_MODULE_TYPE,
    "GetIdentityModuleByModuleType",
    "voyagerFeedDashIdentityModule.e202a1d5ec7d49727831573f40589544"
);
op!(
    GET_MESSAGING_SETTINGS,
    "GetMessagingSettings",
    "voyagerMessagingDashMessagingSettings.0adc7905cef86c380b0bfd962d2fd4cb"
);
op!(
    GET_RECIPIENT_SUGGESTIONS_BY_SELECTED_RECIPIENTS,
    "GetRecipientSuggestionsBySelectedRecipients",
    "voyagerMessagingDashRecipientSuggestions.cbe76617770015e8513ce5a76ab0d3de"
);
op!(
    IDENTITY_PRIVACY_SETTINGS,
    "IdentityPrivacySettings",
    "voyagerIdentityDashPrivacySettings.2ad3d306a576f6847af080453b9ac68f"
);
op!(
    MY_SETTINGS,
    "MySettings",
    "voyagerDashMySettings.997c1d214f52e2c84aa541734420f3c7"
);
op!(
    NOTIFICATIONS_DASH_BADGING_ITEM_COUNTS_ALL,
    "NotificationsDashBadgingItemCountsAll",
    "voyagerNotificationsDashBadgingItemCounts.0e38c91eb026e65e9c93cca763fb211c"
);
op!(
    ORGANIZATION_COMPANIES_BY_VIEWER_PERMISSIONS,
    "OrganizationCompaniesByViewerPermissions",
    "voyagerOrganizationDashCompanies.b523f197fe7cba60326dbc620a31918f"
);
op!(
    PREMIUM_CANCEL_FLOW_WINBACK_BY_UPSELL,
    "PremiumCancelFlowWinbackByUpsell",
    "voyagerPremiumDashPremiumCancelFlowWinbacks.7ace778ae1a6870fe5b88a6f9d199f11"
);
op!(
    PREMIUM_FEATURE_ACCESS_BY_FEATURE_ACCESS_TYPES,
    "PremiumFeatureAccessByFeatureAccessTypes",
    "voyagerPremiumDashFeatureAccess.ce959572d8ced04718e4dc1c080301ee"
);
op!(
    PREMIUM_UPSELL_SLOT_CONTENT_BY_SLOT_TYPE,
    "PremiumUpsellSlotContentBySlotType",
    "voyagerPremiumDashUpsellSlotContent.3ba774914de5ea460d51df8f14010e55"
);
op!(
    PREMIUM_UPSELL_SLOT_CONTENT_BY_SLOT_URNS,
    "PremiumUpsellSlotContentBySlotUrns",
    "voyagerPremiumDashUpsellSlotContent.b259380fb0652eb5268df27a15ed6bc2"
);
op!(
    PROFILE_TAB_DEFERRED_CARDS,
    "ProfileTabDeferredCards",
    "voyagerIdentityDashProfileCards.c28c0de258f854b20a635cf037d7d648"
);
op!(
    PROFILE_TAB_INITIAL_CARDS,
    "ProfileTabInitialCards",
    "voyagerIdentityDashProfileCards.505a27e39a98a34725dec6c9372ddf2f"
);
op!(
    PROFILE_WITH_ENTITIES_BY_MEMBER_IDENTITY,
    "ProfileWithEntitiesByMemberIdentity",
    "voyagerIdentityDashProfiles.6378230c4180304f6dbaf90bb47abe11"
);
op!(
    SYNC_CONVERSATIONS,
    "SyncConversations",
    "voyagerMessagingDashMessengerConversations.44b77d661eca9a504a9d444aa8fb4444"
);

/// All 17 GraphQL operations observed across the captures.
pub const ALL_OPERATIONS: &[Operation] = &[
    DASH_MIRROR_PROFILE_BY_ME,
    DASH_PREMIUM_SUPER_LIKE_STATUS,
    GET_IDENTITY_MODULE_BY_MODULE_TYPE,
    GET_MESSAGING_SETTINGS,
    GET_RECIPIENT_SUGGESTIONS_BY_SELECTED_RECIPIENTS,
    IDENTITY_PRIVACY_SETTINGS,
    MY_SETTINGS,
    NOTIFICATIONS_DASH_BADGING_ITEM_COUNTS_ALL,
    ORGANIZATION_COMPANIES_BY_VIEWER_PERMISSIONS,
    PREMIUM_CANCEL_FLOW_WINBACK_BY_UPSELL,
    PREMIUM_FEATURE_ACCESS_BY_FEATURE_ACCESS_TYPES,
    PREMIUM_UPSELL_SLOT_CONTENT_BY_SLOT_URNS,
    PREMIUM_UPSELL_SLOT_CONTENT_BY_SLOT_TYPE,
    PROFILE_TAB_DEFERRED_CARDS,
    PROFILE_TAB_INITIAL_CARDS,
    PROFILE_WITH_ENTITIES_BY_MEMBER_IDENTITY,
    SYNC_CONVERSATIONS,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_and_list_syntax_matches_capture() {
        let v = GqlValue::object(vec![
            ("start", GqlValue::Int(0)),
            (
                "viewerPermissions",
                GqlValue::object(vec![("canCreateOrganicShare", GqlValue::Bool(true))]),
            ),
            ("count", GqlValue::Int(50)),
        ]);
        assert_eq!(
            v.render(),
            "(start:0,viewerPermissions:(canCreateOrganicShare:true),count:50)"
        );
        let empty = GqlValue::object(vec![
            ("start", GqlValue::Int(0)),
            ("selectedRecipientUrns", GqlValue::List(Vec::new())),
            ("count", GqlValue::Int(40)),
        ]);
        assert_eq!(
            empty.render(),
            "(start:0,selectedRecipientUrns:List(),count:40)"
        );
        assert_eq!(
            GqlValue::list(vec![
                GqlValue::bare("ORGANIZATION"),
                GqlValue::bare("GROUP")
            ])
            .render(),
            "List(ORGANIZATION,GROUP)"
        );
    }

    #[test]
    fn urn_tokens_escape_colons_in_gql_values() {
        let value = GqlValue::list(vec![GqlValue::bare(
            "urn:li:fsd_premiumUpsellSlot:COMMUNITY_PANEL",
        )]);
        assert_eq!(
            value.render(),
            "List(urn%3Ali%3Afsd_premiumUpsellSlot%3ACOMMUNITY_PANEL)"
        );
    }

    #[test]
    fn all_17_operations_are_registered() {
        assert_eq!(ALL_OPERATIONS.len(), 17);
        assert!(
            ALL_OPERATIONS
                .iter()
                .any(|op| op.query_name == "SyncConversations")
        );
    }
}
