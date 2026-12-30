//! WinUI's AppNotificationBuilder and AppNotificationManager: toasts on Windows,
//! the browser's notifications on the web.
use std::collections::BTreeMap;
use std::io;
use std::rc::Rc;
use std::sync::Arc;

use futures_channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::{App, Image, SharedString, Task};
use web_time::SystemTime;

/// `AppNotificationImageCrop`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppNotificationImageCrop {
    #[default]
    Default,
    Circle,
}

/// `AppNotificationSoundEvent`: the sounds of the user's Windows sound scheme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppNotificationSoundEvent {
    #[default]
    Default,
    IM,
    Mail,
    Reminder,
    SMS,
    Alarm,
    Call,
}

/// `AppNotificationButton`: tells `on_invoked` its arguments.
#[derive(Clone, Default)]
pub struct AppNotificationButton {
    content: SharedString,
    arguments: Vec<(SharedString, SharedString)>,
}

impl AppNotificationButton {
    pub fn new(content: impl Into<SharedString>) -> Self {
        Self { content: content.into(), arguments: Vec::new() }
    }

    pub fn argument(mut self, key: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.arguments.push((key.into(), value.into()));
        self
    }
}

/// `AppNotificationComboBox`: up to five items. Windows only.
#[derive(Clone, Default)]
pub struct AppNotificationComboBox {
    id: SharedString,
    title: SharedString,
    items: Vec<(SharedString, SharedString)>,
    selected: Option<SharedString>,
}

impl AppNotificationComboBox {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self { id: id.into(), ..Self::default() }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    pub fn item(mut self, id: impl Into<SharedString>, content: impl Into<SharedString>) -> Self {
        self.items.push((id.into(), content.into()));
        self
    }

    pub fn selected_item(mut self, id: impl Into<SharedString>) -> Self {
        self.selected = Some(id.into());
        self
    }
}

/// `AppNotificationProgressBar`. Give the notification a [`tag`](AppNotification::tag)
/// to move it with [`AppNotification::update_progress`].
#[derive(Clone, Default)]
pub struct AppNotificationProgressBar {
    title: SharedString,
    status: SharedString,
    value: Option<f64>,
    value_string: Option<SharedString>,
}

impl AppNotificationProgressBar {
    /// `status` is the line below the bar. Without a value the bar is indeterminate.
    pub fn new(status: impl Into<SharedString>) -> Self {
        Self { status: status.into(), ..Self::default() }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    /// From 0 to 1.
    pub fn value(mut self, value: f64) -> Self {
        self.value = Some(value.clamp(0., 1.));
        self
    }

    /// `ValueStringOverride`: what stands beside the bar instead of the percentage.
    pub fn value_string(mut self, text: impl Into<SharedString>) -> Self {
        self.value_string = Some(text.into());
        self
    }

    fn percentage(&self) -> SharedString {
        self.value_string.clone().unwrap_or_else(|| self.value.map_or_else(SharedString::default, |v| format!("{:.0}%", v * 100.).into()))
    }
}

/// `AppNotificationActivatedEventArgs`: what was clicked, and what the user
/// had filled in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppNotificationActivated {
    /// Of the button that was clicked, or else of the notification itself.
    pub arguments: BTreeMap<String, String>,
    /// By the ids of the text boxes and combo boxes.
    pub user_input: BTreeMap<String, String>,
}

#[derive(Clone)]
enum Input {
    Text { id: SharedString, title: SharedString, placeholder: SharedString },
    Combo(AppNotificationComboBox),
}

#[derive(Clone, Copy)]
enum Audio {
    Event(AppNotificationSoundEvent),
    Muted,
}

type Invoked = Rc<dyn Fn(&AppNotificationActivated, &mut App)>;

/// A notification, built like WinUI's `AppNotificationBuilder` and shown with
/// [`show`](Self::show). Call [`register_app`](crate::register_app) at startup first.
///
/// Browsers show the texts, pictures and buttons, once the user has allowed
/// notifications. They leave out text boxes and combo boxes, and write a progress
/// bar as text. Buttons, and notifications on phones, need a service worker that
/// hands the clicks on, as `crates/gallery/web/sw.js` does.
#[derive(Clone, Default)]
pub struct AppNotification {
    content: Content,
    on_invoked: Option<Invoked>,
}

#[cfg_attr(not(any(windows, target_family = "wasm")), allow(dead_code))]
#[derive(Clone, Default)]
struct Content {
    tag: SharedString,
    arguments: Vec<(SharedString, SharedString)>,
    texts: Vec<SharedString>,
    attribution: Option<SharedString>,
    logo: Option<(Arc<Image>, AppNotificationImageCrop)>,
    hero: Option<Arc<Image>>,
    inputs: Vec<Input>,
    buttons: Vec<AppNotificationButton>,
    progress: Option<AppNotificationProgressBar>,
    audio: Option<Audio>,
    time_stamp: Option<SystemTime>,
}

impl AppNotification {
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddText`: the title first, then up to two more lines.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.content.texts.push(text.into());
        self
    }

    /// `AddArgument`: what `on_invoked` gets when the notification itself is clicked.
    pub fn argument(mut self, key: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.content.arguments.push((key.into(), value.into()));
        self
    }

    /// `SetTag`: showing another notification with the same tag replaces this one.
    pub fn tag(mut self, tag: impl Into<SharedString>) -> Self {
        self.content.tag = tag.into();
        self
    }

    pub fn app_logo_override(mut self, image: Arc<Image>, crop: AppNotificationImageCrop) -> Self {
        self.content.logo = Some((image, crop));
        self
    }

    pub fn hero_image(mut self, image: Arc<Image>) -> Self {
        self.content.hero = Some(image);
        self
    }

    pub fn attribution_text(mut self, text: impl Into<SharedString>) -> Self {
        self.content.attribution = Some(text.into());
        self
    }

    pub fn audio_event(mut self, event: AppNotificationSoundEvent) -> Self {
        self.content.audio = Some(Audio::Event(event));
        self
    }

    pub fn mute_audio(mut self) -> Self {
        self.content.audio = Some(Audio::Muted);
        self
    }

    pub fn time_stamp(mut self, at: SystemTime) -> Self {
        self.content.time_stamp = Some(at);
        self
    }

    pub fn text_box(mut self, id: impl Into<SharedString>, placeholder: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        self.content.inputs.push(Input::Text { id: id.into(), placeholder: placeholder.into(), title: title.into() });
        self
    }

    pub fn combo_box(mut self, combo_box: AppNotificationComboBox) -> Self {
        self.content.inputs.push(Input::Combo(combo_box));
        self
    }

    pub fn button(mut self, button: AppNotificationButton) -> Self {
        self.content.buttons.push(button);
        self
    }

    pub fn progress_bar(mut self, progress: AppNotificationProgressBar) -> Self {
        self.content.progress = Some(progress);
        self
    }

    /// `NotificationInvoked`: the notification or one of its buttons was clicked.
    /// Only while the app runs.
    pub fn on_invoked(mut self, invoked: impl Fn(&AppNotificationActivated, &mut App) + 'static) -> Self {
        self.on_invoked = Some(Rc::new(invoked));
        self
    }

    /// Shows it. Fails if the user has turned the app's notifications off; in the
    /// browser it asks for permission first, so call it from a click.
    pub fn show(self, cx: &mut App) -> Task<io::Result<()>> {
        let mut content = self.content;
        if content.tag.is_empty() {
            static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
            // the notification centre may still hold some from the last run
            let now = SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap_or_default().as_millis();
            content.tag = format!("{now}-{}", COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).into();
        }
        let (sender, mut clicks) = unbounded();
        if let Some(invoked) = self.on_invoked {
            cx.spawn(async move |cx| {
                while let Ok(click) = clicks.recv().await {
                    cx.update(|cx| invoked(&click, cx));
                }
            })
            .detach();
        }
        system::show(content, sender, cx)
    }

    /// `AppNotificationManager.UpdateAsync`: moves the progress bar of the
    /// notification with this tag. False if it is no longer there.
    pub fn update_progress(tag: impl Into<SharedString>, progress: AppNotificationProgressBar, cx: &mut App) -> Task<io::Result<bool>> {
        system::update(tag.into(), progress, cx)
    }

    /// `RemoveByTagAsync`.
    pub fn remove(tag: impl Into<SharedString>, cx: &mut App) -> Task<io::Result<()>> {
        system::remove(tag.into(), cx)
    }
}

/// As AppNotificationBuilder writes them: `key=value;key=value`, with `%`, `;`
/// and `=` escaped.
#[cfg_attr(not(any(windows, target_family = "wasm")), allow(dead_code))]
fn encode(arguments: &[(SharedString, SharedString)]) -> String {
    let escape = |text: &str| text.replace('%', "%25").replace(';', "%3B").replace('=', "%3D");
    let pair = |(key, value): &(SharedString, SharedString)| {
        if value.is_empty() { escape(key) } else { format!("{}={}", escape(key), escape(value)) }
    };
    arguments.iter().map(pair).collect::<Vec<_>>().join(";")
}

#[cfg_attr(not(any(windows, target_family = "wasm")), allow(dead_code))]
fn decode(arguments: &str) -> BTreeMap<String, String> {
    let text = |text: &str| text.replace("%3B", ";").replace("%3D", "=").replace("%25", "%");
    let pairs = arguments.split(';').filter(|pair| !pair.is_empty());
    pairs.map(|pair| pair.split_once('=').unwrap_or((pair, ""))).map(|(key, value)| (text(key), text(value))).collect()
}

#[cfg(windows)]
mod system {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Mutex;

    use gpui_kit::SvgRenderer;
    use web_time::UNIX_EPOCH;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::{IPropertyValue, TypedEventHandler};
    use windows::UI::Notifications::{
        NotificationData, NotificationSetting, NotificationUpdateResult, ToastActivatedEventArgs, ToastDismissalReason, ToastDismissedEventArgs,
        ToastNotification, ToastNotificationManager, ToastNotifier,
    };
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::core::{HSTRING, IInspectable, Interface as _};

    use super::*;
    use crate::shell::{Registered, files};

    // a toast's events stop when its last reference goes
    static SHOWN: Mutex<Option<HashMap<String, ToastNotification>>> = Mutex::new(None);

    fn shown<R>(f: impl FnOnce(&mut HashMap<String, ToastNotification>) -> R) -> R {
        f(SHOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
    }

    fn app(cx: &App) -> io::Result<Option<Registered>> {
        let app = cx.try_global::<Registered>().cloned();
        if app.is_none() && !files::packaged() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "call gpui_kit_winui::register_app before showing notifications"));
        }
        Ok(app.filter(|_| !files::packaged()))
    }

    fn notifier(app: &Option<Registered>) -> io::Result<ToastNotifier> {
        Ok(match app {
            Some(app) => ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app.id.as_ref()))?,
            None => ToastNotificationManager::CreateToastNotifier()?,
        })
    }

    /// The name and logo at the top of the notification.
    fn register(app: &Registered, svg: SvgRenderer) -> io::Result<()> {
        let key = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{}", app.id));
        let set = |name: &str, value: &str| {
            let value = HSTRING::from(value);
            // SAFETY: the strings outlive the call, and the size counts the closing zero
            unsafe {
                RegSetKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(name), REG_SZ.0, Some(value.as_ptr().cast()), (value.len() as u32 + 1) * 2)
            }
            .ok()
        };
        set("DisplayName", &app.name)?;
        if let Some(logo) = &app.logo {
            set("IconUri", &files::picture(&app.id, logo, svg)?.to_string_lossy())?;
        }
        Ok(())
    }

    // toast calls cross processes: off the main thread, no window waits for them
    pub(super) fn show(content: Content, clicks: UnboundedSender<AppNotificationActivated>, cx: &mut App) -> Task<io::Result<()>> {
        let app = app(cx);
        let svg = cx.svg_renderer();
        cx.background_executor().spawn(async move {
            let app = app?;
            if let Some(app) = &app {
                register(app, svg.clone())?;
            }
            let notifier = notifier(&app)?;
            // an app Windows hasn't seen yet has no setting
            if notifier.Setting().is_ok_and(|setting| setting != NotificationSetting::Enabled) {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "notifications are turned off in Windows Settings"));
            }
            let folder = app.map_or_else(|| "Notifications".into(), |app| app.id);
            let document = XmlDocument::new()?;
            document.LoadXml(&xml(&content, |image| Ok(uri(&files::picture(&folder, image, svg.clone())?)))?.into())?;
            let toast = ToastNotification::CreateToastNotification(&document)?;
            let tag = content.tag.to_string();
            toast.SetTag(&HSTRING::from(&tag))?;
            if let Some(progress) = &content.progress {
                toast.SetData(&data(progress)?)?;
            }
            let of = tag.clone();
            toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, args| {
                clicks.unbounded_send(args.as_ref().and_then(|args| activated(args).ok()).unwrap_or_default()).ok();
                shown(|toasts| toasts.remove(&of));
                Ok(())
            }))?;
            let of = tag.clone();
            toast.Dismissed(&TypedEventHandler::<ToastNotification, ToastDismissedEventArgs>::new(move |_, args| {
                // one that timed out waits in the notification centre
                if args.as_ref().is_some_and(|args| args.Reason().is_ok_and(|reason| reason != ToastDismissalReason::TimedOut)) {
                    shown(|toasts| toasts.remove(&of));
                }
                Ok(())
            }))?;
            shown(|toasts| toasts.insert(tag, toast.clone()));
            Ok(notifier.Show(&toast)?)
        })
    }

    pub(super) fn update(tag: SharedString, progress: AppNotificationProgressBar, cx: &mut App) -> Task<io::Result<bool>> {
        let app = app(cx);
        cx.background_executor().spawn(async move {
            let result = notifier(&app?)?.UpdateWithTag(&data(&progress)?, &HSTRING::from(tag.as_ref()))?;
            Ok(result == NotificationUpdateResult::Succeeded)
        })
    }

    pub(super) fn remove(tag: SharedString, cx: &mut App) -> Task<io::Result<()>> {
        let app = app(cx);
        cx.background_executor().spawn(async move {
            shown(|toasts| toasts.remove(tag.as_ref()));
            let (history, tag) = (ToastNotificationManager::History()?, HSTRING::from(tag.as_ref()));
            match app? {
                Some(app) => history.RemoveGroupedTagWithId(&tag, &HSTRING::new(), &HSTRING::from(app.id.as_ref()))?,
                None => history.Remove(&tag)?,
            }
            Ok(())
        })
    }

    fn activated(args: &IInspectable) -> windows::core::Result<AppNotificationActivated> {
        let args: ToastActivatedEventArgs = args.cast()?;
        let mut user_input = BTreeMap::new();
        for input in args.UserInput()? {
            let value: IPropertyValue = input.Value()?.cast()?;
            user_input.insert(input.Key()?.to_string(), value.GetString()?.to_string());
        }
        Ok(AppNotificationActivated { arguments: decode(&args.Arguments()?.to_string()), user_input })
    }

    fn data(progress: &AppNotificationProgressBar) -> windows::core::Result<NotificationData> {
        let data = NotificationData::new()?;
        let values = data.Values()?;
        let value = progress.value.map_or_else(|| "indeterminate".into(), |value| value.to_string());
        for (key, value) in [
            ("progressTitle", progress.title.as_ref()),
            ("progressStatus", &progress.status),
            ("progressValue", &value),
            ("progressValueString", &progress.percentage()),
        ] {
            values.Insert(&key.into(), &value.into())?;
        }
        Ok(data)
    }

    fn uri(path: &Path) -> String {
        let path = path.to_string_lossy().replace('\\', "/");
        format!("file:///{}", path.replace('%', "%25").replace(' ', "%20").replace('#', "%23"))
    }

    pub(super) fn xml(content: &Content, picture: impl Fn(&Image) -> io::Result<String>) -> io::Result<String> {
        let escape = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        let title = |title: &str| if title.is_empty() { String::new() } else { format!(r#" title="{}""#, escape(title)) };
        let mut binding = String::new();
        for text in &content.texts {
            binding += &format!("<text>{}</text>", escape(text));
        }
        if let Some(text) = &content.attribution {
            binding += &format!(r#"<text placement="attribution">{}</text>"#, escape(text));
        }
        if let Some((image, crop)) = &content.logo {
            let crop = if *crop == AppNotificationImageCrop::Circle { r#" hint-crop="circle""# } else { "" };
            binding += &format!(r#"<image placement="appLogoOverride" src="{}"{crop}/>"#, escape(&picture(image)?));
        }
        if let Some(image) = &content.hero {
            binding += &format!(r#"<image placement="hero" src="{}"/>"#, escape(&picture(image)?));
        }
        if let Some(progress) = &content.progress {
            let title = if progress.title.is_empty() { "" } else { r#" title="{progressTitle}""# };
            binding += &format!(
                r#"<progress{title} value="{{progressValue}}" valueStringOverride="{{progressValueString}}" status="{{progressStatus}}"/>"#
            );
        }
        let mut actions = String::new();
        for input in &content.inputs {
            actions += &match input {
                Input::Text { id, title: header, placeholder } => {
                    format!(r#"<input id="{}" type="text" placeHolderContent="{}"{}/>"#, escape(id), escape(placeholder), title(header))
                }
                Input::Combo(combo) => {
                    let selected = combo.selected.iter().map(|id| format!(r#" defaultInput="{}""#, escape(id))).collect::<String>();
                    let items = combo.items.iter().map(|(id, content)| format!(r#"<selection id="{}" content="{}"/>"#, escape(id), escape(content)));
                    let items = items.collect::<String>();
                    format!(r#"<input id="{}" type="selection"{}{selected}>{items}</input>"#, escape(&combo.id), title(&combo.title))
                }
            };
        }
        for button in &content.buttons {
            actions += &format!(r#"<action content="{}" arguments="{}"/>"#, escape(&button.content), escape(&encode(&button.arguments)));
        }
        if !actions.is_empty() {
            actions = format!("<actions>{actions}</actions>");
        }
        let audio = match content.audio {
            None => String::new(),
            Some(Audio::Muted) => r#"<audio silent="true"/>"#.into(),
            Some(Audio::Event(event)) => {
                let name = match event {
                    AppNotificationSoundEvent::Alarm => "Looping.Alarm".into(),
                    AppNotificationSoundEvent::Call => "Looping.Call".into(),
                    event => format!("{event:?}"),
                };
                format!(r#"<audio src="ms-winsoundevent:Notification.{name}"/>"#)
            }
        };
        let time = content.time_stamp.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        let time = time.and_then(|at| jiff::Timestamp::from_second(at.as_secs() as i64).ok());
        let time = time.map_or_else(String::new, |at| format!(r#" displayTimestamp="{at}""#));
        Ok(format!(
            r#"<toast launch="{}"{time}><visual><binding template="ToastGeneric">{binding}</binding></visual>{actions}{audio}</toast>"#,
            escape(&encode(&content.arguments))
        ))
    }
}

#[cfg(target_family = "wasm")]
mod system {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use gpui_kit::ImageFormat;
    use js_sys::{Array, Object, Reflect, Uint8Array};
    use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        Blob, BlobPropertyBag, MessageEvent, Notification, NotificationOptions, NotificationPermission, ServiceWorkerRegistration, Url,
    };
    use web_time::UNIX_EPOCH;

    use super::*;

    struct Shown {
        content: Content,
        clicks: UnboundedSender<AppNotificationActivated>,
        // without a service worker the page holds it, and hears its clicks
        page: Option<(Notification, Closure<dyn FnMut()>)>,
    }

    thread_local! {
        static SHOWN: RefCell<HashMap<String, Shown>> = RefCell::default();
        static LISTENS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    fn error(value: JsValue) -> io::Error {
        let message = Reflect::get(&value, &"message".into()).ok().and_then(|m| m.as_string());
        io::Error::other(message.unwrap_or_else(|| format!("{value:?}")))
    }

    fn data_url(image: &Image) -> io::Result<String> {
        let options = BlobPropertyBag::new();
        options.set_type(match image.format {
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Svg => "image/svg+xml",
            _ => "image/png",
        });
        let parts = Array::of1(&Uint8Array::from(image.bytes.as_slice()));
        let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(error)?;
        Url::create_object_url_with_blob(&blob).map_err(error)
    }

    async fn allowed() -> io::Result<()> {
        let window = web_sys::window().ok_or(io::ErrorKind::Unsupported)?;
        if !window.is_secure_context() {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "browsers only show notifications for https pages"));
        }
        if !Reflect::has(&window, &"Notification".into()).unwrap_or(false) {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "this browser has no notifications for web pages"));
        }
        if Notification::permission() == NotificationPermission::Default {
            JsFuture::from(Notification::request_permission().map_err(error)?).await.map_err(error)?;
        }
        if Notification::permission() != NotificationPermission::Granted {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the browser blocks notifications from this page"));
        }
        Ok(())
    }

    async fn worker() -> Option<ServiceWorkerRegistration> {
        let navigator = web_sys::window()?.navigator();
        // private windows may have none
        if !Reflect::get(&navigator, &"serviceWorker".into()).is_ok_and(|found| found.is_object()) {
            return None;
        }
        let container = navigator.service_worker();
        let found: ServiceWorkerRegistration = JsFuture::from(container.get_registration()).await.ok()?.dyn_into().ok()?;
        found.active()?;
        if !LISTENS.replace(true) {
            let listener = Closure::<dyn FnMut(MessageEvent)>::new(|event: MessageEvent| {
                let field = |name: &str| Reflect::get(&event.data(), &name.into()).ok().and_then(|value| value.as_string());
                let (Some(tag), Some(action)) = (field("appNotification"), field("action")) else { return };
                clicked(&tag, action.parse().ok());
            });
            container.add_event_listener_with_callback("message", listener.as_ref().unchecked_ref()).ok()?;
            listener.forget();
        }
        Some(found)
    }

    /// `button` is the number of the button, if it was one.
    fn clicked(tag: &str, button: Option<usize>) {
        SHOWN.with_borrow_mut(|shown| {
            let Some(shown) = shown.remove(tag) else { return };
            let arguments = button.and_then(|i| shown.content.buttons.get(i)).map_or(&shown.content.arguments, |button| &button.arguments);
            shown.clicks.unbounded_send(AppNotificationActivated { arguments: decode(&encode(arguments)), user_input: BTreeMap::new() }).ok();
        });
    }

    async fn put(content: Content, clicks: UnboundedSender<AppNotificationActivated>) -> io::Result<()> {
        let title = content.texts.first().cloned().unwrap_or_default();
        let mut lines: Vec<String> = content.texts.iter().skip(1).map(|text| text.to_string()).collect();
        if let Some(progress) = &content.progress {
            let parts = [progress.title.clone(), progress.percentage(), progress.status.clone()];
            lines.push(parts.iter().filter(|part| !part.is_empty()).map(|part| part.as_ref()).collect::<Vec<_>>().join("  "));
        }
        lines.extend(content.attribution.iter().map(|text| text.to_string()));
        let options = NotificationOptions::new();
        options.set_tag(&content.tag);
        options.set_body(&lines.join("\n"));
        options.set_silent(Some(matches!(content.audio, Some(Audio::Muted))));
        let set = |name: &str, value: &JsValue| Reflect::set(&options, &name.into(), value).map(drop).map_err(error);
        let mut pictures = Vec::new();
        if let Some((image, _)) = &content.logo {
            pictures.push(("icon", data_url(image)?));
        }
        if let Some(image) = &content.hero {
            pictures.push(("image", data_url(image)?));
        }
        for (name, url) in &pictures {
            set(name, &url.into())?;
        }
        if let Some(at) = content.time_stamp.and_then(|at| at.duration_since(UNIX_EPOCH).ok()) {
            set("timestamp", &(at.as_millis() as f64).into())?;
        }
        let tag = content.tag.to_string();
        let page = if let Some(worker) = worker().await {
            let actions = content.buttons.iter().enumerate().map(|(i, button)| {
                let action = Object::new();
                Reflect::set(&action, &"action".into(), &i.to_string().into()).ok();
                Reflect::set(&action, &"title".into(), &button.content.as_ref().into()).ok();
                action
            });
            set("actions", &actions.collect::<Array>())?;
            JsFuture::from(worker.show_notification_with_options(&title, &options).map_err(error)?).await.map_err(error)?;
            None
        } else {
            let notification = Notification::new_with_options(&title, &options).map_err(error)?;
            let (of, shown) = (tag.clone(), notification.clone());
            let listener = Closure::<dyn FnMut()>::new(move || {
                web_sys::window().map(|window| window.focus());
                shown.close();
                // it drops this very closure
                let of = of.clone();
                wasm_bindgen_futures::spawn_local(async move { clicked(&of, None) });
            });
            notification.set_onclick(Some(listener.as_ref().unchecked_ref()));
            Some((notification, listener))
        };
        SHOWN.with_borrow_mut(|shown| shown.insert(tag, Shown { content, clicks, page }));
        // the browser fetches them after the call
        wasm_bindgen_futures::spawn_local(async move {
            let wait = js_sys::Promise::new(&mut |done, _| {
                web_sys::window().map(|window| window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, 30_000));
            });
            JsFuture::from(wait).await.ok();
            for (_, url) in pictures {
                Url::revoke_object_url(&url).ok();
            }
        });
        Ok(())
    }

    pub(super) fn show(content: Content, clicks: UnboundedSender<AppNotificationActivated>, cx: &mut App) -> Task<io::Result<()>> {
        cx.foreground_executor().spawn(async move {
            allowed().await?;
            put(content, clicks).await
        })
    }

    pub(super) fn update(tag: SharedString, progress: AppNotificationProgressBar, cx: &mut App) -> Task<io::Result<bool>> {
        let found = SHOWN.with_borrow_mut(|shown| shown.remove(tag.as_ref()));
        cx.foreground_executor().spawn(async move {
            let Some(Shown { mut content, clicks, page }) = found else { return Ok(false) };
            // the one that takes its place mustn't make a sound again
            content.progress = Some(progress);
            content.audio = Some(Audio::Muted);
            put(content, clicks).await?;
            drop(page);
            Ok(true)
        })
    }

    pub(super) fn remove(tag: SharedString, cx: &mut App) -> Task<io::Result<()>> {
        let found = SHOWN.with_borrow_mut(|shown| shown.remove(tag.as_ref()));
        cx.foreground_executor().spawn(async move {
            if let Some((notification, _)) = found.and_then(|shown| shown.page) {
                notification.close();
            } else if let Some(worker) = worker().await {
                let shown: Array = JsFuture::from(worker.get_notifications().map_err(error)?).await.map_err(error)?.unchecked_into();
                for notification in shown.iter().map(|n| n.unchecked_into::<Notification>()).filter(|n| n.tag().as_deref() == Some(tag.as_ref())) {
                    notification.close();
                }
            }
            Ok(())
        })
    }
}

#[cfg(not(any(windows, target_family = "wasm")))]
mod system {
    use super::*;

    /// gpui's own notifications: the texts and buttons.
    pub(super) fn show(content: Content, clicks: UnboundedSender<AppNotificationActivated>, cx: &mut App) -> Task<io::Result<()>> {
        let (title, body) = (content.texts.first().cloned().unwrap_or_default(), content.texts.iter().skip(1).map(|t| t.as_ref()).collect::<Vec<_>>());
        drop(clicks);
        cx.show_system_notification(gpui_kit::SystemNotification {
            tag: content.tag,
            title,
            body: body.join("\n").into(),
            actions: Vec::new(),
        });
        Task::ready(Ok(()))
    }

    pub(super) fn update(_: SharedString, _: AppNotificationProgressBar, _: &mut App) -> Task<io::Result<bool>> {
        Task::ready(Ok(false))
    }

    pub(super) fn remove(tag: SharedString, cx: &mut App) -> Task<io::Result<()>> {
        let _ = cx.dismiss_system_notification(&tag);
        Task::ready(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_survive_the_way_there_and_back() {
        let arguments = [("action".into(), "a=b;c%3B".into()), ("flag".into(), "".into())];
        let text = encode(&arguments);
        assert_eq!(text, "action=a%3Db%3Bc%253B;flag");
        let back = decode(&text);
        assert_eq!((back["action"].as_str(), back["flag"].as_str()), ("a=b;c%3B", ""));
    }

    #[cfg(windows)]
    #[test]
    fn windows_reads_the_notification() {
        let notification = AppNotification::new()
            .text("5 < 6 & \"quotes\"")
            .argument("page", "Home")
            .attribution_text("by")
            .hero_image(Arc::new(Image::empty()))
            .combo_box(AppNotificationComboBox::new("mood").item("1", "Bad").item("2", "Good").selected_item("2"))
            .text_box("comment", "Say something", "")
            .button(AppNotificationButton::new("Send").argument("action", "send"))
            .progress_bar(AppNotificationProgressBar::new("Copying").value(0.5))
            .audio_event(AppNotificationSoundEvent::Alarm)
            .time_stamp(web_time::UNIX_EPOCH + std::time::Duration::from_secs(60));
        let xml = system::xml(&notification.content, |_| Ok("file:///a%20b.png".into())).unwrap();
        for part in [
            r#"<toast launch="page=Home" displayTimestamp="1970-01-01T00:01:00Z">"#,
            "<text>5 &lt; 6 &amp; &quot;quotes&quot;</text>",
            r#"<input id="mood" type="selection" defaultInput="2"><selection id="1" content="Bad"/>"#,
            r#"<action content="Send" arguments="action=send"/>"#,
            r#"valueStringOverride="{progressValueString}""#,
            "Notification.Looping.Alarm",
        ] {
            assert!(xml.contains(part), "{part} in {xml}");
        }
        windows::Data::Xml::Dom::XmlDocument::new().unwrap().LoadXml(&xml.into()).unwrap();
        assert_eq!(AppNotificationProgressBar::new("").value(0.6).percentage(), "60%");
    }
}
