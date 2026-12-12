//! `/api`: the JSON API. Requests here are authenticated by API key only
//! (`crate::auth`), never by the browser's session cookie, so nothing under
//! it needs the same-site checks the forms rely on.

pub mod v1;
