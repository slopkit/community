//! Mob, the SlopKit feature request hub. `main.rs` starts the server; everything else
//! lives here so tests can build the router.

pub mod access;
pub mod analytics;
pub mod api_key;
pub mod app;
pub mod auth;
pub mod changelog;
pub mod channel;
pub mod chat;
pub mod comment;
pub mod components;
pub mod config;
pub mod db;
pub mod markdown;
pub mod matrix;
pub mod member;
pub mod project;
pub mod suggestion;
pub mod ui;
pub mod upload;
pub mod vote;

#[cfg(test)]
pub mod testing;
