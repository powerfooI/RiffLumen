//! The application, profiler and gallery share the same embedded mark.
use crate::theme::GOLD;
use gpui::{prelude::*, px, rgb, svg, AssetSource, SharedString};
use std::borrow::Cow;

const MARK: &str = "RiffLumen.svg";

pub struct BrandAssets;

impl AssetSource for BrandAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let bytes: &[u8] = include_bytes!("../assets/RiffLumen.svg");
        Ok((path == MARK).then_some(Cow::Borrowed(bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(if path.is_empty() {
            vec![MARK.into()]
        } else {
            Vec::new()
        })
    }
}

pub fn logo() -> impl IntoElement + Styled {
    svg()
        .path(MARK)
        .size(px(36.))
        .flex_shrink_0()
        .text_color(rgb(GOLD))
}
