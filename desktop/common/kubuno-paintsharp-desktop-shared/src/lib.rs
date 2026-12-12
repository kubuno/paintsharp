//! What every Kubuno Paintsharp desktop app shares to talk to the server.
//!
//! - [`wire`]: the REST transport. The apps never hold a password or a refresh token: [`wire::SyncWire`] borrows
//!   the bearer token from the Kubuno shell's token broker (`kubuno-desktop-sync`), and the routing logic is
//!   written against [`wire::Wire`] so a test double is a closure.
//! - [`kind`]: the seven document kinds (Layer, Apex, Vertex, Keyframe, Motion, PdfWriter, FontEditor), their
//!   names and the collection each one lives at.
//! - [`routes`]: the URLs of `paintsharp/server/src/main.rs` and `router/`, built and parsed by pure functions
//!   (the core nests the module under `/api/v1` and its proxy strips `/paintsharp`, so a server route
//!   `/layer-docs/:id` is reached at `/api/v1/paintsharp/layer-docs/<id>`).
//! - [`docs`]: [`docs::DocKind`], what ties a kind to its typed models (the cores of `common/<editor>-core`), and
//!   its seven implementations.
//! - [`library`]: [`library::Session`] (the account's connection) and [`library::Library`] (list, create, rename,
//!   trash, restore, delete, duplicate, open and save the documents of one kind).

pub mod docs;
pub mod kind;
pub mod library;
pub mod routes;
pub mod wire;

pub use docs::{ApexPageSaveRequest, ApexProjects, DocKind, DocRow, FontProjects, KeyframeAnimations, LayerDocs, MotionProjects, PdfDocs, PdfPageSaveRequest, VertexScenes};
pub use kind::Kind;
pub use library::{Created, Library, Session};
pub use wire::{ApiResult, Error, Response, Wire};
