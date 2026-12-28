//! Direct LinkedIn app-API client, ported from `freepin-api-rs`.
//!
//! The browser sidecar (`sidecars/x_proxy.py`) is still used for the initial
//! interactive login and for sending messages, but reads (feed, articles,
//! conversations, profile, session validation) now go straight to the
//! LinkedIn app API with the session cookies the client already stores. That
//! removes the fragile DOM parsing and browser-fingerprint dependence from
//! every read path.
use freepin_api::{LiveClient, Post as FreepinPost, Session as FreepinSession, WireProfile};
use serde_json::{json, Value};

fn wire_profile() -> WireProfile {
    WireProfile {
        namespace: "com.linkedin".to_owned(),
        base_url: "https://www.linkedin.com".to_owned(),
        voyager_accept_pb: "application/vnd.linkedin.deduped+x-protobuf".to_owned(),
        voyager_accept_gql: "application/vnd.linkedin.deduped+x-protobuf+2.0+gql".to_owned(),
        sdui_descriptor_url: "https://www.linkedin.com/sdui/flagship/dev/main.desc".to_owned(),
        app_bundle_id: "com.linkedin.LinkedIn".to_owned(),
        x_li_track_app_id: "com.linkedin.LinkedIn".to_owned(),
    }
}

fn session(cookies: &str) -> FreepinSession {
    FreepinSession::from_cookie_header(cookies.to_owned(), None)
        .with_user_agent("linkedin/9.32.6682 CFNetwork/3860.500.112 Darwin/25.4.0")
        .with_lang("en-US")
}

pub fn client(cookies: &str) -> Result<LiveClient, String> {
    LiveClient::with_wire_profile(session(cookies), wire_profile()).map_err(|e| e.to_string())
}

fn profile_slug(raw: Option<&str>) -> String {
    let Some(raw) = raw else { return String::new() };
    let raw = raw.trim();
    let after = if let Some(i) = raw.find("/in/") {
        &raw[i + 4..]
    } else {
        return raw.trim_matches('/').to_owned();
    };
    after
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim()
        .to_owned()
}

fn age_to_timestamp(age: Option<&str>) -> u64 {
    let now = chrono::Utc::now().timestamp().max(0) as u64;
    let Some(age) = age else { return now };
    let a = age.trim().to_lowercase();
    if a.is_empty() || a.contains("now") {
        return now;
    }
    let re = regex::Regex::new(r"^(\d+)\s*(mo|min|yr|y|w|d|h|m|s)$").ok();
    let Some(cap) = re.and_then(|re| re.captures(&a)) else {
        return now;
    };
    let n: u64 = cap.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    let unit = cap.get(2).map(|m| m.as_str()).unwrap_or("m");
    let secs = match unit {
        "mo" => 30 * 86_400,
        "yr" | "y" => 365 * 86_400,
        "w" => 7 * 86_400,
        "d" => 86_400,
        "h" => 3_600,
        "min" | "m" => 60,
        "s" => 1,
        _ => 60,
    };
    now.saturating_sub(n.saturating_mul(secs))
}

fn post_text(p: &FreepinPost) -> String {
    let mut text = p.text.clone().unwrap_or_default();
    if text.trim().is_empty() {
        if let Some(title) = &p.article_title {
            text = title.clone();
        }
        if let Some(url) = &p.article_url {
            if !text.contains(url) {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(url);
            }
        }
    }
    text
}

fn is_video_post(p: &FreepinPost) -> bool {
    p.component_types.iter().any(|c| {
        let c = c.to_lowercase();
        c.contains("video") || c.contains("reel")
    }) || p
        .media_urls
        .iter()
        .any(|u| u.contains(".mp4") || u.contains(".m3u8") || u.contains("/video"))
}

fn map_post(p: &FreepinPost) -> Option<Value> {
    let id = if !p.activity_id.trim().is_empty() {
        p.activity_id.clone()
    } else {
        p.activity_urn.rsplit(':').next().unwrap_or("").to_owned()
    };
    if id.is_empty() {
        return None;
    }
    let slug = profile_slug(p.author_profile_path.as_deref().or(p.author_profile_url.as_deref()));
    let author = p
        .author_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| slug.clone());
    let username = if slug.is_empty() { author.clone() } else { slug };
    let text = post_text(p);
    if text.trim().is_empty() && p.media_urls.is_empty() {
        return None;
    }
    Some(json!({
        "id": id,
        "author": author,
        "username": username,
        "text": text,
        "media": p.media_urls,
        "is_video": is_video_post(p),
        "is_connection": false,
        "timestamp": age_to_timestamp(p.age.as_deref()),
    }))
}

/// Home feed posts in the shape `LinkedInIngester::parse_browser_feed` reads.
pub fn feed(cookies: &str) -> Result<Value, String> {
    let c = client(cookies)?;
    let posts = c.home_feed().map_err(|e| e.to_string())?;
    let mapped: Vec<Value> = posts.iter().filter_map(map_post).collect();
    if mapped.is_empty() {
        return Err("linkedin feed returned no posts".to_owned());
    }
    Ok(json!({ "posts": mapped }))
}

/// Long-form article cards found in the home feed, in the shape
/// `LinkedInIngester::parse_browser_articles` reads (unified Articles view).
pub fn articles(cookies: &str) -> Result<Value, String> {
    let c = client(cookies)?;
    let posts = c.home_feed().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for p in &posts {
        let url = p
            .article_url
            .clone()
            .or_else(|| p.post_url.clone())
            .unwrap_or_default();
        let title = p.article_title.clone().unwrap_or_default();
        let text = p.text.clone().unwrap_or_default();
        if url.is_empty() || (title.is_empty() && text.is_empty()) {
            continue;
        }
        let slug = profile_slug(p.author_profile_path.as_deref().or(p.author_profile_url.as_deref()));
        out.push(json!({
            "author": p.author_name.clone().unwrap_or_else(|| slug.clone()),
            "username": slug,
            "title": title,
            "url": url,
            "text": text,
            "media": p.media_urls,
            "timestamp": age_to_timestamp(p.age.as_deref()),
        }));
    }
    if out.is_empty() {
        return Err("linkedin home feed contained no article posts".to_owned());
    }
    Ok(json!({ "posts": out }))
}

/// Messaging inbox (`SyncConversations`). The response already has the
/// `data.messengerConversationsBySyncToken.elements` shape our parser expects.
pub fn messages(cookies: &str) -> Result<Value, String> {
    let c = client(cookies)?;
    let mailbox_urn = c
        .own_profile_urn()
        .map_err(|e| format!("own profile urn: {e}"))?;
    c.sync_conversations(&mailbox_urn, "0")
        .map_err(|e| format!("sync conversations: {e}"))
}

/// Resolve a profile (by public identifier / vanity slug or member identity)
/// and normalise the fields `extract_profile` reads.
pub fn profile(cookies: &str, username: &str) -> Result<Value, String> {
    let c = client(cookies)?;
    let body = c
        .profile_with_entities(username)
        .map_err(|e| format!("profile lookup: {e}"))?;
    let element = body
        .pointer("/data/identityDashProfilesByMemberIdentity/elements/0")
        .or_else(|| {
            body.get("included")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
        })
        .ok_or_else(|| "profile lookup returned no profile".to_owned())?;
    let urn = element
        .get("entityUrn")
        .and_then(Value::as_str)
        .unwrap_or("");
    let public_identifier = element
        .get("publicIdentifier")
        .and_then(Value::as_str)
        .unwrap_or(username);
    if urn.is_empty() && public_identifier.is_empty() {
        return Err("profile lookup returned an empty profile".to_owned());
    }
    Ok(json!({
        "data": {
            "user": {
                "urn": urn,
                "publicIdentifier": public_identifier,
                "followers": { "elements": [] },
                "following": { "elements": [] },
            }
        }
    }))
}

/// `/mob/sso/you` session check used before treating stored cookies as valid.
pub fn validate(cookies: &str) -> Result<(), String> {
    let c = client(cookies)?;
    match c.validate_session() {
        Ok(true) => Ok(()),
        Ok(false) => Err("linkedin session is not valid".to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_age_maps_to_a_past_timestamp() {
        let now = chrono::Utc::now().timestamp() as u64;
        let six_hours = age_to_timestamp(Some("6h"));
        assert!(six_hours <= now);
        assert!(now - six_hours >= 6 * 3600 - 2);
        assert!(now - six_hours <= 6 * 3600 + 2);
        let two_months = age_to_timestamp(Some("2mo"));
        assert!(now - two_months >= 2 * 30 * 86_400 - 2);
        assert_eq!(age_to_timestamp(Some("now")), now);
        assert_eq!(age_to_timestamp(None), now);
    }

    #[test]
    fn profile_slug_extracts_vanity_from_paths() {
        assert_eq!(profile_slug(Some("/in/jane-doe/")), "jane-doe");
        assert_eq!(profile_slug(Some("https://www.linkedin.com/in/jane-doe")), "jane-doe");
        assert_eq!(profile_slug(Some("jane-doe")), "jane-doe");
        assert_eq!(profile_slug(None), "");
    }

    #[test]
    fn post_mapping_preserves_media_article_and_author() {
        let p = FreepinPost {
            activity_urn: "urn:li:activity:123".into(),
            activity_id: "123".into(),
            share_urn: None,
            author_name: Some("Jane Doe".into()),
            author_headline: None,
            author_profile_path: Some("/in/jane-doe".into()),
            author_profile_url: None,
            author_photo_url: None,
            post_url: Some("https://www.linkedin.com/feed/update/urn:li:activity:123".into()),
            text: None,
            article_title: Some("Example article".into()),
            article_url: Some("https://www.linkedin.com/pulse/example".into()),
            media_urls: vec!["https://media.licdn.com/dms/image/x.jpg".into()],
            age: Some("2h".into()),
            edited: false,
            visibility: None,
            reaction_counts: Default::default(),
            reaction_total: 0,
            comment_count: 0,
            repost_count: 0,
            highlighted_reactor_name: None,
            is_repost: false,
            is_sponsored: false,
            update_state: None,
            commenting_disabled: None,
            is_viewer_content_owner: None,
            component_types: vec!["feed-full-update".into()],
        };
        let v = map_post(&p).expect("post");
        assert_eq!(v["id"], "123");
        assert_eq!(v["author"], "Jane Doe");
        assert_eq!(v["username"], "jane-doe");
        assert!(v["text"].as_str().unwrap().contains("Example article"));
        assert_eq!(v["is_video"], false);
    }
}
