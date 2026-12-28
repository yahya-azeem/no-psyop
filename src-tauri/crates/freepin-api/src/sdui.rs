//! SDUI (`proto.sdui.*Request`) protobuf body construction.
//!
//! Field layouts mirror the requests observed in the capture:
//! wrapper field 2 = client header + page context, then the target name and
//! context/arguments for Screen/Component/Action/Page requests.

use crate::protobuf::Message;

/// Normalized SDUI screen/component/action/pager names.
pub const SCREEN_FEED: &str = "com.freepin.sdui.flagshipnav.feed.MainFeed";
pub const SCREEN_PROFILE: &str = "com.freepin.sdui.flagshipnav.profile.Profile";
pub const SCREEN_PROFILE_RECENT_ACTIVITY_ALL: &str =
    "com.freepin.sdui.flagshipnav.profile.ProfileRecentActivityAll";
pub const SCREEN_UPDATE_DETAIL: &str = "com.freepin.sdui.flagshipnav.feed.UpdateDetail";

pub const COMPONENT_PROFILE_CARDS_ACTIVITY: &str =
    "com.freepin.sdui.generated.profile.dsl.impl.profileCardsActivity";
pub const COMPONENT_PROFILE_SERVICES: &str =
    "com.freepin.sdui.generated.profile.dsl.impl.profileServicesSection";
pub const COMPONENT_PROFILE_EXPERIENCE: &str =
    "com.freepin.sdui.generated.profile.dsl.impl.experienceTopLevelSection";
pub const COMPONENT_PROFILE_FEATURED: &str =
    "com.freepin.sdui.generated.profile.dsl.impl.featuredTopLevelSection";
pub const COMPONENT_PROFILE_ABOUT: &str =
    "com.freepin.sdui.generated.profile.dsl.impl.aboutTopLevelSection";
pub const COMPONENT_PROFILE_TOP_CARD: &str =
    "com.freepin.sdui.generated.profile.dsl.impl.profileTopCardSection";

pub const ACTION_LOAD_MAIN_PROFILE_ACTIVITY_POSTS: &str =
    "com.freepin.sdui.requests.profile.loadMainProfileActivityPosts";
pub const ACTION_REALTIME_DEFAULT_HANDLER: &str = "com.freepin.sdui.realtimeDefaultHandler";

pub const PAGER_ACTIVITY_DETAIL: &str = "com.freepin.sdui.pagers.profile.ActivityDetail";

/// HTTP page keys used as page-instance / page-context identifiers.
pub const PAGE_PROFILE_VIEW: &str = "p_flagship3_profile_view_base";
pub const PAGE_PROFILE_ALL_CONTENT: &str = "p_flagship3_profile_creator_profile_all_content_view";
pub const PAGE_PROFILE_RECENT_ACTIVITY: &str =
    "p_flagship3_profile_view_base_recent_activity_content_view";
pub const PAGE_FEED_LIST: &str = "p_flagship3_feed_list";
pub const PAGE_DETAIL: &str = "p_flagship3_detail_base";

/// 16 opaque bytes used as a page-instance token in request envelopes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opaque16(pub [u8; 16]);

impl Opaque16 {
    /// Deterministic pseudo-random 16-byte token for offline construction.
    /// Replace with a value from the caller's own client state if needed.
    pub fn derive(label: &str) -> Self {
        let mut a = 0xcbf2_9ce4_8422_2325u64;
        let mut b = 0x9e37_79b9_7f4a_7c15u64;
        for &byte in label.as_bytes() {
            a ^= byte as u64;
            a = a.wrapping_mul(0x0000_0100_0000_01b3);
            b = b.rotate_left(5) ^ (byte as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            b = b.wrapping_mul(0x94d0_49bb_1331_11eb);
        }
        let mut out = [0u8; 16];
        out[..8].copy_from_slice(&a.to_le_bytes());
        out[8..].copy_from_slice(&b.to_le_bytes());
        Self(out)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRef {
    pub page_key: String,
    pub token: Opaque16,
}

impl PageRef {
    pub fn new(page_key: impl Into<String>, token: Opaque16) -> Self {
        Self {
            page_key: page_key.into(),
            token,
        }
    }

    pub fn derived(page_key: impl Into<String>) -> Self {
        let page_key = page_key.into();
        let token = Opaque16::derive(&page_key);
        Self { page_key, token }
    }
}

/// Current + optional previous page context plus flags (e.g. `zen=true`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageContext {
    pub current: PageRef,
    pub previous: Option<PageRef>,
    pub flags: Vec<(String, String)>,
}

impl PageContext {
    pub fn new(current: PageRef) -> Self {
        Self {
            current,
            previous: None,
            flags: Vec::new(),
        }
    }

    pub fn derived(page_key: impl Into<String>) -> Self {
        Self::new(PageRef::derived(page_key))
    }

    pub fn with_previous(mut self, previous: PageRef) -> Self {
        self.previous = Some(previous);
        self
    }

    pub fn with_flag(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.flags.push((key.into(), value.into()));
        self
    }
}

/// Client/device header embedded in SDUI request envelopes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SduiClientHeader {
    pub app_name: String,
    pub app_version: String,
    pub app_class: String,
    pub member_id: String,
    pub device_id: String,
    pub device_model: String,
    pub os_name: String,
    pub os_version: String,
    pub bundle_id: String,
    pub build_version: String,
    pub currency: String,
    pub country: String,
    pub timezone_offset_ms: i64,
    pub timezone_name: String,
    pub locale: String,
}

impl Default for SduiClientHeader {
    fn default() -> Self {
        Self {
            app_name: "voyager-ios".to_owned(),
            app_version: "9.32.6682".to_owned(),
            app_class: "Voyager".to_owned(),
            member_id: String::new(),
            device_id: String::new(),
            device_model: "iphone16_2".to_owned(),
            os_name: "iOS".to_owned(),
            os_version: "26.4.2".to_owned(),
            bundle_id: "com.freepin.app".to_owned(),
            build_version: "18.3.7".to_owned(),
            currency: "USD".to_owned(),
            country: "USA".to_owned(),
            timezone_offset_ms: -21_600_000,
            timezone_name: "America/Chicago".to_owned(),
            locale: "en_US".to_owned(),
        }
    }
}

impl SduiClientHeader {
    pub fn with_identity(
        mut self,
        member_id: impl Into<String>,
        device_id: impl Into<String>,
    ) -> Self {
        self.member_id = member_id.into();
        self.device_id = device_id.into();
        self
    }

    /// Build the 198-byte header wrapper observed at envelope field 1.
    pub fn encode(&self) -> Message {
        let mut device = Message::new();
        device
            .string(1, &self.member_id)
            .string(2, &self.device_id)
            .string(3, &self.device_model)
            .string(4, &self.os_name)
            .string(5, &self.os_version)
            .string(6, &self.bundle_id)
            .varint(11, 2)
            .string(13, &self.currency)
            .string(14, &self.country);

        let mut client = Message::new();
        client
            .string(1, &self.app_name)
            .string(2, &self.app_version)
            .varint(5, 2)
            .string(6, &self.app_class)
            .message(7, &device)
            .string(9, &self.build_version);

        let mut timezone = Message::new();
        timezone
            .int64(1, self.timezone_offset_ms)
            .string(2, &self.timezone_name);

        let mut locale = Message::new();
        locale.string(1, &self.locale);

        let mut envelope = Message::new();
        envelope
            .message(1, &client)
            .message(3, &timezone)
            .message(4, &locale)
            .varint(5, 1);
        envelope
    }
}

/// Value for an SDUI argument map (field 5/6 context). Encodings mirror the
/// observed `Value` wrapper: bool -> field 4 varint, string -> field 3 bytes,
/// double -> field 2 fixed64, nested map -> field 5 bytes.
#[derive(Clone, Debug, PartialEq)]
pub enum ArgValue {
    Bool(bool),
    String(String),
    Number(f64),
    Map(Vec<(String, ArgValue)>),
}

impl ArgValue {
    pub fn boolean(v: bool) -> Self {
        Self::Bool(v)
    }

    pub fn string(v: impl Into<String>) -> Self {
        Self::String(v.into())
    }

    pub fn number(v: f64) -> Self {
        Self::Number(v)
    }

    pub fn map(pairs: Vec<(impl Into<String>, ArgValue)>) -> Self {
        Self::Map(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    fn encode_into(&self, inner: &mut Message) {
        match self {
            ArgValue::Bool(v) => {
                inner.varint(4, u64::from(*v));
            }
            ArgValue::String(v) => {
                inner.string(3, v);
            }
            ArgValue::Number(v) => {
                inner.double(2, *v);
            }
            ArgValue::Map(pairs) => {
                let map = encode_args_map(pairs);
                inner.message(5, &map);
            }
        }
    }
}

/// Encode repeated argument-map entries as `field 1 { key, value }`.
fn encode_args_map<A: AsRef<str>>(args: &[(A, ArgValue)]) -> Message {
    let mut map = Message::new();
    for (key, value) in args {
        let mut inner = Message::new();
        value.encode_into(&mut inner);
        let mut entry = Message::new();
        entry.string(1, key.as_ref()).bytes(2, inner.as_bytes());
        map.message(1, &entry);
    }
    map
}

/// Encode the `RequestContext` message (`field 5`/`field 6` on the outer
/// request): args map (field 1), empty field 3, parent screen name (field 4)
/// and one or more screen-instance names (field 5).
fn encode_context<A: AsRef<str>>(
    args: &[(A, ArgValue)],
    parent_screen: &str,
    screen_instances: &[String],
) -> Message {
    let mut ctx = Message::new();
    if !args.is_empty() {
        let map = encode_args_map(args);
        ctx.message(1, &map);
    }
    ctx.bytes(3, &[]);
    ctx.string(4, parent_screen);
    for instance in screen_instances {
        ctx.string(5, instance);
    }
    ctx
}

/// Encode the outer request page envelope: field 1 header, field 2 current
/// page (`{field 2: 16-byte token, field 3: page_key}`), optional field 4
/// previous page, field 5 current page key, repeated field 6 flag pairs.
fn encode_envelope(client: &SduiClientHeader, pages: &PageContext) -> Message {
    let mut env = Message::new();
    env.message(1, &client.encode());

    let mut current = Message::new();
    current
        .bytes(2, &pages.current.token.0)
        .string(3, &pages.current.page_key);
    env.message(2, &current);

    if let Some(previous) = &pages.previous {
        let mut prev = Message::new();
        prev.bytes(2, &previous.token.0)
            .string(3, &previous.page_key);
        env.message(4, &prev);
    }

    env.string(5, &pages.current.page_key);
    for (key, value) in &pages.flags {
        let mut flag = Message::new();
        flag.string(1, key).string(2, value);
        env.message(6, &flag);
    }
    env
}

/// `proto.sdui.ScreenRequest` body. Outer fields: 2 envelope, 3 screen name,
/// optional 6 context, optional 9 varint 1 (prefetch).
pub fn encode_screen_request<A: AsRef<str>>(
    client: &SduiClientHeader,
    pages: &PageContext,
    screen_name: &str,
    args: &[(A, ArgValue)],
    prefetch: bool,
) -> Vec<u8> {
    let mut req = Message::new();
    req.message(2, &encode_envelope(client, pages));
    req.string(3, screen_name);
    let ctx = encode_context(args, screen_name, &[]);
    if !args.is_empty() || !screen_name.is_empty() {
        req.message(6, &ctx);
    }
    if prefetch {
        req.varint(9, 1);
    }
    req.into_bytes()
}

/// `proto.sdui.ComponentRequest` body. Outer fields: 2 envelope, 3 component
/// name, 5 context carrying parent screen and screen-instance key.
pub fn encode_component_request<A: AsRef<str>>(
    client: &SduiClientHeader,
    pages: &PageContext,
    component_name: &str,
    args: &[(A, ArgValue)],
    parent_screen: &str,
    screen_instance: &str,
) -> Vec<u8> {
    let mut req = Message::new();
    req.message(2, &encode_envelope(client, pages));
    req.string(3, component_name);
    let ctx = encode_context(args, parent_screen, &[screen_instance.to_owned()]);
    req.message(5, &ctx);
    req.into_bytes()
}

/// `proto.sdui.ActionRequest` body. Outer fields: 2 envelope, 5 action name,
/// 6 context carrying parent screen and screen-instance key.
pub fn encode_action_request<A: AsRef<str>>(
    client: &SduiClientHeader,
    pages: &PageContext,
    action_name: &str,
    args: &[(A, ArgValue)],
    parent_screen: &str,
    screen_instance: &str,
) -> Vec<u8> {
    let mut req = Message::new();
    req.message(2, &encode_envelope(client, pages));
    req.string(5, action_name);
    let ctx = encode_context(args, parent_screen, &[screen_instance.to_owned()]);
    req.message(6, &ctx);
    req.into_bytes()
}

/// `proto.sdui.PageRequest` body. Outer fields: 2 envelope, 4 pager name,
/// 5 context carrying args and one or more parent screen instances.
pub fn encode_page_request<A: AsRef<str>>(
    client: &SduiClientHeader,
    pages: &PageContext,
    pager_name: &str,
    args: &[(A, ArgValue)],
    parent_screen: &str,
    screen_instances: &[String],
) -> Vec<u8> {
    let mut req = Message::new();
    req.message(2, &encode_envelope(client, pages));
    req.string(4, pager_name);
    let ctx = encode_context(args, parent_screen, screen_instances);
    req.message(5, &ctx);
    req.into_bytes()
}

/// Normalized profile screen instance keys observed in the capture.
pub const PROFILE_SCREEN_INSTANCE: &str = "com.freepin.sdui.flagshipnav.profile.Profile#24dc29c4";
pub const PROFILE_ACTIVITY_SCREEN_INSTANCE: &str =
    "com.freepin.sdui.flagshipnav.profile.ProfileRecentActivity#16f00f83";
pub const PROFILE_ACTIVITY_ALL_SCREEN_INSTANCE: &str =
    "com.freepin.sdui.flagshipnav.profile.ProfileRecentActivityAll#16f00f83";

/// Build the argument list used by the profile activity component request.
pub fn profile_cards_activity_args(vanity_name: &str) -> Vec<(String, ArgValue)> {
    vec![
        (
            "replaceableSectionArgs".to_owned(),
            ArgValue::map(vec![
                ("shouldSetupReplaceableComponent", ArgValue::boolean(false)),
                ("vanityName", ArgValue::string(vanity_name)),
            ]),
        ),
        (
            "usesActivityDeliverySlot".to_owned(),
            ArgValue::boolean(true),
        ),
        ("isSelfView".to_owned(), ArgValue::boolean(true)),
        ("vanityName".to_owned(), ArgValue::string(vanity_name)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protobuf::{FieldValue, decode_fields};

    fn fields(bytes: &[u8]) -> Vec<(u32, FieldValue)> {
        decode_fields(bytes).unwrap()
    }

    fn bytes_field(fields: &[(u32, FieldValue)], field: u32) -> &[u8] {
        fields
            .iter()
            .find_map(|(f, v)| {
                if *f == field
                    && let FieldValue::Bytes(b) = v
                {
                    return Some(b.as_slice());
                }
                None
            })
            .unwrap_or_else(|| panic!("missing bytes field {field}"))
    }

    fn text_field(fields: &[(u32, FieldValue)], field: u32) -> String {
        String::from_utf8(bytes_field(fields, field).to_vec()).unwrap()
    }

    #[test]
    fn envelope_contains_expected_header_and_pages() {
        let client = SduiClientHeader::default().with_identity("42", "device-abc");
        let pages = PageContext::derived(PAGE_PROFILE_VIEW)
            .with_previous(PageRef::derived(PAGE_FEED_LIST))
            .with_flag("zen", "true");
        let bytes = encode_screen_request(
            &client,
            &pages,
            SCREEN_PROFILE,
            &[
                ("vanityName".to_owned(), ArgValue::string("me")),
                ("vanityNameOrProfileId".to_owned(), ArgValue::string("me")),
            ],
            false,
        );
        let outer = fields(&bytes);
        assert_eq!(text_field(&outer, 3), SCREEN_PROFILE);
        let env = fields(bytes_field(&outer, 2));
        assert_eq!(text_field(&env, 5), PAGE_PROFILE_VIEW);
        let header = fields(bytes_field(&env, 1));
        let client_header = fields(bytes_field(&header, 1));
        assert_eq!(text_field(&client_header, 1), "voyager-ios");
        assert_eq!(text_field(&client_header, 2), "9.32.6682");
        let device = fields(bytes_field(&client_header, 7));
        assert_eq!(text_field(&device, 1), "42");
        let tz = fields(bytes_field(&header, 3));
        assert_eq!(
            tz.iter().find(|(f, _)| *f == 1),
            Some(&(1, FieldValue::Varint((-21_600_000i64) as u64)))
        );
        let current_page = fields(bytes_field(&env, 2));
        assert_eq!(text_field(&current_page, 3), PAGE_PROFILE_VIEW);
        let prev_page = fields(bytes_field(&env, 4));
        assert_eq!(text_field(&prev_page, 3), PAGE_FEED_LIST);
        let ctx = fields(bytes_field(&outer, 6));
        let args_map = fields(bytes_field(&ctx, 1));
        let first_entry = fields(bytes_field(&args_map, 1));
        assert_eq!(text_field(&first_entry, 1), "vanityName");
    }

    #[test]
    fn profile_activity_component_args_are_nested() {
        let client = SduiClientHeader::default();
        let pages = PageContext::derived(PAGE_PROFILE_VIEW)
            .with_previous(PageRef::derived(PAGE_FEED_LIST))
            .with_flag("zen", "true");
        let args = profile_cards_activity_args("alice");
        let bytes = encode_component_request(
            &client,
            &pages,
            COMPONENT_PROFILE_CARDS_ACTIVITY,
            &args,
            SCREEN_PROFILE,
            PROFILE_SCREEN_INSTANCE,
        );
        let outer = fields(&bytes);
        assert_eq!(text_field(&outer, 3), COMPONENT_PROFILE_CARDS_ACTIVITY);
        let ctx = fields(bytes_field(&outer, 5));
        assert_eq!(text_field(&ctx, 4), SCREEN_PROFILE);
        assert_eq!(text_field(&ctx, 5), PROFILE_SCREEN_INSTANCE);
        let args_map = fields(bytes_field(&ctx, 1));
        // Four entries: replaceableSectionArgs, usesActivityDeliverySlot,
        // isSelfView, vanityName.
        let entries: Vec<_> = args_map
            .iter()
            .filter(|(f, _)| *f == 1)
            .map(|(_, v)| match v {
                FieldValue::Bytes(b) => fields(b),
                _ => panic!("expected bytes"),
            })
            .collect();
        assert_eq!(entries.len(), 4);
        assert_eq!(text_field(&entries[0], 1), "replaceableSectionArgs");
        let value_inner = fields(bytes_field(&entries[0], 2));
        let nested_map = fields(bytes_field(&value_inner, 5));
        assert_eq!(nested_map.iter().filter(|(f, _)| *f == 1).count(), 2);
        assert_eq!(text_field(&entries[1], 1), "usesActivityDeliverySlot");
        let bool_inner = fields(bytes_field(&entries[1], 2));
        assert_eq!(bool_inner, vec![(4, FieldValue::Varint(1))]);
    }

    #[test]
    fn action_and_page_bodies_use_correct_outer_tags() {
        let client = SduiClientHeader::default();
        let pages = PageContext::derived(PAGE_PROFILE_VIEW);
        let action = encode_action_request(
            &client,
            &pages,
            ACTION_LOAD_MAIN_PROFILE_ACTIVITY_POSTS,
            &[
                ("cardStyle".to_owned(), ArgValue::string("Classic")),
                ("vanityName".to_owned(), ArgValue::string("alice")),
            ],
            SCREEN_PROFILE,
            PROFILE_SCREEN_INSTANCE,
        );
        let outer = fields(&action);
        assert_eq!(
            text_field(&outer, 5),
            ACTION_LOAD_MAIN_PROFILE_ACTIVITY_POSTS
        );
        let ctx = fields(bytes_field(&outer, 6));
        assert_eq!(text_field(&ctx, 4), SCREEN_PROFILE);

        let pager = encode_page_request(
            &client,
            &pages,
            PAGER_ACTIVITY_DETAIL,
            &[
                (
                    "feedType".to_owned(),
                    ArgValue::string("FeedType_CREATOR_PROFILE_ALL_CONTENT_VIEW"),
                ),
                (
                    "contentType".to_owned(),
                    ArgValue::string("ProfileActivityContentType_ALL_POSTS"),
                ),
            ],
            SCREEN_PROFILE_RECENT_ACTIVITY_ALL,
            &[
                PROFILE_ACTIVITY_SCREEN_INSTANCE.to_owned(),
                PROFILE_ACTIVITY_ALL_SCREEN_INSTANCE.to_owned(),
            ],
        );
        let outer = fields(&pager);
        assert_eq!(text_field(&outer, 4), PAGER_ACTIVITY_DETAIL);
        let ctx = fields(bytes_field(&outer, 5));
        assert_eq!(
            ctx.iter().filter(|(f, _)| *f == 5).count(),
            2,
            "two parent screen instances"
        );
    }
}
