//! Any URL no other route serves: the 404 page inside the frame.

use topcoat::{
    Result,
    context::Cx,
    metadata::{Metadata, Robots},
    router::{error::not_found, module_param, page},
    view::{View, view},
};

module_param!(*path);

#[page(with(
    Metadata::new()
        .title("Not found · SlopKit Community")
        .robots(Robots::new().index(false))
))]
pub async fn missing(cx: &Cx) -> Result<impl View> {
    let _ = cx;
    Err::<(), _>(not_found())?;
    Ok(view! {})
}
