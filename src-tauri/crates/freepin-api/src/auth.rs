//! Session credentials and client metadata headers.
//!
//! No captured credential is embedded in this crate. The caller supplies a live
//! cookie/CSRF token from its own authorized session; `Debug` implementations
//! always redact them.

use std::fmt;

/// A string whose value is hidden from `Debug` formatting.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

impl From<String> for SecretString {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for SecretString {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// Authenticated session material for `www.freepin.com`.
#[derive(Clone, Debug)]
pub struct Session {
    pub cookie: SecretString,
    /// CSRF token header; `None` models the 12 JSON `/li/track` calls that
    /// omitted it.
    pub csrf_token: Option<SecretString>,
    pub lang: String,
    pub user_agent: String,
}

impl Session {
    /// Build a session with the captured app's default language and user-agent
    /// shape. `cookie` and `csrf_token` must come from the caller's own session.
    pub fn new(
        cookie: impl Into<SecretString>,
        csrf_token: Option<impl Into<SecretString>>,
    ) -> Self {
        Self {
            cookie: cookie.into(),
            csrf_token: csrf_token.map(Into::into),
            lang: "en-US".to_owned(),
            user_agent: "freepin/9.32.6682 CFNetwork/3860.500.112 Darwin/25.4.0".to_owned(),
        }
    }

    pub fn with_lang(mut self, lang: impl Into<String>) -> Self {
        self.lang = lang.into();
        self
    }

    pub fn with_user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = user_agent.into();
        self
    }

    /// Common headers attached to every authenticated `www` request.
    pub fn headers(&self) -> Vec<(String, String)> {
        let mut headers = vec![
            ("x-li-lang".to_owned(), self.lang.clone()),
            ("accept-language".to_owned(), "en-US,en;q=0.9".to_owned()),
            ("user-agent".to_owned(), self.user_agent.clone()),
        ];
        if !self.cookie.expose().is_empty() {
            headers.push(("cookie".to_owned(), self.cookie.expose().to_owned()));
        }
        if let Some(csrf) = &self.csrf_token {
            headers.push(("csrf-token".to_owned(), csrf.expose().to_owned()));
        }
        headers
    }

    /// Placeholder session for unauthenticated bootstrap flows (e.g. login).
    pub fn anonymous() -> Self {
        Self {
            cookie: SecretString::new(""),
            csrf_token: None,
            lang: "en-US".to_owned(),
            user_agent: "freepin/9.32.6682 CFNetwork/3860.500.112 Darwin/25.4.0".to_owned(),
        }
    }

    /// Build a session from a raw Cookie header and optional csrf-token.
    /// If `csrf_token` is omitted, derive it from a quoted/unquoted JSESSIONID.
    pub fn from_cookie_header(
        cookie_header: impl Into<String>,
        csrf_token: Option<String>,
    ) -> Self {
        let cookie_header = cookie_header.into();
        let csrf = csrf_token.or_else(|| csrf_from_cookie_header(&cookie_header));
        Self::new(cookie_header, csrf)
    }

    /// Parse Apple `Cookies.binarycookies` bytes and build a session from all
    /// unexpired root-path cookies (deduplicated by name).
    pub fn from_binarycookies(bytes: &[u8]) -> Result<Self, String> {
        let pairs = parse_binarycookies(bytes)?;
        let mut names = Vec::new();
        let mut parts = Vec::new();
        for (name, value, path, _domain) in pairs {
            if path != "/" {
                continue;
            }
            if names.iter().any(|n| n == &name) {
                continue;
            }
            names.push(name.clone());
            parts.push(format!("{name}={value}"));
        }
        if parts.is_empty() {
            return Err("no cookies found in binarycookies data".to_owned());
        }
        let header = parts.join("; ");
        Ok(Self::from_cookie_header(header, None))
    }

    pub fn from_binarycookies_file(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let bytes = std::fs::read(path.as_ref())
            .map_err(|e| format!("read cookie jar {}: {e}", path.as_ref().display()))?;
        Self::from_binarycookies(&bytes)
    }

    /// Build a session from HTTP `set-cookie` response headers (e.g. login response).
    pub fn from_set_cookie_headers(headers: &[(String, String)]) -> Result<Self, String> {
        let mut names = Vec::new();
        let mut parts = Vec::new();
        for (name, value) in headers {
            if !name.eq_ignore_ascii_case("set-cookie") {
                continue;
            }
            let first = value.split(';').next().unwrap_or("").trim();
            let Some((cookie_name, cookie_value)) = first.split_once('=') else {
                continue;
            };
            let cookie_name = cookie_name.trim();
            if cookie_name.is_empty() || names.iter().any(|n| n == cookie_name) {
                continue;
            }
            names.push(cookie_name.to_owned());
            parts.push(format!("{cookie_name}={}", cookie_value.trim()));
        }
        if parts.is_empty() {
            return Err("no set-cookie headers found".to_owned());
        }
        Ok(Self::from_cookie_header(parts.join("; "), None))
    }
}

fn csrf_from_cookie_header(cookie_header: &str) -> Option<String> {
    for part in cookie_header.split(';') {
        let part = part.trim();
        let Some((name, value)) = part.split_once('=') else {
            continue;
        };
        if name.trim() == "JSESSIONID" {
            let token = value.trim().trim_matches('"');
            if !token.is_empty() {
                return Some(token.to_owned());
            }
        }
    }
    None
}

/// Parse Apple binarycookies format. Returns (name, value, path, domain) for
/// unexpired cookies, preserving file order.
fn parse_binarycookies(bytes: &[u8]) -> Result<Vec<(String, String, String, String)>, String> {
    if bytes.len() < 8 || &bytes[..4] != b"cook" {
        return Err("not a binarycookies file".to_owned());
    }
    let num_pages = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let mut pos = 8usize;
    if pos + num_pages * 4 > bytes.len() {
        return Err("truncated binarycookies page table".to_owned());
    }
    let mut page_sizes = Vec::with_capacity(num_pages);
    for _ in 0..num_pages {
        let size = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        pos += 4;
        page_sizes.push(size);
    }
    let mut cookies = Vec::new();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    for size in page_sizes {
        if pos + size > bytes.len() || size < 8 {
            return Err("truncated binarycookies page".to_owned());
        }
        let page = &bytes[pos..pos + size];
        pos += size;
        let count = u32::from_le_bytes([page[4], page[5], page[6], page[7]]) as usize;
        if 8 + count * 4 > page.len() {
            return Err("truncated binarycookies offsets".to_owned());
        }
        for j in 0..count {
            let off_pos = 8 + j * 4;
            let rec_off = u32::from_le_bytes([
                page[off_pos],
                page[off_pos + 1],
                page[off_pos + 2],
                page[off_pos + 3],
            ]) as usize;
            if rec_off + 32 > page.len() {
                return Err("truncated binarycookies record".to_owned());
            }
            let rec = &page[rec_off..];
            let u32_at = |offset: usize| -> usize {
                u32::from_le_bytes([
                    rec[offset],
                    rec[offset + 1],
                    rec[offset + 2],
                    rec[offset + 3],
                ]) as usize
            };
            let cstr = |offset: usize| -> Result<String, String> {
                if offset >= rec.len() {
                    return Err("binarycookies string offset out of bounds".to_owned());
                }
                let end = rec[offset..]
                    .iter()
                    .position(|&b| b == 0)
                    .map(|p| offset + p)
                    .unwrap_or(rec.len());
                String::from_utf8(rec[offset..end].to_vec())
                    .map_err(|_| "binarycookies string is not utf8".to_owned())
            };
            let domain = cstr(u32_at(16))?;
            let name = cstr(u32_at(20))?;
            let path = cstr(u32_at(24))?;
            let value = cstr(u32_at(28))?;
            if rec.len() >= 48 {
                let expiry = f64::from_le_bytes([
                    rec[40], rec[41], rec[42], rec[43], rec[44], rec[45], rec[46], rec[47],
                ]);
                if expiry > 0.0 {
                    let unix = expiry + 978_307_200.0;
                    if unix < now {
                        continue;
                    }
                }
            }
            cookies.push((name, value, path, domain));
        }
    }
    Ok(cookies)
}

/// Device/client metadata serialized into the observed `x-li-track` JSON header.
#[derive(Clone, Debug)]
pub struct ClientMetadata {
    pub mp_version: String,
    pub os_name: String,
    pub client_version: String,
    pub timezone_offset: i64,
    pub os_version: String,
    pub display_height: i64,
    pub device_type: String,
    pub app_id: String,
    pub locale: String,
    pub display_width: i64,
    pub client_minor_version: String,
    pub display_density: String,
    pub language: String,
    pub device_id: String,
    pub timezone: String,
    pub model: String,
    pub carrier: String,
    pub mp_name: Option<String>,
}

impl Default for ClientMetadata {
    fn default() -> Self {
        // Shape and non-brand constants observed in the capture. Caller can
        // replace device_id/app_id/timezone values.
        Self {
            mp_version: "9.32.6682".to_owned(),
            os_name: "iOS".to_owned(),
            client_version: "9.32.6682".to_owned(),
            timezone_offset: -6,
            os_version: "26.4.2".to_owned(),
            display_height: 2796,
            device_type: "iphone".to_owned(),
            app_id: "com.freepin.app".to_owned(),
            locale: "en_US".to_owned(),
            display_width: 1290,
            client_minor_version: "".to_owned(),
            display_density: "".to_owned(),
            language: "en_US".to_owned(),
            device_id: "00000000-0000-0000-0000-000000000000".to_owned(),
            timezone: "America/Chicago".to_owned(),
            model: "iphone16_2".to_owned(),
            carrier: "--".to_owned(),
            mp_name: Some("voyager-ios".to_owned()),
        }
    }
}

impl ClientMetadata {
    /// Serialize the header value as compact JSON with the observed key order.
    pub fn x_li_track(&self) -> String {
        let mut fields = vec![
            ("mpVersion", self.mp_version.clone()),
            ("osName", self.os_name.clone()),
            ("clientVersion", self.client_version.clone()),
            ("timezoneOffset", self.timezone_offset.to_string()),
            ("osVersion", self.os_version.clone()),
            ("displayHeight", self.display_height.to_string()),
            ("deviceType", self.device_type.clone()),
            ("appId", self.app_id.clone()),
            ("locale", self.locale.clone()),
            ("displayWidth", self.display_width.to_string()),
            ("clientMinorVersion", self.client_minor_version.clone()),
            ("displayDensity", self.display_density.clone()),
            ("language", self.language.clone()),
            ("deviceId", self.device_id.clone()),
            ("timezone", self.timezone.clone()),
            ("model", self.model.clone()),
            ("carrier", self.carrier.clone()),
        ];
        if let Some(name) = &self.mp_name {
            fields.push(("mpName", name.clone()));
        }
        let body = fields
            .iter()
            .map(|(k, v)| format!("\"{}\":{}", json_escape(k), quote_json(v)))
            .collect::<Vec<_>>()
            .join(",");
        format!("{{{body}}}")
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn quote_json(s: &str) -> String {
    if s.parse::<i64>().is_ok() {
        s.to_owned()
    } else {
        format!("\"{}\"", json_escape(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_debug_hides_secrets_and_headers_include_them() {
        let s = Session::new("cookie-value", Some("csrf-value"));
        let dbg = format!("{s:?}");
        assert!(!dbg.contains("cookie-value"));
        assert!(!dbg.contains("csrf-value"));
        let headers = s.headers();
        assert!(headers.contains(&("cookie".into(), "cookie-value".into())));
        assert!(headers.contains(&("csrf-token".into(), "csrf-value".into())));
        let no_csrf = Session::new("cookie-value", None::<String>);
        assert!(!no_csrf.headers().iter().any(|(k, _)| k == "csrf-token"));
    }

    #[test]
    fn session_from_cookie_header_derives_csrf() {
        let s = Session::from_cookie_header("li_at=abc; JSESSIONID=\"ajax:12345\"", None);
        assert_eq!(s.cookie.expose(), "li_at=abc; JSESSIONID=\"ajax:12345\"");
        assert_eq!(s.csrf_token.as_ref().unwrap().expose(), "ajax:12345");
    }

    #[test]
    fn session_from_set_cookie_headers_captures_login_cookies() {
        let headers = vec![
            (
                "set-cookie".to_owned(),
                "li_at=token123; Path=/; Secure".to_owned(),
            ),
            (
                "set-cookie".to_owned(),
                "JSESSIONID=\"ajax:999\"; Path=/".to_owned(),
            ),
            ("content-type".to_owned(), "application/json".to_owned()),
        ];
        let s = Session::from_set_cookie_headers(&headers).unwrap();
        assert!(s.cookie.expose().contains("li_at=token123"));
        assert_eq!(s.csrf_token.as_ref().unwrap().expose(), "ajax:999");
    }

    #[test]
    fn parses_minimal_binarycookies() {
        // Build one page with two cookies: li_at=token, JSESSIONID="ajax:42"
        fn rec(domain: &str, name: &str, path: &str, value: &str) -> Vec<u8> {
            let head_len = 56usize;
            let mut b = vec![0u8; head_len];
            let mut add = |s: &str| -> u32 {
                let off = b.len() as u32;
                b.extend_from_slice(s.as_bytes());
                b.push(0);
                off
            };
            let d = add(domain);
            let n = add(name);
            let p = add(path);
            let v = add(value);
            let size = (b.len() as u32).to_le_bytes();
            b[0..4].copy_from_slice(&size);
            b[16..20].copy_from_slice(&d.to_le_bytes());
            b[20..24].copy_from_slice(&n.to_le_bytes());
            b[24..28].copy_from_slice(&p.to_le_bytes());
            b[28..32].copy_from_slice(&v.to_le_bytes());
            let expiry = (2_000_000_000.0f64 - 978_307_200.0).to_le_bytes();
            b[40..48].copy_from_slice(&expiry);
            b
        }
        let c1 = rec(".example.com", "li_at", "/", "token");
        let c2 = rec(".example.com", "JSESSIONID", "/", "\"ajax:42\"");
        let mut page = Vec::new();
        page.extend_from_slice(&[0, 0, 1, 0]); // page header
        page.extend_from_slice(&2u32.to_le_bytes()); // count
        let offsets_pos = page.len();
        page.extend_from_slice(&[0u8; 8]);
        let o1 = page.len() as u32;
        page.extend_from_slice(&c1);
        let o2 = page.len() as u32;
        page.extend_from_slice(&c2);
        page[offsets_pos..offsets_pos + 4].copy_from_slice(&o1.to_le_bytes());
        page[offsets_pos + 4..offsets_pos + 8].copy_from_slice(&o2.to_le_bytes());
        let mut file = Vec::new();
        file.extend_from_slice(b"cook");
        file.extend_from_slice(&1u32.to_be_bytes());
        file.extend_from_slice(&(page.len() as u32).to_be_bytes());
        file.extend_from_slice(&page);
        let s = Session::from_binarycookies(&file).unwrap();
        assert!(s.cookie.expose().contains("li_at=token"));
        assert_eq!(s.csrf_token.as_ref().unwrap().expose(), "ajax:42");
    }

    #[test]
    fn track_header_has_expected_keys() {
        let h = ClientMetadata::default().x_li_track();
        assert!(h.starts_with("{\"mpVersion\":\"9.32.6682\",\"osName\":\"iOS\""));
        assert!(h.contains("\"timezoneOffset\":-6"));
        assert!(h.contains("\"mpName\":\"voyager-ios\""));
    }
}
