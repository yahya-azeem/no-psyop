# freepin-api — Rust request builders + direct HTTPS retrieval

Bare-bones Rust framework for the **freepin** API observed in the handoff
captures. Every operation is a `RequestSpec { method, url, headers, body,
body_kind }` that can be inspected offline or sent directly over HTTPS.

- **`DryRunTransport`** — no I/O; `send` always returns `NetworkDisabled`.
- **`DirectTransport`** — real direct HTTPS (HTTP/1.1, public WebPKI roots,
  normal TLS certificate validation, no proxy). Environment proxy variables are
  explicitly ignored (`.proxy(None)`).
- **`LiveClient`** — combines the request builders, direct transport and JSON
  negotiation to retrieve and decode real app data: viewer profile, settings,
  premium/notifications, connections, contacts, config, profile posts, and home
  feed posts. Also supports refreshing auth cookies from the app's cookie jar
  and building/completing login flows.
- No local proxy or custom CA is used any more; the midstream proxy is removed.
- **`sdui_decode`** — decodes the SDUI JSON envelope + protobuf component tree
  into detailed `Post` records, and applies reaction/comment/repost counts from
  the SDUI `states` map.
- `Debug` and `dry_run()` redact `cookie`, `csrf-token` and `authorization`.
- Brand tokens in source/tests use the normalized `freepin` spelling. Literal
  wire values live in an owner-local, mode-600 wire profile
  (`~/.config/freepin-api/wire.json`), loaded by `Api::live(session)`.

## Verify offline

```sh
cd ~/freepin-api-rs
cargo test --offline        # 37 tests, no network calls
cargo clippy --offline --all-targets -- -D warnings
cargo fmt --check
```

Print the request plan without sending anything:

```sh
cargo run --offline --example profile_posts_dry_run -- <vanity_name>
```

## Live usage

```rust
use freepin_api::{LiveClient, Session};

let session = Session::new(cookie_value, Some(csrf_token));
let client = LiveClient::connect(session)?;          // direct HTTPS + wire profile host

let me = client.voyager_me()?;                       // serde_json::Value
let settings = client.my_settings()?;                // graphql JSON
let cards = {
    let urn = client.own_profile_urn()?;
    client.profile_tab_initial_cards(&urn)?
};
let posts = client.profile_posts_for_self()?;        // Vec<Post>, fully decoded
let feed = client.home_feed()?;                      // Vec<Post>
println!("{} posts, {} feed items", posts.posts.len(), feed.len());
```

`DirectTransport::new(Duration)` overrides the default 30-second timeout; it uses
normal public TLS roots and no proxy. `LiveClient::connect(session)` calls
`Api::live(session)`, which loads `~/.config/freepin-api/wire.json` (including
`base_url`), so requests go directly to the configured host. The crate does not
persist cookies or tokens; pass your own `Session`.

### Examples

```sh
export FREEPIN_COOKIE='...'   # properly joined Cookie header from your own session
export FREEPIN_CSRF='...'     # csrf-token header (optional for public/sso endpoints)
cargo run --offline --example live_probe          # probes all retrieval methods
cargo run --offline --example profile_posts_json  # pretty-prints posts as JSON
cargo run --offline --example query_all_json      # all read-only results as one JSON report
```

`profile_posts_json` prints the full `ProfilePosts` JSON:
`screen_id`, `screen_url`, `title`, and `posts[]`.

### Live verification results

All probes below succeeded directly over HTTPS (no proxy, HTTP/1.1, public TLS
roots) with a fresh app session:

- Public JSON: `/apfc/config` (base64 payload decoded), `/globalalerts/v1/alerts`,
  `/realtime/realtimeFrontendTimestamp`.
- Viewer/profile/config: `/mob/sso/you`, `/voyager/api/voyagerMe`,
  `/voyager/api/voyagerConfiguration`, `DashMirrorProfileByMe`,
  `MySettings`, `IdentityPrivacySettings`, `GetMessagingSettings`,
  `NotificationsDashBadgingItemCountsAll`, `DashPremiumSuperLikeStatus`,
  `GetIdentityModuleByModuleType`, `GetRecipientSuggestionsBySelectedRecipients`,
  `OrganizationCompaniesByViewerPermissions`, `PremiumFeatureAccessByFeatureAccessTypes`,
  `PremiumCancelFlowWinbackByUpsell`, `PremiumUpsellSlotContentBySlotType`,
  `PremiumUpsellSlotContentBySlotUrns`, `ProfileTabInitialCards`,
  `ProfileTabDeferredCards`, `ProfileWithEntitiesByMemberIdentity`.
- Voyager REST JSON: contacts email lookup, launchpad views, lego page contents,
  feed package recommendations, relationships connections, premium feature
  access, chameleon config, identity profile.
- Profile posts SDUI: **7 posts decoded** (all with author, headline,
  profile URL, photo, permalink, age, edited flag, reaction breakdown, and
  comment/repost counts; 6 with commentary text and 1 article-only post; 5 with
  media URLs; 2 with article title + external URL).
- Home feed SDUI: 2 initial posts decoded with the same `Post` model.
- Session refresh: `examples/refresh_session.rs` parsed a fresh Apple
  `Cookies.binarycookies` jar, replaced the session, validated it via
  `/mob/sso/you`, and fetched `/voyager/api/voyagerMe` successfully.

Note: the captured 00:12 session was expired when tested; the verification used
a fresh session from the running app, and the temporary cookie copy was deleted
afterwards.

## Parsable JSON output (QA report)

`examples/query_all_json.rs` queries every read-only method on `LiveClient` and
writes **one pretty-printed JSON document to stdout** (no log lines, no mixed
text; stderr is empty on success). Errors and dependency skips are structured
entries rather than text, and the process exits non-zero if any entry fails.

```sh
FREEPIN_COOKIE_JAR=/tmp/cookies.bin cargo run --offline --example query_all_json > report.json
# or: FREEPIN_COOKIE='li_at=...; JSESSIONID=...' FREEPIN_CSRF='...' cargo run ...
```

Envelope (stable key order via `BTreeMap`):

```json
{
  "schema_version": 1,
  "summary": { "total": 36, "ok": 36, "failed": 0 },
  "results": {
    "profile_posts": {
      "ok": true,
      "data": {
        "screen_id": "...",
        "screen_url": "...",
        "title": "...",
        "posts": [ { "activity_urn": "...", "text": "...", "...": "..." } ]
      }
    },
    "home_feed": { "ok": true, "data": { "posts": [ "..." ] } },
    "my_settings": { "ok": true, "data": { "data": { "..." : "..." } } }
  }
}
```

- Success entry: `{ "ok": true, "data": <native JSON or decoded model> }`.
- Failure entry: `{ "ok": false, "error": { "kind": "...", "status": 403, "message": "..." } }`
  (`kind` is `config`, `transport`, `http_status`, `json`, `decode`, `auth`,
  `serialize`, or `dependency` for a query skipped because its prerequisite
  lookup failed).
- Every result data value is an object, array, string, number or boolean that
  survives `json.dumps(..., allow_nan=False)`; `ProfilePosts` and `Post` use
  fixed field sets, with optional fields serialized as `null` and collections as
  `[]`/`{}`. `home_feed` is wrapped as `{"posts": [...]}` for a uniform object
  shape.
- Live QA run (direct HTTPS, no proxy): **36/36 entries ok, 0 failed**, stdout
  parsed cleanly, all 7 profile posts and 2 home-feed posts shared consistent
  field sets/types. Post/profile permalinks normalize against the configured
  direct `base_url`. A missing-auth invocation emits a JSON setup error
  (`{"schema_version":1,"error":{"kind":"setup","message":"..."}}`) and exits 2.

## Auth refresh and login

The captured app session is cookie-based: `li_at` authenticates the account,
`JSESSIONID` (unquoted) supplies the `csrf-token` header, and both ride in the
`Cookie` header. There is no separate bearer refresh token in the captured API
responses. Two refresh paths are implemented:

### 1. Refresh cookies from the app cookie jar (live-verified)

Pull the app's current `Cookies.binarycookies` and let the crate rebuild the
session (the Apple binarycookies parser filters to unexpired root-path cookies,
deduplicates names, and derives `csrf-token` from `JSESSIONID`):

```rust
use freepin_api::{LiveClient, Session};

// Option A: one-shot refresh
let client = LiveClient::connect_with_cookie_jar("/tmp/cookies.bin")?;

// Option B: refresh an existing client in place
let mut client = LiveClient::connect(Session::anonymous())?;
client.refresh_session_from_cookie_jar("/tmp/cookies.bin")?;
let valid = client.validate_session()?; // /mob/sso/you
```

Live example:

```sh
lcctl get '/Documents/Data/Application/<uuid>/Library/Cookies/Cookies.binarycookies' /tmp/cookies.bin
FREEPIN_COOKIE_JAR=/tmp/cookies.bin cargo run --offline --example refresh_session
```

`Session::from_binarycookies`, `Session::from_binarycookies_file`,
`Session::from_set_cookie_headers`, and `Session::from_cookie_header` are also
available for callers managing their own cookies.

### 2. Login form requests (schemas derived from app binary)

The captured network logs contained only the login URLs
(`/checkpoint/pk/initiateLogin` and `/uas/authenticate`), not their bodies. The
form templates below were recovered from the local app binary's auth library
and are exposed as request builders and client helpers:

| Flow | Builder | Form / query |
|---|---|---|
| Email/password | `Api::uas_login_password` / `LiveClient::login_with_password` | `POST /uas/authenticate`: `session_key`, `session_password`, `session_redirect`, optional `loginFlow` |
| Google ID token | `Api::uas_login_google_id_token` / `LiveClient::login_with_google_id_token` | `session_key`, `googleIdToken`, `session_redirect` |
| Mid-token + password | `Api::uas_login_mid_token` / `LiveClient::login_with_mid_token` | `session_midToken`, `session_password`, `session_redirect` |
| Apple credentials | `Api::uas_login_apple` / `LiveClient::login_with_apple` | `session_redirect`, `appleIdToken`, `appleAuthCode`, optional `session_key`/`session_password` |
| Token exchange | `Api::checkpoint_login_token_exchange` + `Api::checkpoint_login_token_upgrade` / `LiveClient::login_with_token_exchange` | `GET /checkpoint/login/tokenExchange/loginToken?...`, then `POST /checkpoint/login/tokenExchange/upgrade` with `applicationToken` + `loginToken` |
| Legacy form | `Api::checkpoint_lg_login` | `POST /checkpoint/lg/login` with `session_key`/`session_password`/`session_redirect` |
| Logout | `Api::uas_direct_logout` / `LiveClient::logout_direct` | `POST /uas/directLogout`: `logout_reason` |

`LiveClient::complete_login` captures `Set-Cookie` headers from the login
response, builds a new `Session`, and verifies it via `/mob/sso/you`. Request
builders are unit-tested offline. **Credential login was not exercised live**
because no password, Apple token, or Google ID token is stored in this workspace;
dummy credential probes to the login endpoint returned HTTP 403. The Google
OAuth token acquisition step (`oauth2.googleapis.com/token`) happens upstream in
the app's Google sign-in SDK and is outside this crate's API builders.

## `Post` model (fully detailed profile/feed posts)

`profile_posts()` returns `ProfilePosts { screen_id, screen_url, title, posts }`.
Each `Post` has:

- `activity_urn`, `activity_id`, `share_urn`
- `author_name`, `author_headline`, `author_profile_path`, `author_profile_url`,
  `author_photo_url`
- `post_url`, `text`
- `article_title`, `article_url`, `media_urls`
- `age`, `edited`, `visibility`
- `reaction_counts` (per reaction type), `reaction_total`, `comment_count`,
  `repost_count`, `highlighted_reactor_name`
- `is_repost`, `is_sponsored`, `update_state`, `commenting_disabled`,
  `is_viewer_content_owner`, `component_types`

The captured UI payload has a relative age label (`1mo`, `6mo`, ...) and an
`Edited` marker rather than an absolute timestamp; those are exposed as `age`
and `edited`. Counts come from the SDUI `states` array keyed by activity URN.
Media and article URLs are extracted from nested component payload bytes;
`post_url` and `author_profile_url` are normalized to the configured base host.

## Retrieving posts in the logged-in profile

There is no direct REST/GraphQL "profile posts" query in the captures. Profile
posts are delivered inside **SDUI** responses. `ProfileTabInitialCards` /
`DeferredCards` return profile cards (including featured post cards), not the
full posts feed.

`profile_posts()` builds and sends:

- `POST /sdui/flagship/screenApi/getScreen?sduiid=com.freepin.sdui.flagshipnav.profile.ProfileRecentActivityAll`
- `x-li-entity-urn: urn:li:sduiScreen:...ProfileRecentActivityAll`
- `x-li-page-instance: urn:li:page:p_flagship3_profile_creator_profile_all_content_view;<opaque>`
- `proto.sdui.ScreenRequest` body with page context current
  `p_flagship3_profile_creator_profile_all_content_view`, previous
  `p_flagship3_profile_view_base`, and arg `vanityName=<own vanity>`
- `Accept: application/json` (JSON negotiation), yielding a JSON SDUI envelope
  whose `compactData.payload` is base64 protobuf; the decoder base64-decodes and
  walks that payload for `feed-full-update` components.

Other request builders remain available for the main profile screen,
`profileCardsActivity` component, `loadMainProfileActivityPosts` action, and
`ActivityDetail` pager (`Api::profile_posts_plan`). The pager request is built
when a cursor is supplied; the captured pager response did not prove further
pages.

## Wire profile (`~/.config/freepin-api/wire.json`)

The live service expects literal wire values in content types, SDUI names,
decoration ids and app metadata even though the handoff normalizes them to
`freepin`. `WireProfile` keeps source/tests normalized and allows an
owner-local JSON override (mode 600, never committed):

```json
{
  "base_url": "https://www.<literal>.com",
  "namespace": "com.<literal>",
  "voyager_accept_pb": "application/vnd.<literal>.deduped+x-protobuf",
  "voyager_accept_gql": "application/vnd.<literal>.deduped+x-protobuf+2.0+gql",
  "sdui_descriptor_url": "https://www.<literal>.com/sdui/flagship/dev/main.desc",
  "app_bundle_id": "com.<literal>.app",
  "x_li_track_app_id": "com.<literal>.app"
}
```

`base_url` selects the direct HTTPS host used for every request (and for
normalizing decoded post/profile permalinks). `WireProfile::resolve_name()`
swaps the `com.freepin` prefix for the configured namespace in SDUI names,
decoration ids and screen-instance keys. When `json_negotiation` is enabled,
`Accept` becomes `application/json` for GraphQL, Voyager REST and SDUI, while
literal entity/content-type wire values still come from this profile.

## Modules

| Module | Contents |
|---|---|
| `http` | `Method`, `RequestSpec`, query percent-encoding (preserving Rest.li GQL punctuation), redacted debug/dry-run |
| `auth` | `Session` cookie/CSRF headers, `ClientMetadata` -> `x-li-track` JSON, `SecretString` |
| `gql` | Rest.li GQL variable encoder (`(k:v,...)` / `List(...)`, value token escaping) and all 17 GraphQL operations |
| `protobuf` | Minimal protobuf wire encoder/decoder |
| `sdui` | `SduiClientHeader`, page context, arg maps, and `proto.sdui.*Request` encoders |
| `sdui_decode` | JSON SDUI envelope decoding, base64 payload extraction, protobuf component-tree walking, `Post`/`ProfilePosts` models, state/count application |
| `api` | High-level request factory: GraphQL, Voyager REST, actions, SDUI, telemetry/realtime, `profile_posts_plan`, JSON negotiation |
| `client` | `LiveClient` retrieval API and decoded post/feed/profile helpers |
| `transport` | `Transport`, `DryRunTransport`, `DirectTransport` |
| `wire` | `WireProfile` normalized defaults + local literal wire override |
| `catalog` | Static inventory of captured endpoints and query keys |

## Caveats

- The SDUI/posts decoder is behavior-derived from captured payloads, not from
  an official protobuf schema; unusual post components not in the capture may
  omit optional fields.
- Counts/reaction maps come from the SDUI `states` map; some reaction types are
  present with zero values.
- `home_feed()` decodes the initial home screen response; feed pagination via
  pager requests is not covered by the live probe.
- Cookie/CSRF values, page-instance/page-forest/trace tokens are caller-supplied
  and not committed. Brand-bearing values are normalized in source; the local
  wire profile supplies the literal `base_url` and wire values for direct live
  calls on this machine.
