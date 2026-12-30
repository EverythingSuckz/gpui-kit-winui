//! WinUI Gallery's App notifications page.
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{AnyElement, Context, Image, ImageFormat, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, px};
use gpui_kit_winui::zoom::div;
use gpui_kit_winui::{
    AppNotification, AppNotificationActivated, AppNotificationButton, AppNotificationComboBox, AppNotificationImageCrop,
    AppNotificationProgressBar, AppNotificationSoundEvent, Button, ComboBox, InfoBar, InfoBarSeverity,
};

use crate::pages::storage_pickers::marked;
use crate::{Gallery, body, sample};

const SOUNDS: [AppNotificationSoundEvent; 6] = [
    AppNotificationSoundEvent::Default,
    AppNotificationSoundEvent::IM,
    AppNotificationSoundEvent::Reminder,
    AppNotificationSoundEvent::SMS,
    AppNotificationSoundEvent::Alarm,
    AppNotificationSoundEvent::Call,
];
const MOODS: [&str; 5] = ["Very Bad", "Bad", "Neutral", "Good", "Excellent"];
const DO_NOT_DISTURB: &str = "If *Do Not Disturb* mode is enabled in system settings, these notifications will not appear as toast popups, but they will still be added to the notification center and can be viewed there.";
const BROWSER: &str = "Your browser asks for permission first, then shows the text, pictures and buttons. *Sounds, lists, text boxes and progress bars* are only on Windows.";

/// State the page's samples keep between frames.
#[derive(Default)]
pub(crate) struct State {
    sound: usize,
    /// Below the button of the sample it belongs to.
    said: Option<(usize, SharedString)>,
    progress: Option<gpui_kit::Task<()>>,
}

fn picture(format: ImageFormat, bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(format, bytes.to_vec()))
}

impl Gallery {
    /// Shows what `build` makes; clicking it brings the gallery to the front.
    fn notify(&mut self, i: usize, notification: AppNotification, window: &mut Window, cx: &mut Context<Self>) {
        self.app_notification.said = None;
        cx.notify();
        // tests click everything, and the notifications would be real
        if cfg!(test) {
            return;
        }
        let (this, window) = (cx.entity().downgrade(), window.window_handle());
        let shown = notification
            .on_invoked(move |activated: &AppNotificationActivated, cx| {
                window.update(cx, |_, window, _| window.activate_window()).ok();
                let input = |id: &str| activated.user_input.get(id).map(String::as_str).unwrap_or_default();
                if activated.arguments.get("action").is_some_and(|action| action == "submit_survey") {
                    let mood = input("satisfaction").parse::<usize>().ok().and_then(|mood| MOODS.get(mood.wrapping_sub(1)));
                    let said = match (mood, input("comment")) {
                        (None, _) => "You submitted the survey.".into(),
                        (Some(mood), "") => format!("You answered: {mood}, without a comment."),
                        (Some(mood), comment) => format!("You answered: {mood}, \"{comment}\"."),
                    };
                    this.update(cx, |g, cx| {
                        g.app_notification.said = Some((i, said.into()));
                        cx.notify();
                    })
                    .ok();
                }
            })
            .show(cx);
        cx.spawn(async move |this, cx| {
            let Err(error) = shown.await else { return };
            this.update(cx, |g, cx| {
                g.app_notification.said = Some((i, format!("The notification couldn't be shown: {error}.").into()));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn notify_basic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let notification = AppNotification::new()
            .text("Welcome to the gpui-kit-winui Gallery")
            .text("Explore interactive samples and discover the power of modern Windows UI.");
        self.notify(0, notification, window, cx);
    }

    fn notify_with_logo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let logo = picture(ImageFormat::Png, include_bytes!("../../assets/ControlImages/PersonPicture.png"));
        let notification = AppNotification::new()
            .text("Control Highlight: PersonPicture")
            .text("Use the PersonPicture control to display user avatars with initials or images.")
            .app_logo_override(logo, AppNotificationImageCrop::Circle)
            .audio_event(SOUNDS[self.app_notification.sound])
            .time_stamp(web_time::SystemTime::now());
        self.notify(1, notification, window, cx);
    }

    fn notify_with_hero(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let notification = AppNotification::new()
            .text("Harbor Scene with Boats")
            .text("A quiet harbor with boats gently anchored in view.")
            .hero_image(picture(ImageFormat::Jpeg, include_bytes!("../../assets/LandscapeImage5.jpg")))
            .attribution_text("WinUI gallery assets");
        self.notify(2, notification, window, cx);
    }

    fn notify_with_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let moods = MOODS.iter().enumerate().fold(AppNotificationComboBox::new("satisfaction"), |combo, (i, mood)| combo.item((i + 1).to_string(), *mood));
        let notification = AppNotification::new()
            .text("Survey")
            .text("Please select your satisfaction level and leave a comment.")
            .combo_box(moods.selected_item("3"))
            .text_box("comment", "Leave a comment here...", "")
            .button(AppNotificationButton::new("Submit").argument("action", "submit_survey"));
        self.notify(3, notification, window, cx);
    }

    fn notify_with_progress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bar = |value: f64, status: &'static str| AppNotificationProgressBar::new(status).title("Demo Progress").value(value);
        let notification = AppNotification::new()
            .tag("demo-progress")
            .text("Progress Bar Example")
            .text("This is a sample notification showing how to use a progress bar.")
            .progress_bar(bar(0.6, "In progress..."));
        self.notify(4, notification, window, cx);
        // a browser would show the whole notification again for every step
        if cfg!(any(test, target_family = "wasm")) {
            return;
        }
        self.app_notification.progress = Some(cx.spawn(async move |_, cx| {
            for step in 13..=20 {
                cx.background_executor().timer(Duration::from_millis(700)).await;
                let bar = bar(step as f64 / 20., if step == 20 { "Complete" } else { "In progress..." });
                let there = cx.update(|cx| AppNotification::update_progress("demo-progress", bar, cx)).await;
                if !matches!(there, Ok(true)) {
                    return;
                }
            }
        }));
    }

    pub(crate) fn app_notification_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let said = &self.app_notification.said;
        let show = |i: usize, label: &'static str, show: fn(&mut Gallery, &mut Window, &mut Context<Gallery>)| {
            let this = this.clone();
            let button = Button::new(SharedString::from(format!("notify-{i}"))).label(label).max_w_full().on_click(move |_, window, cx| {
                this.update(cx, |g, cx| show(g, window, cx)).ok();
            });
            let said = said.as_ref().filter(|(of, _)| *of == i).map(|(_, said)| body(said.clone()).max_w_full());
            div().min_w_0().max_w_full().flex().flex_col().items_start().gap(px(8.)).child(button).children(said)
        };
        let wasm = cfg!(target_family = "wasm");
        let note = InfoBar::new("notify-note")
            .child(div().my(px(12.)).mr(px(12.)).child(marked("notify-note-text", if wasm { BROWSER } else { DO_NOT_DISTURB })))
            .closable(false);
        let quiet = InfoBar::new("notify-quiet")
            .severity(InfoBarSeverity::Warning)
            .title("App notifications should not be noisy")
            .message("App notifications are designed to convey timely and relevant information without disrupting the user experience. Excessive use of sound, prolonged durations, or overly attention-seeking visuals can lead to user fatigue and diminish the overall effectiveness of notifications.")
            .closable(false);

        let basic = show(0, "Show notification", Self::notify_basic);
        let logo = show(1, "Show informational notification with logo and custom audio", Self::notify_with_logo);
        let hero = show(2, "Show visual notification with hero image and attribution", Self::notify_with_hero);
        let controls = show(3, "Show notification with AppNotification controls", Self::notify_with_controls);
        let progress = show(4, "Show notification with progress bar", Self::notify_with_progress);

        let sound = self.app_notification.sound;
        let choose = ComboBox::new("notify-sound")
            .header("AppNotificationSoundEvent")
            .items(SOUNDS.map(|sound| SharedString::from(format!("{sound:?}"))).to_vec())
            .selected_index(Some(sound))
            .w(px(180.))
            .on_change(move |i, _, cx| {
                let i = *i;
                this.update(cx, |g, cx| {
                    g.app_notification.sound = i;
                    cx.notify();
                })
                .ok();
            });
        let options = (!wasm).then(|| choose.into_any_element());
        let logo_code = sample(include_str!("../../samples/AppNotificationLogoAudio.txt"), &[("SelectedAppNotificationSoundEvent", format!("{:?}", SOUNDS[sound]))]);
        let code = |text| sample(text, &[]);
        vec![
            div().mt(px(16.)).flex().flex_col().gap(px(8.)).child(note).child(quiet).into_any_element(),
            self.example("notify-basic", code(include_str!("../../samples/AppNotificationBasic.txt")), basic, None, None, cx),
            self.example("notify-logo", logo_code, logo, None, options, cx),
            self.example("notify-hero", code(include_str!("../../samples/AppNotificationHeroImage.txt")), hero, None, None, cx),
            self.example("notify-controls", code(include_str!("../../samples/AppNotificationControls.txt")), controls, None, None, cx),
            self.example("notify-progress", code(include_str!("../../samples/AppNotificationProgressBar.txt")), progress, None, None, cx),
        ]
    }
}
