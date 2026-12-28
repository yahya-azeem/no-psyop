//! `freepin-api` — bare-bones request builders plus a direct HTTPS transport
//! for the freepin API captured in the handoff artifacts.
//!
//! Every query produces a [`http::RequestSpec`] that can be inspected,
//! serialized, or sent through a [`transport::Transport`]. Two transports are
//! built in:
//!
//! * [`transport::DryRunTransport`] — never performs I/O.
//! * [`transport::DirectTransport`] — real direct HTTPS (HTTP/1.1, public TLS
//!   roots, no proxy) to the configured service host.
//!
//! Brand tokens are represented in the normalized `freepin` form used by the
//! handoff. A local [`wire::WireProfile`] (`~/.config/freepin-api/wire.json`,
//! mode 600) can supply literal wire values for the live service; source files
//! keep only normalized defaults.

pub mod api;
pub mod auth;
pub mod catalog;
pub mod client;
pub mod gql;
pub mod http;
pub mod protobuf;
pub mod sdui;
pub mod sdui_decode;
pub mod transport;
pub mod wire;

pub use api::Api;
pub use auth::{ClientMetadata, SecretString, Session};
pub use client::{ClientError, LiveClient};
pub use gql::{GqlValue, Operation};
pub use http::{BodyKind, Method, RequestSpec};
pub use sdui_decode::{Post, ProfilePosts};
pub use transport::{DirectTransport, DryRunTransport, Response, Transport, TransportError};
pub use wire::WireProfile;
