//! HTTP request description and encoding helpers. No I/O lives here.

use std::fmt;

/// HTTP method used by the captured API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

impl Method {
    pub const fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
        }
    }
}

/// Broad description of a request body. The bytes themselves are always in
/// [`RequestSpec::body`]; this only helps dry-run renderers and tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind {
    Empty,
    Json,
    Protobuf,
    Protobuf2,
    Text,
    Binary,
}

/// A fully described HTTP request that has not been sent anywhere.
#[derive(Clone, PartialEq, Eq)]
pub struct RequestSpec {
    pub method: Method,
    pub url: String,
    /// Headers in wire order. Duplicate names are allowed.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub body_kind: BodyKind,
}

impl RequestSpec {
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: Vec::new(),
            body_kind: BodyKind::Empty,
        }
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Append a header only if the value is `Some`.
    pub fn optional_header(
        mut self,
        name: impl Into<String>,
        value: Option<impl Into<String>>,
    ) -> Self {
        if let Some(v) = value {
            self.headers.push((name.into(), v.into()));
        }
        self
    }

    pub fn headers(mut self, extra: impl IntoIterator<Item = (String, String)>) -> Self {
        self.headers.extend(extra);
        self
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>, kind: BodyKind) -> Self {
        self.body = body.into();
        self.body_kind = kind;
        self
    }

    /// Case-insensitive header lookup; returns the first matching value.
    pub fn get_header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn headers_named(&self, name: &str) -> impl Iterator<Item = &str> {
        self.headers
            .iter()
            .filter(move |(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// `path?query` portion of the URL (fragment-free).
    pub fn path_and_query(&self) -> &str {
        let after_scheme = self.url.find("://").map(|i| i + 3).unwrap_or(0);
        match self.url[after_scheme..].find('/') {
            Some(i) => &self.url[after_scheme + i..],
            None => "/",
        }
    }

    /// Human-readable dry-run rendering. Sensitive header values are masked and
    /// binary bodies are shown only by length.
    pub fn dry_run(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("{} {}\n", self.method.as_str(), self.url));
        for (k, v) in &self.headers {
            if is_sensitive_header(k) {
                out.push_str(&format!("{k}: <redacted>\n"));
            } else {
                out.push_str(&format!("{k}: {v}\n"));
            }
        }
        if !self.body.is_empty() {
            out.push_str(&format!(
                "\n<{} bytes, {:?}>\n",
                self.body.len(),
                self.body_kind
            ));
        }
        out
    }
}

impl fmt::Debug for RequestSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequestSpec")
            .field("method", &self.method)
            .field("url", &self.url)
            .field(
                "headers",
                &self
                    .headers
                    .iter()
                    .map(|(k, v)| {
                        if is_sensitive_header(k) {
                            (k.clone(), "<redacted>".to_owned())
                        } else {
                            (k.clone(), v.clone())
                        }
                    })
                    .collect::<Vec<_>>(),
            )
            .field("body_len", &self.body.len())
            .field("body_kind", &self.body_kind)
            .finish()
    }
}

pub fn is_sensitive_header(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "cookie"
        || n == "set-cookie"
        || n == "csrf-token"
        || n == "authorization"
        || n == "proxy-authorization"
}

/// RFC 3986 unreserved-character percent encoding (UTF-8 bytes).
/// Spaces become `%20`; characters such as `(`, `)`, `:`, `,`, `=` and `<` are
/// escaped, matching URL-encoded Rest.li GQL variables.
pub fn percent_encode(input: &str) -> String {
    encode_with(input, false)
}

/// Query component encoding used by `build_url`: preserves already percent-
/// encoded GQL value tokens (e.g. `urn%3Ali...`) while encoding other bytes.
fn encode_query_component(input: &str) -> String {
    encode_with(input, true)
}

fn encode_with(input: &str, preserve_percent: bool) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'~' | b'(' | b')' | b':' | b',')
            || (preserve_percent && b == b'%')
        {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// Encode a form body component (`application/x-www-form-urlencoded`).
pub fn form_encode_component(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// Encode an ordered list of form fields.
pub fn encode_form<'a, I>(pairs: I) -> String
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    pairs
        .into_iter()
        .map(|(k, v)| format!("{}={}", form_encode_component(k), form_encode_component(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Build the query string (without leading `?`) from already-unencoded pairs.
pub fn encode_query<'a, I>(pairs: I) -> String
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    pairs
        .into_iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                encode_query_component(k),
                encode_query_component(v)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// Build a URL from a base, path and optional query pairs.
pub fn build_url(base: &str, path: &str, query: &[(&str, String)]) -> String {
    let base = base.trim_end_matches('/');
    let path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let mut url = format!("{base}{path}");
    if !query.is_empty() {
        let q = encode_query(query.iter().map(|(k, v)| (*k, v.as_str())));
        if !q.is_empty() {
            url.push('?');
            url.push_str(&q);
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_matches_gql_examples() {
        // Rest.li GQL punctuation is sent literally in captured query strings.
        assert_eq!(percent_encode("(count:10)"), "(count:10)");
        assert_eq!(
            percent_encode("List(ORGANIZATION,GROUP)"),
            "List(ORGANIZATION,GROUP)"
        );
        assert_eq!(
            percent_encode("https://example.test/a b"),
            "https:%2F%2Fexample.test%2Fa%20b"
        );
    }

    #[test]
    fn form_encoding_escapes_spaces_and_reserved_chars() {
        assert_eq!(
            encode_form([
                ("session_key", "a b+c@example.com"),
                ("session_redirect", "/")
            ]),
            "session_key=a+b%2Bc%40example.com&session_redirect=%2F"
        );
    }

    #[test]
    fn debug_and_dry_run_mask_secrets() {
        let req = RequestSpec::new(Method::Get, "https://www.freepin.com/x")
            .header("cookie", "secret-cookie")
            .header("csrf-token", "secret-csrf")
            .header("accept", "application/json");
        let dbg = format!("{req:?}");
        assert!(!dbg.contains("secret-cookie"));
        assert!(!dbg.contains("secret-csrf"));
        let dry = req.dry_run();
        assert!(dry.contains("cookie: <redacted>"));
        assert!(dry.contains("csrf-token: <redacted>"));
        assert!(dry.contains("accept: application/json"));
    }
}
