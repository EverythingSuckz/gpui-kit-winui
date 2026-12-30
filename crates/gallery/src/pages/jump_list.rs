//! WinUI Gallery's JumpList page.
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, px};
use gpui_kit_winui::zoom::div;
use gpui_kit_winui::{Button, ButtonVariants as _, InfoBar, InfoBarSeverity, JumpList, JumpListItem};

use crate::{Gallery, body, logo, sample};

const TASKS: &str = "Tasks are items without a group name. They appear in the built-in 'Tasks' section at the bottom of the jump list. Use tasks for common app-wide actions that are always relevant, such as composing a new message or opening settings. Each task launches the app with a specific argument string that your app can handle on startup.";
const GROUPS: &str = "Custom groups let you organize jump list items into named sections. Give items a group name and all items sharing the same one will appear together under that heading. This is useful for grouping related items like recent projects, pinned documents, or user-defined categories.";

/// State the page's samples keep between frames.
#[derive(Default)]
pub(crate) struct State {
    tasks: bool,
    group: bool,
    /// Below the buttons of the sample it belongs to.
    said: Option<(usize, SharedString)>,
}

impl Gallery {
    fn save_jump_list(&mut self, i: usize, done: &'static str, cx: &mut Context<Self>) {
        let item = |arguments: &'static str, name: &'static str, description: &'static str| {
            JumpListItem::new(arguments, name).description(description).logo(logo())
        };
        let tasks = [item("/compose", "New Message", "Compose a new message"), item("/search", "Search", "Search for items")];
        let projects = [item("/project-alpha", "Project Alpha", "Open Project Alpha"), item("/project-beta", "Project Beta", "Open Project Beta")];
        let list = JumpList::new()
            .items(tasks.into_iter().filter(|_| self.jump_list.tasks))
            .items(projects.map(|item| item.group_name("Projects")).into_iter().filter(|_| self.jump_list.group));
        // tests click everything, and the list would be a real one
        if cfg!(test) {
            return;
        }
        let saved = list.save(cx);
        cx.spawn(async move |this, cx| {
            let said = match saved.await {
                Ok(()) => done.into(),
                Err(error) => format!("{error}.").into(),
            };
            this.update(cx, |g, cx| {
                g.jump_list.said = Some((i, said));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn jump_list_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let button = |id: &'static str, label: &'static str, run: fn(&mut Gallery, &mut Context<Gallery>)| {
            let this = this.clone();
            Button::new(id).label(label).disabled(!cfg!(windows)).on_click(move |_, _, cx| {
                this.update(cx, run).ok();
            })
        };
        let said = &self.jump_list.said;
        let example = |i: usize, text: &'static str| {
            let said = said.as_ref().filter(|(of, _)| *of == i).map(|(_, said)| body(said.clone()).max_w_full());
            move |buttons: gpui_kit_winui::zoom::Div| {
                div().flex_1().min_w_0().flex().flex_col().items_start().gap(px(8.)).child(body(text).max_w_full()).child(buttons).children(said)
            }
        };
        let note = InfoBar::new("jump-note").closable(false).map(|note| {
            if cfg!(windows) {
                note.title("No package needed").message("The list belongs to the app's taskbar button, so it works for apps without a package (MSIX) too. WinUI's needs one.")
            } else {
                note.severity(InfoBarSeverity::Warning)
                    .title("Jump lists need Windows")
                    .message("A web page can't add anything to a taskbar menu while it runs. Try this page in the gallery for Windows.")
            }
        });
        let row = || div().flex().flex_wrap().gap(px(8.));
        let tasks = example(0, TASKS)(
            row()
                .child(
                    button("jump-tasks", "Add sample tasks", |g, cx| {
                        g.jump_list.tasks = true;
                        g.save_jump_list(0, "Tasks added.", cx);
                    })
                    .accent(),
                )
                .child(button("jump-clear", "Clear all items", |g, cx| {
                    (g.jump_list.tasks, g.jump_list.group) = (false, false);
                    g.save_jump_list(0, "The jump list is empty.", cx);
                })),
        );
        let group = example(1, GROUPS)(row().child(button("jump-group", "Add custom group items", |g, cx| {
            g.jump_list.group = true;
            g.save_jump_list(1, "Group added.", cx);
        })));
        let hint = "Right-click the gallery's taskbar button to see its jump list. Windows keeps the list after the gallery has closed, so clear it here when you're done.";
        let head = div().mt(px(10.)).flex().flex_col().gap(px(12.)).child(note).children(cfg!(windows).then(|| body(hint).max_w_full()));
        vec![
            head.into_any_element(),
            self.example("jump-tasks", sample(include_str!("../../samples/JumpListTasks.txt"), &[]), tasks, None, None, cx),
            self.example("jump-group", sample(include_str!("../../samples/JumpListGroup.txt"), &[]), group, None, None, cx),
        ]
    }
}
