//! The PersonPicture page: WinUI-Gallery's PersonPicture sample.

use std::sync::{Arc, OnceLock};

use gpui_kit::{AnyElement, Context, Image, ImageFormat, IntoElement, ParentElement, SharedString, Styled, px};
use gpui_kit_winui::{PersonPicture, RadioButton};

use crate::{Gallery, act, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
#[derive(Default)]
pub(crate) struct State {
    /// Profile type: 0 profile image, 1 display name, 2 initials.
    look: usize,
}

fn profile() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../../assets/ProfilePicture.png").to_vec()))).clone()
}

impl Gallery {
    pub(crate) fn person_picture_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.person_picture.look;
        let this = cx.entity().downgrade();
        let picture = PersonPicture::new().diameter(px(96.));
        let picture = match look {
            0 => picture.picture(profile()),
            1 => picture.display_name("Jane Doe"),
            _ => picture.initials("SB"),
        };
        let subs = [
            ("ProfilePicture", if look == 0 { "ProfilePicture=\"https://learn.microsoft.com/windows/uwp/contacts-and-calendar/images/shoulder-tap-static-payload.png\"" } else { "" }.into()),
            ("DisplayName", if look == 1 { "DisplayName=\"Jane Doe\"" } else { "" }.into()),
            ("Initials", if look == 2 { "Initials=\"SB\"" } else { "" }.into()),
        ];
        let options = div().flex().flex_col().child(body("Profile type").mb(px(8.))).child(div().flex().flex_col().gap(px(8.)).children(
            ["Profile Image", "Display Name", "Initials"].into_iter().enumerate().map(|(i, label)| {
                RadioButton::new(SharedString::from(format!("person-look-{i}")))
                    .label(label)
                    .checked(look == i)
                    .on_click(act(&this, move |g| g.person_picture.look = i))
            }),
        ));
        vec![self.example(
            "person-picture-looks",
            sample(include_str!("../../samples/PersonPictureSelectDifferentLooksPerson.txt"), &subs),
            div().flex_1().child(picture),
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
