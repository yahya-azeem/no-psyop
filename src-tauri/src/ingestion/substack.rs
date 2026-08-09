use crate::types::{Platform, Post};

/// File the session-webview Substack "following" scrape envelope lands in
/// (`<platform>_<kind>_scrape.json` on the media server).
pub const FOLLOWING_ENVELOPE: &str = "substack_following_scrape.json";

/// File where discovered publication handles are persisted so later syncs
/// don't need the session window to be open again.
pub const SOURCES_FILE: &str = "substack_sources.json";

pub(crate) fn sources_path(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join(SOURCES_FILE)
}

/// Read the persisted publication handles (list of `https://<handle>.substack.com`).
pub fn sources_vec(data_dir: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(sources_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

/// Extract the followed publication handles from a `substack_following_scrape.json`
/// envelope. Each `items[]` row carries `id` = the publication's base URL.
pub fn follows_from_envelope(data_dir: &std::path::Path) -> Vec<String> {
    let path = data_dir.join(FOLLOWING_ENVELOPE);
    let Ok(contents) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(envelope) = serde_json::from_str::<serde_json::Value>(&contents) else {
        return Vec::new();
    };
    let mut handles: Vec<String> = Vec::new();
    if let Some(items) = envelope.get("items").and_then(|i| i.as_array()) {
        for item in items {
            let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
            // Normalize `https://<handle>.substack.com/...` to the base URL.
            if let Some(handle) = handle_from_url(id) {
                let url = format!("https://{}.substack.com", handle);
                if !handles.iter().any(|h| h == &url) {
                    handles.push(url);
                }
            }
        }
    }
    handles
}

fn handle_from_url(url: &str) -> Option<String> {
    let host = url::Url::parse(url).ok()?.host_str()?.to_string();
    let handle = host.strip_suffix(".substack.com")?;
    if handle.is_empty() || !handle.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    Some(handle.to_string())
}

/// Persist the followed publication base URLs, merging with anything already
/// stored (so previously-discovered sources survive a lighter scrape).
pub fn save_sources(data_dir: &std::path::Path, handles: &[String]) -> usize {
    let mut all = sources_vec(data_dir);
    for h in handles {
        if !h.is_empty() && !all.iter().any(|x| x == h) {
            all.push(h.clone());
        }
    }
    if let Ok(s) = serde_json::to_string(&all) {
        let _ = std::fs::create_dir_all(data_dir);
        let _ = std::fs::write(sources_path(data_dir), s);
    }
    all.len()
}

/// Accept fresh following-scrape results, persist the new handles, and return
/// the stored feed URLs.
pub fn merge_following(data_dir: &std::path::Path) -> Vec<String> {
    let fresh = follows_from_envelope(data_dir);
    save_sources(data_dir, &fresh);
    sources_vec(data_dir)
}

/// Fetch every subscribed publication's RSS feed and tag the posts so the UI
/// can show a "Substack" source badge. Each publication is fetched separately
/// so every post carries `author_id = "substack:<handle>"`; posts stay under
/// the unified articles platform (`Platform::Rss`).
pub async fn fetch_articles(feeds: &[String]) -> Vec<Post> {
    let mut tagged = Vec::new();
    for feed in feeds {
        let handle = handle_from_url(feed).unwrap_or_default();
        let mut posts = super::rss::fetch_all(&[feed.clone()]).await;
        tag_posts(&mut posts, &handle);
        tagged.append(&mut posts);
    }
    tagged
}

/// Tag parsed feed posts so the UI can show a "Substack" source badge.
fn tag_posts(posts: &mut [Post], handle: &str) {
    for p in posts {
        p.author_id = format!("substack:{}", handle);
        p.platform = Platform::Rss;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_from_url_accepts_blog_and_rejects_foreign() {
        assert_eq!(
            handle_from_url("https://example.substack.com").as_deref(),
            Some("example")
        );
        assert_eq!(
            handle_from_url("https://news.ycombinator.com/x").as_deref(),
            None
        );
        assert_eq!(handle_from_url("not a url").as_deref(), None);
        assert_eq!(handle_from_url("").as_deref(), None);
    }

    #[test]
    fn follows_from_envelope_extracts_and_dedupes_handles() {
        let dir = std::env::temp_dir().join(format!("substack_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let env = serde_json::json!({
            "platform": "Substack",
            "kind": "following",
            "items": [
                { "id": "https://alpha.substack.com", "text": "Alpha" },
                { "id": "https://beta.substack.com/p/xyz", "text": "Beta" },
                { "id": "https://alpha.substack.com", "text": "Alpha dup" },
                { "id": "https://other.site/x", "text": "skipped" }
            ]
        });
        std::fs::write(dir.join(FOLLOWING_ENVELOPE), serde_json::to_string(&env).unwrap()).unwrap();

        let handles = follows_from_envelope(&dir);
        assert_eq!(
            handles,
            vec![
                "https://alpha.substack.com".to_string(),
                "https://beta.substack.com".to_string()
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_sources_merges_with_existing() {
        let dir = std::env::temp_dir().join(format!("substack_test2_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            sources_path(&dir),
            r#"["https://old.substack.com"]"#,
        )
        .unwrap();
        let n = save_sources(&dir, &["https://new.substack.com".to_string(), "https://old.substack.com".to_string()]);
        assert_eq!(n, 2);
        assert_eq!(
            sources_vec(&dir),
            vec![
                "https://old.substack.com".to_string(),
                "https://new.substack.com".to_string()
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn fetch_articles_handles_empty_list() {
        assert!(fetch_articles(&[]).await.is_empty());
    }

    #[test]
    fn tag_posts_sets_substack_prefix_and_rss_platform() {
        let p = super::super::rss::parse(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><title>Pub</title><link>https://pub.substack.com</link>
<item><title>Hello</title><link>https://pub.substack.com/p/1</link>
<guid>https://pub.substack.com/p/1</guid></item></channel></rss>"#
                .as_bytes(),
        )
        .expect("parses");
        let mut posts = p;
        tag_posts(&mut posts, "pub");
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].author_id, "substack:pub");
        assert_eq!(posts[0].platform, Platform::Rss);
    }
}