//! `/chat` and `/chat/{room}`: the rooms of the `#slopkit` space, read-only
//! (design/chat.html), and `/chat/media/…`, the media proxy.
//!
//! Every page reads the cached timelines ([`crate::chat::Timelines`]); none
//! waits on the homeserver. `?before=<event>` pages back, `?thread=<event>`
//! opens a thread under its root, both without JS. `assets/chat.js` only
//! refreshes the newest page and shows times in the reader's time zone.

use std::sync::Arc;

use chrono::Utc;
use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        StatusCode,
        error::not_found,
        header::{self, HeaderName},
        page, path_param, query_params, route,
    },
    view::{View, attributes, component, view},
};

use crate::{
    access::{Facts, Operation, permission::CHAT_READ, require},
    chat::{
        Readiness, Room,
        media::{Mxc, Refused, Size},
        timeline::Message,
        timelines,
    },
    components::{
        vk_button::{VkButtonVariant, vk_button},
        vk_empty::vk_empty,
        vk_icon::vk_icon,
        vk_page_header::vk_page_header,
        vk_sidebar::{VkSidebarStrip, vk_sidebar},
    },
    db::db,
    member::current_member,
    project,
    ui::{
        chat::{FeedItem, Placement, RoomLink, anchor, placements, room_message, room_url},
        project::project_name,
    },
};

pub const READ_CHAT: Operation = Operation::new("Read the chat", CHAT_READ);

/// Messages on one page.
const PAGE: usize = 50;
/// The room `/chat` shows.
pub const COMMUNITY: &str = "community";

path_param!(room);
path_param!(server);
path_param!(media);

#[query_params]
pub struct ChatQuery {
    pub before: Option<String>,
    pub thread: Option<String>,
}

/// The listed rooms in order: `#community`, then each Project's room in
/// the Projects' order. A room is listed once the timelines hold it, which
/// they do only for public rooms of the `#slopkit` space.
pub async fn listed_rooms(cx: &Cx) -> Result<Vec<RoomLink>> {
    let store = timelines(cx);
    let mut out = Vec::new();
    let all = project::list(db(cx)).await?;
    let link = |key: &str, name: &str, id: &str, alias: &str| {
        store.room(id).map(|_| RoomLink {
            key: key.to_owned(),
            label: format!("#{}", alias[1..].split(':').next().unwrap_or(key)),
            room_id: id.to_owned(),
            alias: alias.to_owned(),
            name: name.to_owned(),
        })
    };
    let rooms = |p: &project::Project| p.matrix_room_id.clone().zip(p.matrix_room.clone());
    if let Some((id, alias)) = all.iter().find(|p| p.is_other()).and_then(rooms) {
        out.extend(link(COMMUNITY, "SlopKit Community", &id, &alias));
    }
    for p in all.iter().filter(|p| !p.is_other()) {
        if let Some((id, alias)) = rooms(p) {
            out.extend(link(&p.slug, &p.name, &id, &alias));
        }
    }
    Ok(out)
}

/// The newest `n` messages of `rooms` as feed entries, newest first.
pub fn feed(cx: &Cx, rooms: &[RoomLink], n: usize, with_room: bool) -> Vec<FeedItem> {
    let ids: Vec<&str> = rooms.iter().map(|r| r.room_id.as_str()).collect();
    timelines(cx)
        .latest(&ids, n)
        .into_iter()
        .filter_map(|(room, message)| {
            let link = rooms.iter().find(|r| r.room_id == room.id)?;
            Some(FeedItem {
                url: format!("{}#{}", link.url(), anchor(&message.id)),
                room: with_room.then(|| link.clone()),
                message,
            })
        })
        .collect()
}

#[page(with(Metadata::new().title("Chat · Mob")))]
pub async fn chat(cx: &Cx) -> Result<impl View> {
    require(cx, READ_CHAT, &Facts::default()).await?;
    Ok(view! { chat_screen(key: COMMUNITY.to_owned()) })
}

#[page("./{room}", with(Metadata::new().title("Chat · Mob")))]
pub async fn chat_room(cx: &Cx) -> Result<impl View> {
    require(cx, READ_CHAT, &Facts::default()).await?;
    Ok(view! { chat_screen(key: room(cx).to_owned()) })
}

/// A message where it sits, with its open thread's replies.
type Shown = (Message, Placement, Vec<(Message, Placement)>);

/// What one page of a room shows.
struct Window {
    messages: Vec<Shown>,
    older: Older,
    newer: Option<String>,
}

enum Older {
    /// A link to the page before.
    Page(String),
    /// The room's first message is on this page.
    Start,
    /// What came before is no longer cached; it is in the web chat.
    WebChat,
}

fn query_string(before: Option<&str>, thread: Option<&str>) -> String {
    let mut q = url::form_urlencoded::Serializer::new(String::new());
    if let Some(before) = before {
        q.append_pair("before", before);
    }
    if let Some(thread) = thread {
        q.append_pair("thread", thread);
    }
    let q = q.finish();
    if q.is_empty() { q } else { format!("?{q}") }
}

fn window(room: &Room, base: &str, before: Option<&str>, thread: Option<&str>) -> Window {
    let all = &room.timeline.messages;
    let end = before
        .and_then(|id| room.timeline.position(id))
        .unwrap_or(all.len());
    let start = end.saturating_sub(PAGE);
    let page = &all[start..end];
    let now = Utc::now();
    let places = placements(page, now);
    let messages = page
        .iter()
        .zip(places)
        .map(|(m, mut place)| {
            let open = thread == Some(m.id.as_str()) && m.replies > 0;
            if m.replies > 0 {
                let target = if open { None } else { Some(m.id.as_str()) };
                place.thread_url = Some(format!(
                    "{base}{}#{}",
                    query_string(before, target),
                    anchor(&m.id)
                ));
                place.thread_open = open;
            }
            let replies = if open {
                let replies = room
                    .timeline
                    .threads
                    .get(&m.id)
                    .cloned()
                    .unwrap_or_default();
                let mut places = placements(&replies, now);
                // A thread reads as one conversation: no day labels inside.
                for p in &mut places {
                    p.day = None;
                }
                replies.into_iter().zip(places).collect()
            } else {
                Vec::new()
            };
            (m.clone(), place, replies)
        })
        .collect();
    let older = if start > 0 {
        Older::Page(format!(
            "{base}{}",
            query_string(Some(&all[start].id), None)
        ))
    } else if room.complete {
        Older::Start
    } else {
        Older::WebChat
    };
    let newer = (end < all.len()).then(|| {
        let next_end = end + PAGE;
        if next_end >= all.len() {
            base.to_owned()
        } else {
            format!("{base}{}", query_string(Some(&all[next_end].id), None))
        }
    });
    Window {
        messages,
        older,
        newer,
    }
}

/// The Chat screen with the room `key` open.
#[component]
async fn chat_screen(cx: &Cx, key: String) -> Result<impl View> {
    let store = timelines(cx);
    let readiness = store.readiness();
    let rooms = listed_rooms(cx).await?;
    let current = rooms.iter().find(|r| r.key == key).cloned();
    if current.is_none() && readiness == Readiness::Ready && key != COMMUNITY {
        return Err(not_found().into());
    }
    let signed_in = current_member(cx).await?.is_some();
    let description = if signed_in {
        "The SlopKit Matrix rooms, read-only here. Write in the web chat at chat.slopkit.dev, signed in with your hub account."
    } else {
        "The SlopKit Matrix rooms, read-only here. Sign in to chat.slopkit.dev with your hub account to write."
    };
    let query = query_params::<ChatQuery>(cx).ok();
    let before = query.and_then(|q| q.before.clone());
    let thread = query.and_then(|q| q.thread.clone());
    let snapshot: Option<(RoomLink, Arc<Room>)> = current
        .as_ref()
        .and_then(|link| Some((link.clone(), store.room(&link.room_id)?)));
    let live = before.is_none();
    Ok(view! {
        vk_page_header(attrs: attributes! { title="Chat" description=(description) })
        if let Some((link, room)) = snapshot {
            <div class="chat">
                vk_sidebar(strip: VkSidebarStrip::Md, attrs: attributes! { label="Rooms" heading="Rooms" class="chat-rooms" },
                    for r in &rooms {
                        <a href=(r.url()) aria-current=((r.key == link.key).then_some("page"))>
                            project_name(slug: r.project_slug().to_owned(), name: r.label.clone())
                        </a>
                    }
                )
                room_view(link: link.clone(), room: room.clone(), before: before.clone(), thread: thread.clone(), live: live)
            </div>
        } else {
            match readiness {
                Readiness::Off => {
                    vk_empty(attrs: attributes! {
                        title="Chat is not connected here"
                        description="This copy of the hub has no homeserver. The rooms are at chat.slopkit.dev."
                    },
                        vk_icon(attrs: attributes! { slot="icon" name="message_square" size="24" })
                    )
                }
                _ => {
                    <div id="chat-wait" data-live="chat-wait" data-refresh="5">
                        vk_empty(attrs: attributes! {
                            title="Loading the rooms"
                            description="The hub is reading the rooms from the homeserver. This page fills in shortly."
                        },
                            vk_icon(attrs: attributes! { slot="icon" name="message_square" size="24" })
                        )
                    </div>
                }
            }
        }
    })
}

#[component]
async fn room_view(
    cx: &Cx,
    link: RoomLink,
    room: Arc<Room>,
    before: Option<String>,
    thread: Option<String>,
    live: bool,
) -> Result<impl View> {
    let base = room_url(&link.key);
    let w = window(&room, &base, before.as_deref(), thread.as_deref());
    let subtitle = if room.topic.is_empty() {
        room.name.clone()
    } else {
        // Topics end with the hub's own link; the page does not need it.
        room.topic
            .split(". http")
            .next()
            .unwrap_or(&room.topic)
            .to_owned()
    };
    let empty = w.messages.is_empty();
    Ok(view! {
        <section class="roomview" aria-labelledby="room-title">
            <div class="roomview__head">
                <h2 id="room-title">project_name(slug: link.project_slug().to_owned(), name: link.label.clone())</h2>
                <p>(subtitle)</p>
            </div>
            <div class="chat-log" id="chat-log" data-live=(live.then_some("chat-log")) data-refresh=(live.then_some("20"))>
                <div class="chat-log__in">
                    match &w.older {
                        Older::Page(url) => {
                            <a class="chat-more" href=(url.as_str())>
                                vk_icon(attrs: attributes! { name="arrow_up" size="14" })
                                "Older messages"
                            </a>
                        }
                        Older::Start => {
                            if !empty {
                                <p class="chat-start">"The start of " (link.label.as_str())</p>
                            }
                        }
                        Older::WebChat => {
                            <a class="chat-more" href=(link.web_chat_url()) rel="noopener">
                                "Older messages are in the web chat"
                            </a>
                        }
                    }
                    if empty {
                        <p class="chat-none">"No messages yet. Say hello in the web chat."</p>
                    }
                    for (message, place, replies) in &w.messages {
                        room_message(message: message.clone(), place: place.clone(), alias: link.alias.clone())
                        if !replies.is_empty() {
                            <div class="chat-thread" role="group" aria-label=(format!("Replies to {}", message.sender.name))>
                                for (reply, place) in replies {
                                    room_message(message: reply.clone(), place: place.clone(), alias: link.alias.clone())
                                }
                            </div>
                        }
                    }
                    if let Some(url) = &w.newer {
                        <a class="chat-more" href=(url.as_str())>
                            vk_icon(attrs: attributes! { name="arrow_down" size="14" })
                            "Newer messages"
                        </a>
                    }
                </div>
            </div>
            <div class="chat-readonly">
                <p>
                    vk_icon(attrs: attributes! { name="lock" size="14" })
                    "You are reading " (link.label.as_str()) ". Messages are written in the web chat."
                </p>
                vk_button(variant: VkButtonVariant::Primary,
                    <a href=(link.web_chat_url()) rel="noopener">
                        "Open in chat"
                        vk_icon(attrs: attributes! { name="external" size="14" })
                    </a>
                )
            </div>
        </section>
    })
}

/// `GET /chat/media/{server}/{media}?size=avatar|thumb|full`: a picture a
/// listed room shows, fetched as the bot through the authenticated media
/// API. Images only (never SVG), at most 8 MB, cached in memory and by the
/// browser; anything else is 404.
#[route(GET "./media/{server}/{media}")]
pub async fn chat_media(
    cx: &Cx,
) -> Result<(StatusCode, [(HeaderName, &'static str); 4], bytes::Bytes)> {
    require(cx, READ_CHAT, &Facts::default()).await?;
    let size = query_params::<MediaQuery>(cx)
        .ok()
        .and_then(|q| q.size.as_deref().and_then(Size::parse))
        .unwrap_or(Size::Thumb);
    let store = timelines(cx);
    let refused = |status: StatusCode| {
        Ok((
            status,
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                (
                    header::CONTENT_SECURITY_POLICY,
                    "default-src 'none'; sandbox",
                ),
            ],
            bytes::Bytes::from_static(b"not available"),
        ))
    };
    let Some(mxc) = Mxc::new(server(cx), media(cx)).filter(|m| store.shows(m)) else {
        return refused(StatusCode::NOT_FOUND);
    };
    match store.media.get(&mxc, size).await {
        Ok(file) => Ok((
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, file.content_type),
                // Media never changes under its mxc URI.
                (header::CACHE_CONTROL, "public, max-age=604800, immutable"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                (
                    header::CONTENT_SECURITY_POLICY,
                    "default-src 'none'; sandbox",
                ),
            ],
            file.bytes,
        )),
        Err(Refused::NotFound | Refused::Unsuitable) => refused(StatusCode::NOT_FOUND),
        Err(Refused::Unavailable) => refused(StatusCode::SERVICE_UNAVAILABLE),
    }
}

#[query_params]
pub struct MediaQuery {
    pub size: Option<String>,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::{Value, json};
    use sqlx::PgPool;
    use topcoat::router::{Body, Router, request::Request};

    use crate::{
        chat::{
            Room, Timelines,
            event::Event,
            timeline::{
                Timeline,
                tests::{ev, member, text},
            },
        },
        matrix::{Rooms, fake::FakeHomeserver},
        project,
        testing::{self, FakeClerk},
    };

    const KUBA: &str = "@kuba:slopkit.dev";
    const DEVLIN: &str = "@devlin:slopkit.dev";

    fn room(id: &str, alias: &str, raw: &[Value]) -> Room {
        let events: Vec<Event> = raw.iter().filter_map(Event::parse).collect();
        Room {
            id: id.into(),
            alias: Some(alias.into()),
            name: "Pot".into(),
            topic: "Stack orchestrator. https://community.slopkit.dev/projects/pot".into(),
            timeline: Timeline::build(&events, &std::collections::HashMap::default()),
            complete: true,
        }
    }

    /// `#community` and `#pot` listed, with Pot's room holding `pot`.
    async fn setup(pool: &PgPool, store: &Timelines, pot: &[Value]) {
        for (slug, alias, id) in [
            ("other", "#community:slopkit.dev", "!community:slopkit.dev"),
            ("pot", "#pot:slopkit.dev", "!pot:slopkit.dev"),
            ("rig", "#rig:slopkit.dev", "!rig:slopkit.dev"),
        ] {
            let p = project::find_by_slug(pool, slug).await.unwrap().unwrap();
            project::record_room(pool, p.id, alias, id).await.unwrap();
        }
        store.put(room(
            "!community:slopkit.dev",
            "#community:slopkit.dev",
            &[text(
                "$c1",
                KUBA,
                1_796_000_000_000,
                "Is there a list of tools that run without Nix?",
            )],
        ));
        store.put(room("!pot:slopkit.dev", "#pot:slopkit.dev", pot));
        // Rig's room is not in the timelines (not public, or not loaded):
        // it is not listed.
        store.set_ready();
    }

    fn router(pool: PgPool, store: Arc<Timelines>) -> Router {
        testing::router_with_all(pool, FakeClerk::default(), Rooms(None), store)
    }

    fn pot_events() -> Vec<Value> {
        let t = 1_796_400_000_000;
        vec![
            member("$m1", DEVLIN, t, "devlin"),
            member("$m2", KUBA, t, "kuba"),
            text(
                "$a",
                DEVLIN,
                t + 1,
                "Upgraded to 0.5.0. <script>alert(1)</script>",
            ),
            ev(
                "$b",
                KUBA,
                t + 2,
                "m.room.message",
                &json!({
                    "msgtype": "m.text", "body": "> <@devlin:slopkit.dev> Upgraded\n\nDoes pot clean need --force?",
                    "format": "org.matrix.custom.html",
                    "formatted_body": "<mx-reply>fallback</mx-reply>Does <code>pot clean</code> need <b onclick=\"x()\">--force</b>?",
                    "m.relates_to": { "m.in_reply_to": { "event_id": "$a" } }
                }),
            ),
            ev(
                "$t1",
                DEVLIN,
                t + 3,
                "m.room.message",
                &json!({
                    "msgtype": "m.text", "body": "Not since 0.5.0.",
                    "m.relates_to": { "rel_type": "m.thread", "event_id": "$b", "is_falling_back": true,
                        "m.in_reply_to": { "event_id": "$b" } }
                }),
            ),
            ev(
                "$r",
                DEVLIN,
                t + 4,
                "m.reaction",
                &json!({
                    "m.relates_to": { "rel_type": "m.annotation", "event_id": "$b", "key": "👀" }
                }),
            ),
            ev(
                "$i",
                KUBA,
                t + 5,
                "m.room.message",
                &json!({
                    "msgtype": "m.image", "body": "pot.png", "url": "mxc://slopkit.dev/shot",
                    "info": { "w": 800, "h": 600 }
                }),
            ),
        ]
    }

    #[sqlx::test]
    async fn a_guest_reads_a_room(pool: PgPool) {
        let store = Arc::new(Timelines::new(None));
        setup(&pool, &store, &pot_events()).await;
        let router = router(pool, store);
        let (status, body) = testing::get(&router, "/chat/pot").await;
        assert_eq!(status, 200);
        for expected in [
            r#"aria-current="page">Chat</a>"#,
            r#"<a href="/chat/community"><span class="pname" style="--accent: #a5f3fc;"#,
            r#"<span class="pname__text">#community</span>"#,
            r#"<a href="/chat/pot" aria-current="page"><span class="pname" style="--accent: #d946ef;"#,
            r#"<span class="pname__text">#pot</span>"#,
            "<vk-room-message",
            r#"author="devlin""#,
            "Upgraded to 0.5.0. &lt;script&gt;alert(1)&lt;/script&gt;",
            "Does <code>pot clean</code> need <b>--force</b>?",
            r##"<a slot="reply" class="chat-quote" href="#m-a">Reply to <b>devlin</b>: Upgraded to 0.5.0."##,
            "1 reply",
            r#"<span data-count="1" title="devlin">👀</span>"#,
            r#"src="/chat/media/slopkit.dev/shot?size=thumb""#,
            r#"href="https://chat.slopkit.dev/home/%23pot%3Aslopkit.dev/""#,
            "One task, every repo",
            "The start of #pot",
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
        for gone in ["<script>", "onclick", "fallback", "Not since 0.5.0", "#rig"] {
            assert!(!body.contains(gone), "{gone} shown");
        }
        let (_, community) = testing::get(&router, "/chat").await;
        assert!(
            community
                .contains(r#"<a href="/chat/community" aria-current="page"><span class="pname""#)
        );
        assert!(community.contains("tools that run without Nix"));
        assert_eq!(testing::get(&router, "/chat/rig").await.0, 404);
        assert_eq!(testing::get(&router, "/chat/nope").await.0, 404);
    }

    #[sqlx::test]
    async fn a_thread_opens_without_js(pool: PgPool) {
        let store = Arc::new(Timelines::new(None));
        setup(&pool, &store, &pot_events()).await;
        let router = router(pool, store);
        let (_, body) = testing::get(&router, "/chat/pot").await;
        assert!(body.contains(r#"<a slot="thread" href="/chat/pot?thread=%24b#m-b" aria-expanded="false">1 reply</a>"#), "{body}");
        let (_, open) = testing::get(&router, "/chat/pot?thread=%24b").await;
        assert!(
            open.contains(r#"<div class="chat-thread" role="group" aria-label="Replies to kuba">"#)
        );
        assert!(open.contains("Not since 0.5.0."));
        assert!(
            open.contains(r#"href="/chat/pot#m-b" aria-expanded="true""#),
            "closing link"
        );
    }

    #[sqlx::test]
    async fn older_messages_page_back(pool: PgPool) {
        let store = Arc::new(Timelines::new(None));
        let many: Vec<Value> = (0..120)
            .map(|i| {
                text(
                    &format!("$n{i}"),
                    KUBA,
                    1_796_400_000_000 + i * 60_000,
                    &format!("message {i}"),
                )
            })
            .collect();
        setup(&pool, &store, &many).await;
        let router = router(pool, store);
        let (_, newest) = testing::get(&router, "/chat/pot").await;
        assert!(newest.contains("message 119") && newest.contains("message 70"));
        assert!(!newest.contains("message 69<"));
        assert!(
            newest.contains(r#"href="/chat/pot?before=%24n70""#),
            "older link"
        );
        assert!(
            newest.contains(r#"data-live="chat-log""#),
            "the newest page refreshes"
        );
        let (_, older) = testing::get(&router, "/chat/pot?before=%24n70").await;
        assert!(older.contains("message 69<") && older.contains("message 20<"));
        assert!(!older.contains("message 70<"));
        assert!(older.contains(r#"href="/chat/pot""#) && older.contains("Newer messages"));
        assert!(
            !older.contains(r#"data-live="chat-log""#),
            "an older page stays put"
        );
        let (_, oldest) = testing::get(&router, "/chat/pot?before=%24n20").await;
        assert!(oldest.contains("The start of #pot"));
        assert!(
            oldest.contains(r#"href="/chat/pot?before=%24n70""#),
            "newer goes one page on"
        );
    }

    #[sqlx::test]
    async fn feeds_show_the_newest_messages(pool: PgPool) {
        let store = Arc::new(Timelines::new(None));
        setup(&pool, &store, &pot_events()).await;
        let router = router(pool, store);
        let (_, home) = testing::get(&router, "/").await;
        assert!(
            home.contains(r#"<h2 id="chat-feed-heading" class="pside__head">"#),
            "{home}"
        );
        assert!(
            home.contains(r#"href="/chat">Read the rooms</vk-link>"#),
            "{home}"
        );
        assert!(
            home.contains(r#"<a class="pname proj" href="/chat/pot" style="--accent: #d946ef;"#)
        );
        assert!(home.contains("Sent an image"));
        assert!(home.contains("tools that run without Nix"));
        let (_, pot) = testing::get(&router, "/projects/pot").await;
        assert!(pot.contains("Chat in #pot"));
        assert!(pot.contains(r#"href="/chat/pot#m-b""#));
        assert!(
            !pot.contains("tools that run without Nix"),
            "only Pot's room"
        );
        let (_, other) = testing::get(&router, "/projects/other").await;
        assert!(other.contains("Chat in #community"));
    }

    #[sqlx::test]
    async fn without_matrix_the_pages_say_so(pool: PgPool) {
        let router = testing::router(pool);
        let (status, body) = testing::get(&router, "/chat").await;
        assert_eq!(status, 200);
        assert!(body.contains("Chat is not connected here"));
        let (_, home) = testing::get(&router, "/").await;
        assert!(!home.contains("chat-feed"));
    }

    async fn get_media(router: &Router, path: &str) -> (u16, String, Vec<u8>) {
        use http_body_util::BodyExt as _;
        let response = router
            .handle(Request::get(path).body(Body::default()).unwrap())
            .await;
        let status = response.status().as_u16();
        let kind = response
            .headers()
            .get("content-type")
            .map(|v| v.to_str().unwrap().to_owned())
            .unwrap_or_default();
        let bytes = response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        (status, kind, bytes)
    }

    #[sqlx::test]
    async fn the_proxy_serves_only_pictures_the_rooms_show(pool: PgPool) {
        let hs = FakeHomeserver::start().await;
        let png = b"\x89PNG\r\n\x1a\nfake";
        hs.add_media("shot", "image/png", png);
        hs.add_media("secret", "image/png", png);
        hs.add_media("evil", "image/svg+xml", b"<svg onload=alert(1)>");
        let store = Arc::new(Timelines::new(Some(hs.client())));
        let mut events = pot_events();
        events.push(ev(
            "$s",
            KUBA,
            1_796_400_000_100,
            "m.room.message",
            &json!({
                "msgtype": "m.image", "body": "x.svg", "url": "mxc://slopkit.dev/evil"
            }),
        ));
        setup(&pool, &store, &events).await;
        let router = router(pool, store);
        let (status, kind, bytes) =
            get_media(&router, "/chat/media/slopkit.dev/shot?size=thumb").await;
        assert_eq!(
            (status, kind.as_str(), bytes.as_slice()),
            (200, "image/png", &png[..])
        );
        assert_eq!(
            get_media(&router, "/chat/media/slopkit.dev/secret").await.0,
            404,
            "not in a room"
        );
        assert_eq!(
            get_media(&router, "/chat/media/slopkit.dev/evil").await.0,
            404,
            "SVG is refused"
        );
        assert_eq!(
            get_media(&router, "/chat/media/slopkit.dev/x%2F..").await.0,
            404
        );
        hs.set_down(true);
        assert_eq!(
            get_media(&router, "/chat/media/slopkit.dev/shot?size=thumb")
                .await
                .0,
            200,
            "served from the cache"
        );
    }
}
