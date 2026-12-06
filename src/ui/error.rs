//! The pages shown for a missing page, a denied Operation and a failure,
//! in place of the framework's plain-text bodies.

use topcoat::{
    Error, Result,
    context::Cx,
    router::{
        StatusCode,
        error::{ForbiddenError, InternalServerError, NotFoundError},
    },
    view::{View, attributes, component, view},
};

use crate::components::{
    vk_button::{VkButtonVariant, vk_button},
    vk_empty::vk_empty,
    vk_icon::vk_icon,
};

/// Which error page to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NotFound,
    Forbidden,
    Failed,
}

impl Problem {
    /// The page for `error`, or `None` for an error the router answers
    /// itself (redirects to Sign in, 400, 413, 429, …).
    pub fn of(error: &Error) -> Option<Self> {
        if error.downcast_ref::<NotFoundError>().is_some() {
            Some(Self::NotFound)
        } else if error.downcast_ref::<ForbiddenError>().is_some() {
            Some(Self::Forbidden)
        } else if error.downcast_ref::<InternalServerError>().is_some() || !is_router_error(error) {
            Some(Self::Failed)
        } else {
            None
        }
    }

    pub fn status(self) -> StatusCode {
        match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::Failed => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// Whether the router has its own response for `error`.
fn is_router_error(error: &Error) -> bool {
    use topcoat::router::error::{
        BadRequestError, ContentTooLargeError, MethodNotAllowedError, RedirectError, SeeOther,
        ServiceUnavailableError, TooManyRequestsError, UnauthorizedError,
    };
    error.downcast_ref::<BadRequestError>().is_some()
        || error.downcast_ref::<ContentTooLargeError>().is_some()
        || error.downcast_ref::<MethodNotAllowedError>().is_some()
        || error.downcast_ref::<RedirectError>().is_some()
        || error.downcast_ref::<SeeOther>().is_some()
        || error.downcast_ref::<ServiceUnavailableError>().is_some()
        || error.downcast_ref::<TooManyRequestsError>().is_some()
        || error.downcast_ref::<UnauthorizedError>().is_some()
}

/// The error page's content, inside the frame, with its status code.
#[component]
pub async fn error_page(cx: &Cx, problem: Problem) -> Result<impl View> {
    let (icon, title, text) = match problem {
        Problem::NotFound => (
            "search",
            "Nothing at this address",
            "The page may have moved, or the link has a typo. The suggestions are a good place to start again.",
        ),
        Problem::Forbidden => (
            "lock",
            "You can’t open this page",
            "Your account doesn’t have the Role it needs. Ask an Admin in #community if you think it should.",
        ),
        Problem::Failed => (
            "alert_circle",
            "Something broke on our side",
            "The error is logged. Try again in a minute, and tell us in #community if it keeps happening.",
        ),
    };
    Ok(view! {
        (problem.status())
        <div class="problem">
            vk_empty(attrs: attributes! { title=(title) description=(text) },
                vk_icon(attrs: attributes! { slot="icon" name=(icon) size="24" })
                vk_button(variant: VkButtonVariant::Primary, attrs: attributes! { slot="actions" },
                    <a href="/">"Go to the suggestions"</a>
                )
                if problem == Problem::NotFound {
                    vk_button(variant: VkButtonVariant::Secondary, attrs: attributes! { slot="actions" },
                        <a href="/projects">"Browse the Projects"</a>
                    )
                }
            )
        </div>
    })
}
