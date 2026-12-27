//! Profil- und Raumbilder: je `mxc`-URL einmal anfordern und merken.

use std::{cell::RefCell, collections::HashMap, sync::Arc};

use gpui_kit::*;
use rmc_core::Command;

use crate::{
    app::AppView,
    attachments::image_format,
    widgets::{Shape, avatar},
};

/// `None`, solange geladen wird oder wenn es kein Bild gibt.
#[derive(Default)]
pub(crate) struct Avatars(RefCell<HashMap<String, Option<Arc<Image>>>>);

impl Avatars {
    /// Liefert das Bild und ob es erst noch angefordert werden muss.
    fn lookup(&self, url: &str) -> (Option<Arc<Image>>, bool) {
        let mut entries = self.0.borrow_mut();
        match entries.get(url) {
            Some(image) => (image.clone(), false),
            None => {
                entries.insert(url.to_owned(), None);
                (None, true)
            }
        }
    }

    pub fn fill(&self, url: String, data: Option<Arc<Vec<u8>>>) {
        let image = data.and_then(|bytes| {
            let format = image_format(&bytes)?;
            Some(Arc::new(Image::from_bytes(format, bytes.to_vec())))
        });
        self.0.borrow_mut().insert(url, image);
    }

    /// Gibt alle Bilder frei.
    pub fn clear(&mut self, cx: &mut App) {
        for image in self.0.get_mut().drain().filter_map(|(_, image)| image) {
            image.remove_asset(cx);
        }
    }
}

impl AppView {
    /// Avatar mit Bild, falls es eines gibt, sonst mit Anfangsbuchstaben.
    pub(crate) fn face(
        &self,
        url: Option<&str>,
        id: &str,
        name: &str,
        size: Pixels,
        shape: Shape,
        cx: &App,
    ) -> Div {
        let image = url.and_then(|url| {
            let (image, wanted) = self.avatars.lookup(url);
            if wanted {
                (self.send)(Command::FetchAvatar {
                    url: url.to_owned(),
                });
            }
            image
        });
        match image {
            Some(image) => div().flex_none().size(size).child(
                img(image)
                    .size_full()
                    .rounded(shape.radius(size))
                    .object_fit(ObjectFit::Cover),
            ),
            None => avatar(id, name, size, shape, cx),
        }
    }
}
