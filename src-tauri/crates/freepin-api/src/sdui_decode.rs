//! Decoders for the JSON SDUI envelope and the protobuf component payload it
//! carries. Extracts the posts shown on profile / feed screens.

use std::collections::{BTreeMap, HashMap};

use base64::Engine;
use serde::Serialize;
use serde_json::Value;

use crate::protobuf::{FieldValue, decode_fields};

pub const DEFAULT_SITE_BASE_URL: &str = "https://www.freepin.com";

pub const POST_COMPONENT: &str = "feed-full-update";
pub const ACTOR_COMPONENT: &str = "feed-actor";
pub const ACTOR_IMAGE_COMPONENT: &str = "feed-actor-image";
pub const ACTOR_SUB_DESCRIPTION_COMPONENT: &str = "feed-actor-sub-description";
pub const COMMENTARY_COMPONENT: &str = "feed-commentary";
pub const UPDATE_IMAGE_COMPONENT: &str = "feed-update-image";
pub const ARTICLE_COMPONENT: &str = "feed-article";

type PbFields = Vec<(u32, FieldValue)>;

/// One post extracted from an SDUI profile or feed response.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Post {
    pub activity_urn: String,
    pub activity_id: String,
    pub share_urn: Option<String>,
    pub author_name: Option<String>,
    pub author_headline: Option<String>,
    pub author_profile_path: Option<String>,
    pub author_profile_url: Option<String>,
    pub author_photo_url: Option<String>,
    pub post_url: Option<String>,
    pub text: Option<String>,
    pub article_title: Option<String>,
    pub article_url: Option<String>,
    pub media_urls: Vec<String>,
    /// Relative age label shown by the UI, e.g. `1mo`, when present.
    pub age: Option<String>,
    pub edited: bool,
    pub visibility: Option<String>,
    #[serde(default)]
    pub reaction_counts: BTreeMap<String, i64>,
    pub reaction_total: i64,
    pub comment_count: i64,
    pub repost_count: i64,
    pub highlighted_reactor_name: Option<String>,
    pub is_repost: bool,
    pub is_sponsored: bool,
    pub update_state: Option<String>,
    pub commenting_disabled: Option<bool>,
    pub is_viewer_content_owner: Option<bool>,
    pub component_types: Vec<String>,
}

/// Decoded posts response for a profile screen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ProfilePosts {
    pub screen_id: Option<String>,
    pub screen_url: Option<String>,
    pub title: Option<String>,
    pub posts: Vec<Post>,
}

type StateVal = Value;

/// Key/value map built from the JSON `states` array.
#[derive(Clone, Debug, Default)]
pub struct StateMap {
    values: HashMap<String, StateVal>,
}

impl StateMap {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    fn from_json(root: &Value) -> Self {
        let mut values = HashMap::new();
        let Some(states) = root.get("states").and_then(Value::as_array) else {
            return Self { values };
        };
        for entry in states {
            let Some(id) = state_id(entry) else {
                continue;
            };
            let Some(value) = entry
                .get("intValue")
                .or_else(|| entry.get("booleanValue"))
                .or_else(|| entry.get("stringValue"))
            else {
                continue;
            };
            values.insert(id.to_owned(), value.clone());
        }
        Self { values }
    }

    fn apply_counts(&self, posts: &mut [Post]) {
        let mut index: HashMap<String, usize> = HashMap::new();
        for (i, post) in posts.iter().enumerate() {
            index.insert(post.activity_urn.clone(), i);
        }
        for (key, value) in &self.values {
            let Some(pos) = key.find("urn:li:activity:") else {
                continue;
            };
            let urn = &key[pos..];
            let Some(&i) = index.get(urn) else {
                continue;
            };
            let prefix = &key[..pos];
            let post = &mut posts[i];
            if let Some(rest) = prefix.strip_prefix("ReactionType_") {
                if let Some(kind) = rest.strip_suffix('_')
                    && let Some(n) = value.as_i64()
                {
                    post.reaction_counts.insert(kind.to_owned(), n);
                }
            } else if prefix == "commentCount-" {
                if let Some(n) = value.as_i64() {
                    post.comment_count = n;
                }
            } else if prefix == "repostCount-" {
                if let Some(n) = value.as_i64() {
                    post.repost_count = n;
                }
            } else if prefix == "highlightedReactorName-" {
                if let Some(s) = value.as_str() {
                    post.highlighted_reactor_name = Some(s.to_owned());
                }
            } else if prefix == "UpdateState" {
                if let Some(s) = value.as_str() {
                    post.update_state = Some(s.to_owned());
                }
            } else if prefix == "commentingDisabled-" {
                if let Some(b) = value.as_bool() {
                    post.commenting_disabled = Some(b);
                }
            } else if prefix == "isUpdateActorDirectConnection-" {
                // Not exposed as a dedicated field; kept in state map only.
            }
        }
        for post in posts.iter_mut() {
            post.reaction_total = post.reaction_counts.values().sum();
        }
    }
}

fn state_id(entry: &Value) -> Option<&str> {
    let key = entry.get("key")?;
    key.get("key")
        .and_then(|k| k.get("id"))
        .or_else(|| key.get("id"))
        .and_then(Value::as_str)
}

/// A JSON SDUI response decoded into metadata, state map, and protobuf payloads.
#[derive(Clone, Debug, Default)]
pub struct DecodedScreen {
    pub screen_id: Option<String>,
    pub screen_url: Option<String>,
    pub title: Option<String>,
    pub states: StateMap,
    pub payloads: Vec<Vec<u8>>,
}

/// Decode a JSON SDUI response (`Accept: application/json`).
pub fn decode_screen_json(body: &[u8]) -> Result<DecodedScreen, String> {
    let root: Value =
        serde_json::from_slice(body).map_err(|e| format!("invalid SDUI JSON: {e}"))?;
    let states = StateMap::from_json(&root);
    let screen = root.get("screen");
    let screen_id = screen
        .and_then(|s| s.get("screenId"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let screen_url = root
        .get("url")
        .and_then(Value::as_str)
        .or_else(|| screen.and_then(|s| s.get("url")).and_then(Value::as_str))
        .map(ToOwned::to_owned);
    let title = screen
        .and_then(|s| s.get("title"))
        .and_then(|t| find_first_string(t).map(ToOwned::to_owned));
    let mut payloads = Vec::new();
    collect_payloads(&root, &mut payloads);
    Ok(DecodedScreen {
        screen_id,
        screen_url,
        title,
        states,
        payloads,
    })
}

fn find_first_string(value: &Value) -> Option<&str> {
    match value {
        Value::String(s) => Some(s.as_str()),
        Value::Object(map) => map.values().find_map(find_first_string),
        Value::Array(arr) => arr.iter().find_map(find_first_string),
        _ => None,
    }
}

fn collect_payloads(value: &Value, out: &mut Vec<Vec<u8>>) {
    match value {
        Value::Object(map) => {
            if let Some(payload) = map
                .get("compactData")
                .and_then(|c| c.get("payload"))
                .and_then(Value::as_str)
                && let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(payload)
                && !out.iter().any(|existing| existing == &raw)
            {
                out.push(raw);
            }
            for child in map.values() {
                collect_payloads(child, out);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                collect_payloads(child, out);
            }
        }
        _ => {}
    }
}

/// Decode a profile-posts screen response (JSON form) using the normalized
/// default site base for permalink/profile URL normalization.
pub fn decode_profile_posts_json(body: &[u8]) -> Result<ProfilePosts, String> {
    decode_profile_posts_json_with_base(body, DEFAULT_SITE_BASE_URL)
}

/// Decode a profile-posts screen response, normalizing site-relative post and
/// profile links against `base_url` (for direct mode this is the live host).
pub fn decode_profile_posts_json_with_base(
    body: &[u8],
    base_url: &str,
) -> Result<ProfilePosts, String> {
    let screen = decode_screen_json(body)?;
    let mut posts = extract_posts_from_payloads_with_base(&screen.payloads, base_url);
    screen.states.apply_counts(&mut posts);
    Ok(ProfilePosts {
        screen_id: screen.screen_id,
        screen_url: screen.screen_url,
        title: screen.title,
        posts,
    })
}

/// Decode a feed screen response (JSON form) using the normalized default base.
pub fn decode_feed_posts_json(body: &[u8]) -> Result<Vec<Post>, String> {
    decode_feed_posts_json_with_base(body, DEFAULT_SITE_BASE_URL)
}

/// Decode a feed screen response, normalizing links against `base_url`.
pub fn decode_feed_posts_json_with_base(body: &[u8], base_url: &str) -> Result<Vec<Post>, String> {
    let screen = decode_screen_json(body)?;
    let mut posts = extract_posts_from_payloads_with_base(&screen.payloads, base_url);
    screen.states.apply_counts(&mut posts);
    Ok(posts)
}

/// Extract posts from raw protobuf SDUI payloads using the normalized default base.
pub fn extract_posts_from_payloads(payloads: &[Vec<u8>]) -> Vec<Post> {
    extract_posts_from_payloads_with_base(payloads, DEFAULT_SITE_BASE_URL)
}

/// Extract posts from raw protobuf SDUI payloads, normalizing site links against
/// `base_url`.
pub fn extract_posts_from_payloads_with_base(payloads: &[Vec<u8>], base_url: &str) -> Vec<Post> {
    let mut out = Vec::new();
    for payload in payloads {
        let mut post_payloads = Vec::new();
        find_post_payloads(payload, &mut post_payloads, 0);
        for post_payload in post_payloads {
            if let Some(post) = extract_post(&post_payload, base_url) {
                out.push(post);
            }
        }
    }
    out
}

fn parse_fields(bytes: &[u8]) -> Option<PbFields> {
    decode_fields(bytes).ok()
}

fn bytes_fields(fields: &PbFields, number: u32) -> Vec<&[u8]> {
    fields
        .iter()
        .filter_map(|(f, v)| {
            if *f == number
                && let FieldValue::Bytes(b) = v
            {
                return Some(b.as_slice());
            }
            None
        })
        .collect()
}

fn is_text(bytes: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(bytes).ok()?;
    if s.is_empty() {
        return None;
    }
    if s.chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return None;
    }
    Some(s.to_owned())
}

fn component_name(bytes: &[u8]) -> Option<String> {
    let fields = parse_fields(bytes)?;
    let field1 = bytes_fields(&fields, 1).into_iter().next()?;
    let name = std::str::from_utf8(field1).ok()?;
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

fn find_post_payloads(buf: &[u8], out: &mut Vec<Vec<u8>>, depth: usize) {
    if depth > 60 || buf.len() < 4 {
        return;
    }
    let Some(fields) = parse_fields(buf) else {
        return;
    };
    let is_post = fields.iter().any(|(f, v)| {
        *f == 26
            && matches!(v, FieldValue::Bytes(b)
                if component_name(b).as_deref() == Some(POST_COMPONENT))
    });
    if is_post {
        if let Some(payload) = bytes_fields(&fields, 35).into_iter().next() {
            out.push(payload.to_vec());
        }
        return;
    }
    for (_, v) in &fields {
        if let FieldValue::Bytes(b) = v
            && is_text(b).is_none()
        {
            find_post_payloads(b, out, depth + 1);
        }
    }
}

fn find_component_fields(buf: &[u8], name: &str) -> Option<PbFields> {
    find_component_inner(buf, name, 0)
}

fn find_component_inner(buf: &[u8], name: &str, depth: usize) -> Option<PbFields> {
    if depth > 60 {
        return None;
    }
    let fields = parse_fields(buf)?;
    let matches = fields.iter().any(|(f, v)| {
        *f == 26
            && matches!(v, FieldValue::Bytes(b)
                if component_name(b).as_deref() == Some(name))
    });
    if matches {
        return Some(fields);
    }
    for (_, v) in &fields {
        if let FieldValue::Bytes(b) = v
            && is_text(b).is_none()
            && let Some(found) = find_component_inner(b, name, depth + 1)
        {
            return Some(found);
        }
    }
    None
}

fn collect_text_from_fields(fields: &PbFields, out: &mut Vec<(u32, String)>, depth: usize) {
    if depth > 60 {
        return;
    }
    for (f, v) in fields {
        if let FieldValue::Bytes(b) = v {
            if let Some(text) = is_text(b) {
                out.push((*f, text));
            } else {
                if let Some(sub) = parse_fields(b) {
                    collect_text_from_fields(&sub, out, depth + 1);
                }
            }
        }
    }
}

fn component_text_leaves(payload: &[u8], component: &str) -> Vec<(u32, String)> {
    let Some(fields) = find_component_fields(payload, component) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect_text_from_fields(&fields, &mut out, 0);
    out
}

fn all_text_leaves(payload: &[u8]) -> Vec<String> {
    fn walk(buf: &[u8], out: &mut Vec<String>, depth: usize) {
        if depth > 60 {
            return;
        }
        let Some(fields) = parse_fields(buf) else {
            return;
        };
        for (_, v) in fields {
            if let FieldValue::Bytes(b) = v {
                if let Some(text) = is_text(&b) {
                    out.push(text);
                } else {
                    walk(&b, out, depth + 1);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(payload, &mut out, 0);
    out
}

fn extract_urls(text: &str) -> Vec<String> {
    let http = text.find("http://");
    let https = text.find("https://");
    let start = match (http, https) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    match start {
        Some(index) => collect_url_at(text, index, Vec::new()),
        None => Vec::new(),
    }
}

fn collect_url_at(text: &str, start: usize, mut out: Vec<String>) -> Vec<String> {
    let rest = &text[start..];
    let end = rest
        .char_indices()
        .find(|(_, c)| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>'))
        .map(|(i, _)| i)
        .unwrap_or(rest.len());
    let url = rest[..end].trim_end_matches(['.', ',', ')', ']']);
    if url.len() > 8 {
        out.push(url.to_owned());
    }
    // Continue scanning after this URL in case one string contains several.
    out.extend(extract_urls(&rest[end..]));
    out
}

fn find_rich_text_named(buf: &[u8], name: &str) -> Option<String> {
    fn walk(buf: &[u8], name: &str, depth: usize) -> Option<String> {
        if depth > 60 {
            return None;
        }
        let fields = parse_fields(buf)?;
        let is_name = fields.iter().any(|(f, v)| {
            *f == 33
                && matches!(v, FieldValue::Bytes(b)
                    if std::str::from_utf8(b).ok() == Some(name))
        });
        if is_name
            && let Some(f29) = bytes_fields(&fields, 29).into_iter().next()
            && let Some(text) = decode_rich_text(f29)
        {
            return Some(text);
        }
        for (_, v) in &fields {
            if let FieldValue::Bytes(b) = v
                && is_text(b).is_none()
                && let Some(found) = walk(b, name, depth + 1)
            {
                return Some(found);
            }
        }
        None
    }
    walk(buf, name, 0)
}

fn decode_rich_text(bytes: &[u8]) -> Option<String> {
    let first = parse_fields(bytes)?;
    let level1 = bytes_fields(&first, 1).into_iter().next()?;
    let second = parse_fields(level1)?;
    let text = bytes_fields(&second, 1).into_iter().next()?;
    std::str::from_utf8(text).ok().map(ToOwned::to_owned)
}

fn is_actor_noise(s: &str, slug: Option<&str>) -> bool {
    matches!(
        s,
        "profile_view_base" | "true" | "false" | "LoadingNamespace" | "MemoryNamespace"
    ) || s.starts_with("com.")
        || s.starts_with("urn:")
        || s.starts_with('/')
        || s.starts_with("http")
        || s.contains('\n')
        || Some(s) == slug
}

fn normalize_site_url(url: &str, base_url: &str) -> String {
    if url.starts_with('/') {
        return format!("{}{}", base_url.trim_end_matches('/'), url);
    }
    let Some(scheme_end) = url.find("://") else {
        return url.to_owned();
    };
    let after_scheme = &url[scheme_end + 3..];
    let Some(path_start) = after_scheme.find('/') else {
        return url.to_owned();
    };
    format!(
        "{}{}",
        base_url.trim_end_matches('/'),
        &after_scheme[path_start..]
    )
}

fn looks_like_age(part: &str) -> bool {
    let part = part.trim();
    if part.len() < 2 {
        return false;
    }
    let digits_end = part
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_digit())
        .map(|(i, c)| i + c.len_utf8())
        .last()
        .unwrap_or(0);
    if digits_end == 0 {
        return false;
    }
    let suffix = &part[digits_end..];
    matches!(suffix, "s" | "m" | "h" | "d" | "w" | "mo" | "y")
}

fn map_string_value(payload: &[u8], target_key: &str) -> Option<String> {
    fn decode_wrapper(wrapper: &[u8]) -> Option<String> {
        let inner = parse_fields(wrapper)?;
        let first = inner.first()?;
        match &first.1 {
            FieldValue::Bytes(b) => std::str::from_utf8(b).ok().map(ToOwned::to_owned),
            FieldValue::Varint(v) => Some(v.to_string()),
            _ => None,
        }
    }
    fn walk(buf: &[u8], target_key: &str, depth: usize) -> Option<String> {
        if depth > 60 {
            return None;
        }
        let fields = parse_fields(buf)?;
        if !fields.is_empty()
            && fields
                .iter()
                .all(|(f, v)| *f == 1 && matches!(v, FieldValue::Bytes(_)))
        {
            let mut all_entries = true;
            for (_, v) in &fields {
                let FieldValue::Bytes(entry_bytes) = v else {
                    all_entries = false;
                    break;
                };
                let Some(entry) = parse_fields(entry_bytes) else {
                    all_entries = false;
                    break;
                };
                let key = entry.iter().find_map(|(f, v)| match (f, v) {
                    (1, FieldValue::Bytes(b)) => std::str::from_utf8(b).ok(),
                    _ => None,
                });
                let wrapper = entry.iter().find_map(|(f, v)| match (f, v) {
                    (2, FieldValue::Bytes(b)) => Some(b.as_slice()),
                    _ => None,
                });
                let (Some(key), Some(wrapper)) = (key, wrapper) else {
                    all_entries = false;
                    break;
                };
                if key == target_key
                    && let Some(value) = decode_wrapper(wrapper)
                {
                    return Some(value);
                }
            }
            if all_entries {
                // A map with no matching key; still scan nested values.
                for (_, v) in &fields {
                    if let FieldValue::Bytes(entry_bytes) = v
                        && let Some(entry) = parse_fields(entry_bytes)
                    {
                        for (_, ev) in entry {
                            if let FieldValue::Bytes(b) = ev
                                && let Some(found) = walk(&b, target_key, depth + 1)
                            {
                                return Some(found);
                            }
                        }
                    }
                }
                return None;
            }
        }
        for (_, v) in &fields {
            if let FieldValue::Bytes(b) = v
                && is_text(b).is_none()
                && let Some(found) = walk(b, target_key, depth + 1)
            {
                return Some(found);
            }
        }
        None
    }
    walk(payload, target_key, 0)
}

fn post_flags(payload: &[u8]) -> (bool, bool) {
    let repost = map_string_value(payload, "isRepost")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let sponsored = map_string_value(payload, "isSponsored")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    (repost, sponsored)
}

fn collect_component_types(payload: &[u8]) -> Vec<String> {
    fn walk(buf: &[u8], out: &mut Vec<String>, depth: usize) {
        if depth > 60 {
            return;
        }
        let Some(fields) = parse_fields(buf) else {
            return;
        };
        for (f, v) in &fields {
            if *f == 26 {
                if let FieldValue::Bytes(b) = v
                    && let Some(name) = component_name(b)
                    && !out.contains(&name)
                {
                    out.push(name);
                }
            } else if let FieldValue::Bytes(b) = v
                && is_text(b).is_none()
            {
                walk(b, out, depth + 1);
            }
        }
    }
    let mut out = Vec::new();
    walk(payload, &mut out, 0);
    out
}

fn extract_activity_and_share(texts: &[String]) -> (String, Option<String>) {
    let mut activity = None;
    let mut share = None;
    for text in texts {
        if activity.is_none()
            && let Some(pos) = text.find("urn:li:activity:")
        {
            let rest = &text[pos..];
            let digits: String = rest["urn:li:activity:".len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if digits.len() >= 15 {
                activity = Some(format!("urn:li:activity:{digits}"));
            }
        }
        if share.is_none()
            && let Some(pos) = text.find("urn:li:share:")
        {
            let rest = &text[pos..];
            let digits: String = rest["urn:li:share:".len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if digits.len() >= 15 {
                share = Some(format!("urn:li:share:{digits}"));
            }
        }
    }
    (activity.unwrap_or_default(), share)
}

fn scan_urls_in_bytes(buf: &[u8], out: &mut Vec<String>) {
    let mut i = 0usize;
    while i < buf.len() {
        let rest = &buf[i..];
        let found = if rest.starts_with(b"https://") {
            Some(8)
        } else if rest.starts_with(b"http://") {
            Some(7)
        } else {
            None
        };
        let Some(prefix_len) = found else {
            i += 1;
            continue;
        };
        let mut end = i + prefix_len;
        while end < buf.len() {
            let b = buf[end];
            if !(0x21..=0x7e).contains(&b) || matches!(b, b'"' | b'\'' | b'<' | b'>') {
                break;
            }
            end += 1;
        }
        let bytes = &buf[i..end];
        let trimmed = bytes
            .iter()
            .rposition(|b| !matches!(b, b'.' | b',' | b')' | b']'))
            .map(|last| &bytes[..=last])
            .unwrap_or(&[]);
        if trimmed.len() > 8
            && let Ok(url) = std::str::from_utf8(trimmed)
            && !out.iter().any(|existing| existing == url)
        {
            out.push(url.to_owned());
        }
        i = end.max(i + prefix_len);
    }
}

fn component_urls(payload: &[u8], component: &str) -> Vec<String> {
    let Some(fields) = find_component_fields(payload, component) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (_, value) in &fields {
        if let FieldValue::Bytes(bytes) = value {
            scan_urls_in_bytes(bytes, &mut out);
        }
    }
    out
}

fn find_any_rich_text(payload: &[u8]) -> Option<String> {
    fn walk(buf: &[u8], depth: usize) -> Option<String> {
        if depth > 60 {
            return None;
        }
        let fields = parse_fields(buf)?;
        for f29 in bytes_fields(&fields, 29) {
            if let Some(text) = decode_rich_text(f29)
                && !text.is_empty()
            {
                return Some(text);
            }
        }
        for (_, value) in &fields {
            if let FieldValue::Bytes(bytes) = value
                && is_text(bytes).is_none()
                && let Some(found) = walk(bytes, depth + 1)
            {
                return Some(found);
            }
        }
        None
    }
    walk(payload, 0)
}

fn component_any_rich_text(payload: &[u8], component: &str) -> Option<String> {
    let fields = find_component_fields(payload, component)?;
    for (_, value) in &fields {
        if let FieldValue::Bytes(bytes) = value
            && let Some(text) = find_any_rich_text(bytes)
            && !text.is_empty()
        {
            return Some(text);
        }
    }
    None
}

fn extract_post(payload: &[u8], base_url: &str) -> Option<Post> {
    let all_leaves = all_text_leaves(payload);
    let (activity_urn, share_urn) = extract_activity_and_share(&all_leaves);
    if activity_urn.is_empty() {
        return None;
    }
    let activity_id = activity_urn
        .strip_prefix("urn:li:activity:")
        .unwrap_or(&activity_urn)
        .to_owned();

    let actor_leaves = component_text_leaves(payload, ACTOR_COMPONENT);
    let mut field3 = Vec::new();
    let mut profile_path = None;
    for (f, s) in &actor_leaves {
        if *f == 3 {
            field3.push(s.as_str());
        } else if *f == 9 && s.starts_with("/in/") && profile_path.is_none() {
            profile_path = Some(s.clone());
        }
    }
    let slug = profile_path
        .as_deref()
        .and_then(|p| p.trim_matches('/').strip_prefix("in/"))
        .map(ToOwned::to_owned);
    let mut names = field3
        .into_iter()
        .filter(|s| !is_actor_noise(s, slug.as_deref()));
    let author_name = names.next().map(ToOwned::to_owned);
    let author_headline = names.next().map(ToOwned::to_owned);

    let image_urls = component_urls(payload, ACTOR_IMAGE_COMPONENT);
    let author_photo_url = image_urls
        .into_iter()
        .find(|u| u.contains("/dms/image") || (u.contains("/media/") && !u.ends_with(".json")));

    let sub_leaves = component_text_leaves(payload, ACTOR_SUB_DESCRIPTION_COMPONENT);
    let mut age = None;
    let mut edited = false;
    let mut visibility = None;
    for (_, text) in &sub_leaves {
        if let Some(pos) = text.find("Visibility:") {
            visibility = Some(text[pos..].trim().to_owned());
        }
        for part in text.split('•') {
            let part = part.trim();
            if part == "Edited" {
                edited = true;
            } else if age.is_none() && looks_like_age(part) {
                age = Some(part.to_owned());
            }
        }
    }

    let text = find_rich_text_named(payload, "commentary")
        .filter(|t| !t.is_empty())
        .map(Some)
        .unwrap_or(None);

    let article_title =
        component_any_rich_text(payload, ARTICLE_COMPONENT).filter(|t| !t.is_empty());
    let article_urls = component_urls(payload, ARTICLE_COMPONENT);
    let article_url = article_urls.into_iter().find(|u| {
        !u.contains("/search/results")
            && !u.contains("/safety/go")
            && !u.contains("/dms/image")
            && !u.ends_with(".json")
    });

    let update_urls = component_urls(payload, UPDATE_IMAGE_COMPONENT);
    let mut media_urls: Vec<String> = update_urls
        .into_iter()
        .filter(|u| u.contains("/dms/image") || (u.contains("/media/") && !u.ends_with(".json")))
        .collect();
    media_urls.sort();
    media_urls.dedup();

    let post_url_raw = all_leaves
        .iter()
        .flat_map(|s| extract_urls(s))
        .find(|u| u.contains("/posts/") || u.contains("/feed/update/"));
    let post_url = post_url_raw
        .as_deref()
        .map(|u| normalize_site_url(u, base_url));
    let author_profile_url = profile_path
        .as_deref()
        .map(|p| normalize_site_url(p, base_url));

    let (is_repost, is_sponsored) = post_flags(payload);
    let mut component_types = collect_component_types(payload);
    if !component_types.iter().any(|name| name == POST_COMPONENT) {
        component_types.insert(0, POST_COMPONENT.to_owned());
    }

    Some(Post {
        activity_urn,
        activity_id,
        share_urn,
        author_name,
        author_headline,
        author_profile_path: profile_path,
        author_profile_url,
        author_photo_url,
        post_url,
        text,
        article_title,
        article_url,
        media_urls,
        age,
        edited,
        visibility,
        reaction_counts: BTreeMap::new(),
        reaction_total: 0,
        comment_count: 0,
        repost_count: 0,
        highlighted_reactor_name: None,
        is_repost,
        is_sponsored,
        update_state: None,
        commenting_disabled: None,
        is_viewer_content_owner: map_string_value(payload, "isViewerContentOwner")
            .map(|v| v == "true" || v == "1"),
        component_types,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protobuf::Message;
    use serde_json::json;

    fn component(name: &str, payload: &Message) -> Message {
        let mut header = Message::new();
        header.string(1, name);
        let mut c = Message::new();
        c.message(26, &header);
        c.message(35, payload);
        c
    }

    fn synthetic_post() -> Vec<u8> {
        // commentary rich text: field33 "commentary", field29 -> f1 -> f1 text
        let mut text_inner = Message::new();
        text_inner.string(1, "Hello from the test post");
        let mut text_outer = Message::new();
        text_outer.message(1, &text_inner);
        let mut commentary = Message::new();
        commentary.string(33, "commentary");
        commentary.message(29, &text_outer);
        let mut commentary_component = Message::new();
        let mut cname = Message::new();
        cname.string(1, "feed-commentary");
        commentary_component.message(26, &cname);
        commentary_component.message(29, &text_outer);
        commentary_component.string(33, "commentary");

        // actor
        let mut actor_payload = Message::new();
        actor_payload.string(3, "Alice Example");
        actor_payload.string(3, "Engineer");
        actor_payload.string(3, "profile_view_base");
        actor_payload.string(3, "alice-example");
        actor_payload.string(3, "true");
        actor_payload.string(9, "/in/alice-example/");
        let actor = component("feed-actor", &actor_payload);

        // actor image
        let mut img_payload = Message::new();
        img_payload.string(
            1,
            "https://media.freepin.com/dms/image/v2/avatar/profile-displayphoto-scale_200_200/x",
        );
        let actor_img = component("feed-actor-image", &img_payload);

        // sub description with age/edited/visibility
        let mut sub_payload = Message::new();
        sub_payload.string(1, "1mo • Edited •  ");
        sub_payload.string(4, "Visibility: Global");
        let sub = component("feed-actor-sub-description", &sub_payload);

        // update image
        let mut update_payload = Message::new();
        update_payload.string(
            1,
            "https://media.freepin.com/dms/image/v2/post/feedshare-shrink_480/y?e=1&v=beta&t=abc",
        );
        let update_img = component("feed-update-image", &update_payload);

        // article
        let mut art_text_inner = Message::new();
        art_text_inner.string(1, "Article Title");
        let mut art_text_outer = Message::new();
        art_text_outer.message(1, &art_text_inner);
        let mut article_payload = Message::new();
        article_payload.string(1, "View link https://example.test/article");
        article_payload.string(33, "smallImageArticle");
        article_payload.message(29, &art_text_outer);
        let article = component("feed-article", &article_payload);

        // full update payload
        let mut post_payload = Message::new();
        post_payload.message(1, &commentary_component);
        post_payload.message(1, &actor);
        post_payload.message(1, &actor_img);
        post_payload.message(1, &sub);
        post_payload.message(1, &update_img);
        post_payload.message(1, &article);
        post_payload.string(1, "urn:li:activity:1234567890123456789");
        post_payload.string(1, "urn:li:share:9876543210987654321");
        post_payload.string(
            1,
            "https://www.freepin.com/posts/alice-example_hello-share-9876543210987654321-abc",
        );

        // post component inside a wrapper
        let mut post_header = Message::new();
        post_header.string(1, "feed-full-update");
        let mut post_node = Message::new();
        post_node.message(26, &post_header);
        post_node.message(35, &post_payload);

        let mut root = Message::new();
        root.message(1, &post_node);
        root.into_bytes()
    }

    #[test]
    fn extracts_synthetic_post_with_all_details() {
        let payload = synthetic_post();
        let posts = extract_posts_from_payloads(&[payload]);
        assert_eq!(posts.len(), 1);
        let p = &posts[0];
        assert_eq!(p.activity_urn, "urn:li:activity:1234567890123456789");
        assert_eq!(p.activity_id, "1234567890123456789");
        assert_eq!(
            p.share_urn.as_deref(),
            Some("urn:li:share:9876543210987654321")
        );
        assert_eq!(p.author_name.as_deref(), Some("Alice Example"));
        assert_eq!(p.author_headline.as_deref(), Some("Engineer"));
        assert_eq!(p.author_profile_path.as_deref(), Some("/in/alice-example/"));
        assert_eq!(
            p.author_profile_url.as_deref(),
            Some("https://www.freepin.com/in/alice-example/")
        );
        assert!(
            p.author_photo_url
                .as_deref()
                .unwrap()
                .contains("/dms/image")
        );
        assert_eq!(p.text.as_deref(), Some("Hello from the test post"));
        assert_eq!(p.article_title.as_deref(), Some("Article Title"));
        assert_eq!(
            p.article_url.as_deref(),
            Some("https://example.test/article")
        );
        assert_eq!(p.age.as_deref(), Some("1mo"));
        assert!(p.edited);
        assert_eq!(p.visibility.as_deref(), Some("Visibility: Global"));
        assert_eq!(p.media_urls.len(), 1);
        assert!(
            p.post_url
                .as_deref()
                .unwrap()
                .contains("/posts/alice-example")
        );
        assert!(p.component_types.contains(&"feed-actor".to_owned()));
        assert!(p.component_types.contains(&"feed-full-update".to_owned()));
    }

    #[test]
    fn decodes_screen_json_and_applies_states() {
        let payload = synthetic_post();
        let b64 = base64::engine::general_purpose::STANDARD.encode(payload);
        let root = json!({
            "url": "/in/alice-example/recent-activity/all",
            "screen": {
                "screenId": "com.freepin.sdui.flagshipnav.profile.ProfileRecentActivityAll",
                "title": {"text": "All activity"},
                "singleComponent": {"compactData": {"payload": b64}}
            },
            "states": [
                {"stringValue": "Default", "key": {"namespace": "MemoryNamespace", "key": {"id": "reactionState-urn:li:activity:1234567890123456789"}}},
                {"intValue": 6, "key": {"namespace": "MemoryNamespace", "key": {"id": "ReactionType_LIKE_urn:li:activity:1234567890123456789"}}},
                {"intValue": 2, "key": {"namespace": "MemoryNamespace", "key": {"id": "ReactionType_PRAISE_urn:li:activity:1234567890123456789"}}},
                {"intValue": 3, "key": {"namespace": "MemoryNamespace", "key": {"id": "commentCount-urn:li:activity:1234567890123456789"}}},
                {"intValue": 1, "key": {"namespace": "MemoryNamespace", "key": {"id": "repostCount-urn:li:activity:1234567890123456789"}}},
                {"stringValue": "Bob", "key": {"namespace": "MemoryNamespace", "key": {"id": "highlightedReactorName-urn:li:activity:1234567890123456789"}}},
                {"booleanValue": false, "key": {"namespace": "MemoryNamespace", "key": {"id": "commentingDisabled-urn:li:activity:1234567890123456789"}}},
                {"stringValue": "Expanded", "key": {"namespace": "MemoryNamespace", "key": {"id": "UpdateStateurn:li:activity:1234567890123456789"}}}
            ]
        });
        let body = serde_json::to_vec(&root).unwrap();
        let decoded = decode_profile_posts_json(&body).unwrap();
        assert_eq!(
            decoded.screen_id.as_deref(),
            Some("com.freepin.sdui.flagshipnav.profile.ProfileRecentActivityAll")
        );
        assert_eq!(decoded.title.as_deref(), Some("All activity"));
        assert_eq!(decoded.posts.len(), 1);
        let p = &decoded.posts[0];
        assert_eq!(p.reaction_counts.get("LIKE"), Some(&6));
        assert_eq!(p.reaction_counts.get("PRAISE"), Some(&2));
        assert_eq!(p.reaction_total, 8);
        assert_eq!(p.comment_count, 3);
        assert_eq!(p.repost_count, 1);
        assert_eq!(p.highlighted_reactor_name.as_deref(), Some("Bob"));
        assert_eq!(p.commenting_disabled, Some(false));
        assert_eq!(p.update_state.as_deref(), Some("Expanded"));
    }

    #[test]
    fn post_and_profile_posts_serialize_cleanly() {
        let payload = synthetic_post();
        let b64 = base64::engine::general_purpose::STANDARD.encode(payload);
        let root = json!({
            "url": "/in/alice-example/recent-activity/all",
            "screen": {"screenId": "com.freepin.sdui.profile.ProfileRecentActivityAll", "title": "All activity"},
            "compactData": {"payload": b64},
            "states": []
        });
        let body = serde_json::to_vec(&root).unwrap();
        let decoded = decode_profile_posts_json(&body).unwrap();
        let value = serde_json::to_value(&decoded).unwrap();
        assert!(value.is_object());
        assert!(value["screen_id"].is_string());
        assert!(value["posts"].is_array());
        let post = &value["posts"][0];
        assert!(post["activity_urn"].is_string());
        assert!(post["text"].is_string());
        assert!(post["reaction_counts"].is_object());
        assert!(post["media_urls"].is_array());
        assert!(post["edited"].is_boolean());
        assert!(post["comment_count"].is_number());
        // Round-trips through any JSON parser as a clean document.
        let text = serde_json::to_string(&value).unwrap();
        let reparsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(reparsed, value);
    }

    #[test]
    fn base_url_controls_normalized_post_and_profile_links() {
        let payload = synthetic_post();
        let posts = extract_posts_from_payloads_with_base(&[payload], "https://api.example.test");
        assert_eq!(posts.len(), 1);
        let p = &posts[0];
        assert_eq!(
            p.author_profile_url.as_deref(),
            Some("https://api.example.test/in/alice-example/")
        );
        assert!(
            p.post_url
                .as_deref()
                .unwrap()
                .starts_with("https://api.example.test/posts/")
        );
    }

    #[test]
    fn extracts_urls_and_age_parsing() {
        assert_eq!(
            extract_urls("see https://example.test/a?x=1 and https://example.test/b"),
            vec![
                "https://example.test/a?x=1".to_owned(),
                "https://example.test/b".to_owned()
            ]
        );
        assert!(looks_like_age("1mo"));
        assert!(looks_like_age("12d"));
        assert!(!looks_like_age("Edited"));
        assert!(!looks_like_age("Visibility: Global"));
    }
}
