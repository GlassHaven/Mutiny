#![cfg(unix)]
//! The tab context-menu actions must actually fire. A menu item that renders
//! but does nothing is worse than no menu, and a screenshot cannot tell the
//! difference, so this drives the real gio actions rather than the mouse.
//!
//! Needs GTK; skips without a display. One test function because GTK needs a
//! single thread.

use std::rc::Rc;

use gtk4::prelude::*;
use mutiny::app::AppController;
use mutiny::config::Overrides;

fn settle(ctrl: &Rc<AppController>, rounds: usize) {
    for _ in 0..rounds {
        ctrl.poll_once();
        while gtk4::glib::MainContext::default().iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Collects the visible text of the menu items GTK actually built.
///
/// GtkModelButton is not a GtkButton in GTK4 and does not expose its action
/// publicly, so a test cannot click it through the public API. What it CAN
/// check is that the model produced real item widgets with the right labels,
/// which is the half a model-only test misses. The other half, that the menu
/// keeps its widget path so those items can resolve their actions, is the
/// parented-after-popdown assertion in the test below.
fn rendered_menu_items(pop: &gtk4::PopoverMenu) -> Vec<String> {
    fn label_of(w: &gtk4::Widget) -> Option<String> {
        if let Some(l) = w.downcast_ref::<gtk4::Label>() {
            return Some(l.text().to_string());
        }
        let mut c = w.first_child();
        while let Some(ch) = c {
            if let Some(found) = label_of(&ch) {
                return Some(found);
            }
            c = ch.next_sibling();
        }
        None
    }
    fn walk(w: &gtk4::Widget, out: &mut Vec<String>) {
        if w.type_().name() == "GtkModelButton"
            && let Some(text) = label_of(w)
        {
            out.push(text);
        }
        let mut c = w.first_child();
        while let Some(ch) = c {
            walk(&ch, out);
            c = ch.next_sibling();
        }
    }
    let mut out = Vec::new();
    walk(pop.upcast_ref::<gtk4::Widget>(), &mut out);
    out
}

#[test]
fn tab_targeted_actions_fire_and_a_rename_dialog_opens() {
    if !mutiny::sys::init_gtk_for_test() {
        eprintln!("skipping: no display (CI runs under Xvfb)");
        return;
    }
    let dir = std::env::temp_dir().join(format!("mutiny-tabact-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // A fake tmux so the pane can be "attached" without a real server.
    let fake = dir.join("fake-tmux");
    let rename_log = dir.join("rename.log");
    // When exec'd as an attach it must stay alive, or the pane exits and the
    // tab vanishes before the action can be driven. Lists both `alpha` and an
    // existing session `taken` so duplicate-name validation can be exercised.
    std::fs::write(
        &fake,
        format!(
            r#"#!/bin/sh
case "$1" in
  new-session) exec sleep 60 ;;
  rename-session)
    printf '%s\n' "$*" >> {log:?}
    exit 0
    ;;
  *)
    printf 'alpha\t1\t0\t1\t/x\n'
    printf 'taken\t1\t0\t0\t/x\n'
    ;;
esac
"#,
            log = rename_log.display().to_string(),
        ),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(
        dir.join("config.toml"),
        format!(
            concat!(
                "[sessions]\n",
                "tmux_program = {:?}\n",
                "zellij_program = \"/nonexistent-zellij\"\n",
                "ssh_program = \"/nonexistent-ssh\"\n",
                "preferred = \"none\"\n",
                "refresh_interval_s = 0\n",
            ),
            fake.display().to_string()
        ),
    )
    .unwrap();

    let app = gtk4::Application::new(
        Some("dev.mutiny.tabact.test"),
        gtk4::gio::ApplicationFlags::NON_UNIQUE,
    );
    app.register(gtk4::gio::Cancellable::NONE)
        .expect("register");
    let ctrl = AppController::with_config(
        Some((String::from("/bin/sh"), Vec::new())),
        dir.join("audit.jsonl"),
        dir.join("config.toml"),
        Overrides::default(),
    );
    ctrl.attach_gtk_app(&app);
    let (w, t_plain, _p) = ctrl.create_window(None).expect("window");
    let (_w, t_attached, p_attached) = ctrl
        .open_session(
            mutiny::mux::MuxKind::Tmux,
            "alpha",
            None,
            mutiny::mux::SessionMode::Tab,
            Some(w),
            None,
        )
        .expect("attach");
    settle(&ctrl, 12);
    let window = ctrl.ui_window(w).expect("view");
    let gtk_win = window.gtk_window();

    // The menu must be parented to the WINDOW and stay parented after it
    // closes. Parenting it to a tab button and unparenting on `closed` broke
    // every item, because GTK emits `closed` before activating the action.
    let menu = window.tab_menu();
    assert_eq!(
        menu.parent(),
        Some(gtk_win.clone().upcast::<gtk4::Widget>()),
        "the tab menu must be parented to the window, not a tab button"
    );
    menu.popup();
    settle(&ctrl, 6);
    menu.popdown();
    settle(&ctrl, 6);
    assert!(
        menu.parent().is_some(),
        "the menu must stay parented after closing, or its actions cannot resolve"
    );

    // The model must produce REAL item widgets with the right labels. A
    // model-only test cannot see whether GTK actually built them.
    let model = mutiny::action::build_tab_menu_model(true, t_attached.0);
    menu.set_menu_model(Some(&model));
    menu.popup();
    settle(&ctrl, 12);
    let rendered = rendered_menu_items(&menu);
    for expected in [
        "Hand Off Session to Haven",
        "Rename Session…",
        "Copy Session Name",
        "Close Tab (session keeps running)",
        "Move to New Window",
        "End Session…",
    ] {
        assert!(
            rendered.iter().any(|r| r == expected),
            "GTK must build a real item for {expected:?}, got {rendered:?}"
        );
    }
    menu.popdown();
    settle(&ctrl, 6);

    // And a plain shell tab must render plain "Close Tab", never claiming a
    // session keeps running.
    let plain_model = mutiny::action::build_tab_menu_model(false, t_plain.0);
    menu.set_menu_model(Some(&plain_model));
    menu.popup();
    settle(&ctrl, 12);
    let plain_rendered = rendered_menu_items(&menu);
    assert!(
        plain_rendered.iter().any(|r| r == "Close Tab"),
        "plain tab must render Close Tab, got {plain_rendered:?}"
    );
    assert!(
        !plain_rendered.iter().any(|r| r.contains("keeps running")),
        "plain tab must not claim a session keeps running, got {plain_rendered:?}"
    );
    menu.popdown();
    settle(&ctrl, 6);

    // Rename on an attached tab must open a dialog window, reject duplicate
    // local session names inline without closing, and apply a valid rename once.
    fn find_widget<T: IsA<gtk4::Widget>>(root: &gtk4::Widget) -> Option<T> {
        if let Ok(found) = root.clone().downcast::<T>() {
            return Some(found);
        }
        let mut child = root.first_child();
        while let Some(c) = child {
            if let Some(found) = find_widget::<T>(&c) {
                return Some(found);
            }
            child = c.next_sibling();
        }
        None
    }
    fn find_error_label(root: &gtk4::Widget) -> Option<gtk4::Label> {
        if let Some(lbl) = root.downcast_ref::<gtk4::Label>()
            && lbl.has_css_class("error")
        {
            return Some(lbl.clone());
        }
        let mut child = root.first_child();
        while let Some(c) = child {
            if let Some(found) = find_error_label(&c) {
                return Some(found);
            }
            child = c.next_sibling();
        }
        None
    }

    let before = gtk4::Window::toplevels().n_items();
    gtk4::prelude::WidgetExt::activate_action(
        &gtk_win,
        "win.rename-session-tab",
        Some(&gtk4::glib::Variant::from(t_attached.0)),
    )
    .expect("the action must exist and activate");
    settle(&ctrl, 12);
    let after = gtk4::Window::toplevels().n_items();
    assert!(
        after > before,
        "the rename action must open a dialog: toplevels {before} -> {after}"
    );
    let rename_dialog = (0..gtk4::Window::toplevels().n_items())
        .filter_map(|i| {
            gtk4::Window::toplevels()
                .item(i)
                .and_downcast::<gtk4::Window>()
        })
        .find(|w| w.title().as_deref() == Some("Rename Session"))
        .expect("the dialog must be titled Rename Session");
    let entry = find_widget::<gtk4::Entry>(rename_dialog.upcast_ref())
        .expect("rename dialog must contain a GtkEntry");
    let err_label = find_error_label(rename_dialog.upcast_ref())
        .expect("rename dialog must contain an inline .error label");
    assert_eq!(entry.text().as_str(), "alpha");
    assert!(!err_label.is_visible());

    // Entering an existing local session name (`taken`) keeps the dialog open
    // and surfaces an inline error without calling tmux rename-session.
    entry.set_text("taken");
    entry.emit_by_name::<()>("activate", &[]);
    settle(&ctrl, 10);
    assert!(
        rename_dialog.is_visible(),
        "duplicate session name must keep Rename dialog open"
    );
    assert!(
        err_label.is_visible() && err_label.text().contains("already exists"),
        "duplicate session name must display inline error, got visible={} text={:?}",
        err_label.is_visible(),
        err_label.text()
    );
    assert!(
        !rename_log.exists(),
        "duplicate rename must not invoke tmux rename-session"
    );

    // Editing clears the inline error; submitting a free name closes the dialog,
    // invokes tmux rename-session once, and updates the pane's session name.
    entry.set_text("  renamed-alpha  ");
    settle(&ctrl, 4);
    assert!(
        !err_label.is_visible(),
        "typing a new name must clear the inline error"
    );
    entry.emit_by_name::<()>("activate", &[]);
    settle(&ctrl, 24);
    assert!(
        !rename_dialog.is_visible(),
        "valid rename must close the Rename dialog"
    );
    let log_text = std::fs::read_to_string(&rename_log).expect("rename-session must have run");
    let lines: Vec<&str> = log_text.lines().collect();
    assert_eq!(
        lines,
        vec!["rename-session -t alpha renamed-alpha"],
        "rename-session must run once with trimmed name, got {lines:?}"
    );
    let renamed = ctrl
        .workspace
        .borrow()
        .pane(p_attached)
        .and_then(|e| e.mux_session().map(|s| s.name.clone()));
    assert_eq!(
        renamed.as_deref(),
        Some("renamed-alpha"),
        "pane mux_session name must update after rename"
    );

    // Rename on a PLAIN tab must do nothing: there is no session to rename.
    let before = gtk4::Window::toplevels().n_items();
    gtk4::prelude::WidgetExt::activate_action(
        &gtk_win,
        "win.rename-session-tab",
        Some(&gtk4::glib::Variant::from(t_plain.0)),
    )
    .expect("the action must exist and activate");
    settle(&ctrl, 8);
    assert_eq!(
        gtk4::Window::toplevels().n_items(),
        before,
        "a plain tab has no session to rename"
    );

    // New Session opens its dialog too.
    let before = gtk4::Window::toplevels().n_items();
    gtk4::prelude::WidgetExt::activate_action(&gtk_win, "win.new-session", None)
        .expect("the action must exist and activate");
    settle(&ctrl, 10);
    assert!(
        gtk4::Window::toplevels().n_items() > before,
        "new-session must open a dialog"
    );
    for i in 0..gtk4::Window::toplevels().n_items() {
        if let Some(w) = gtk4::Window::toplevels()
            .item(i)
            .and_downcast::<gtk4::Window>()
            && w.title().as_deref() == Some("New Session")
        {
            w.close();
        }
    }
    settle(&ctrl, 8);

    // End Session must open a CONFIRMATION, not act immediately, and the
    // default button must be the safe one so Enter cannot destroy anything.
    let before = gtk4::Window::toplevels().n_items();
    gtk4::prelude::WidgetExt::activate_action(
        &gtk_win,
        "win.end-session-tab",
        Some(&gtk4::glib::Variant::from(t_attached.0)),
    )
    .expect("the end action must exist");
    settle(&ctrl, 12);
    assert!(
        gtk4::Window::toplevels().n_items() > before,
        "End Session must ask first"
    );
    let confirm = (0..gtk4::Window::toplevels().n_items())
        .filter_map(|i| {
            gtk4::Window::toplevels()
                .item(i)
                .and_downcast::<gtk4::Window>()
        })
        .find(|w| w.title().as_deref() == Some("End Session"))
        .expect("a dialog titled End Session");
    assert_eq!(
        confirm
            .default_widget()
            .and_then(|w| w.downcast::<gtk4::Button>().ok())
            .and_then(|b| b.label()),
        Some("Keep It Running".into()),
        "the safe choice must be the default"
    );
    confirm.close();
    settle(&ctrl, 8);

    // Hand off session to Haven on an attached tab when no Haven limb is paired
    // yet must never silently do nothing: it opens Pair Haven Limb and surfaces
    // an actionable notice banner on the window.
    let before = gtk4::Window::toplevels().n_items();
    gtk4::prelude::WidgetExt::activate_action(
        &gtk_win,
        "win.handoff-session-tab",
        Some(&gtk4::glib::Variant::from(t_attached.0)),
    )
    .expect("the handoff action must exist and activate");
    settle(&ctrl, 12);
    assert!(
        gtk4::Window::toplevels().n_items() > before,
        "handoff-session-tab with no paired Haven peer must open Pair Haven Limb"
    );
    let mut closed_pair = false;
    for i in 0..gtk4::Window::toplevels().n_items() {
        if let Some(win) = gtk4::Window::toplevels()
            .item(i)
            .and_downcast::<gtk4::Window>()
            && win.title().as_deref() == Some("Pair Haven Device")
        {
            win.close();
            closed_pair = true;
        }
    }
    assert!(closed_pair, "Pair Haven Device dialog must have opened");
    let notice = ctrl
        .workspace
        .borrow()
        .window(w)
        .and_then(|wm| wm.active_pane())
        .and_then(|pid| {
            ctrl.workspace
                .borrow()
                .pane(pid)
                .and_then(|e| e.agent_notice().map(str::to_owned))
        });
    assert!(
        notice
            .as_deref()
            .is_some_and(|n| n.contains("No Haven limb is paired")),
        "window active pane must surface an unpaired Haven notice, got {notice:?}"
    );
    let active_pid = ctrl
        .workspace
        .borrow()
        .window(w)
        .and_then(|wm| wm.active_pane());
    if let Some(pid) = active_pid {
        ctrl.clear_pane_notice(pid);
    }
    settle(&ctrl, 8);

    // Hand off on an inactive plain shell tab must still surface a notice on
    // the window's active pane explaining that bare shells cannot hand off live.
    gtk4::prelude::WidgetExt::activate_action(
        &gtk_win,
        "win.handoff-session-tab",
        Some(&gtk4::glib::Variant::from(t_plain.0)),
    )
    .expect("handoff action activates on plain tab");
    settle(&ctrl, 8);
    let plain_notice = ctrl
        .workspace
        .borrow()
        .window(w)
        .and_then(|wm| wm.active_pane())
        .and_then(|pid| {
            ctrl.workspace
                .borrow()
                .pane(pid)
                .and_then(|e| e.agent_notice().map(str::to_owned))
        });
    assert!(
        plain_notice
            .as_deref()
            .is_some_and(|n| n.contains("Bare non-mux shell")),
        "right-clicking an inactive plain tab must surface notice on active pane, got {plain_notice:?}"
    );
    let active_pid = ctrl
        .workspace
        .borrow()
        .window(w)
        .and_then(|wm| wm.active_pane());
    if let Some(pid) = active_pid {
        ctrl.clear_pane_notice(pid);
    }

    // Grouping tabs renders a dropdown group chip (`Lab (2) ▾`), clicking it
    // opens the group popover, and `win.ungroup-tab-target` dissolves the group.
    fn find_button_with_class(root: &gtk4::Widget, css_class: &str) -> Option<gtk4::Button> {
        if let Some(b) = root.downcast_ref::<gtk4::Button>()
            && b.has_css_class(css_class)
        {
            return Some(b.clone());
        }
        let mut c = root.first_child();
        while let Some(ch) = c {
            if let Some(found) = find_button_with_class(&ch, css_class) {
                return Some(found);
            }
            c = ch.next_sibling();
        }
        None
    }
    fn collect_labels(root: &gtk4::Widget, out: &mut Vec<String>) {
        if let Some(l) = root.downcast_ref::<gtk4::Label>() {
            out.push(l.text().to_string());
        }
        let mut c = root.first_child();
        while let Some(ch) = c {
            collect_labels(&ch, out);
            c = ch.next_sibling();
        }
    }

    assert!(ctrl.group_tabs(t_attached, t_plain, "Lab"));
    settle(&ctrl, 10);
    let group_btn = find_button_with_class(gtk_win.upcast_ref(), "tab-group-btn")
        .expect("grouped tabs must render a .tab-group-btn dropdown chip");
    let mut chip_labels = Vec::new();
    collect_labels(group_btn.upcast_ref(), &mut chip_labels);
    assert!(
        chip_labels.iter().any(|l| l.contains("Lab (2)")),
        "group chip must show group name and count, got {chip_labels:?}"
    );
    group_btn.emit_clicked();
    settle(&ctrl, 8);
    gtk4::prelude::WidgetExt::activate_action(
        &gtk_win,
        "win.ungroup-tab-target",
        Some(&gtk4::glib::Variant::from(t_attached.0)),
    )
    .expect("ungroup-tab-target action must exist and activate");
    settle(&ctrl, 10);
    assert!(
        find_button_with_class(gtk_win.upcast_ref(), "tab-group-btn").is_none(),
        "removing one tab from a 2-tab group must dissolve the group chip"
    );

    // The toolbar groups the four split directions inside a `⊞` MenuButton.
    let mut split_menu = None;
    let mut stack = vec![gtk_win.clone().upcast::<gtk4::Widget>()];
    while let Some(w) = stack.pop() {
        if let Some(mb) = w.downcast_ref::<gtk4::MenuButton>()
            && mb.has_css_class("split-dropdown-btn")
        {
            split_menu = Some(mb.clone());
            break;
        }
        let mut c = w.first_child();
        while let Some(ch) = c {
            stack.push(ch.clone());
            c = ch.next_sibling();
        }
    }
    let split_menu = split_menu.expect("toolbar must expose a .split-dropdown-btn MenuButton");
    assert_eq!(split_menu.label().as_deref(), Some("⊞"));
    let split_pop = split_menu
        .popover()
        .expect("split MenuButton must carry a Popover");
    let mut split_labels = Vec::new();
    collect_labels(split_pop.upcast_ref(), &mut split_labels);
    for glyph in ["←", "↑", "↓", "→", "↗"] {
        assert!(
            split_labels.iter().any(|l| l.contains(glyph)),
            "split dropdown must list {glyph}, got {split_labels:?}"
        );
    }
    // Detach to Window lives inside the split dropdown, not as a separate toolbar button.
    let mut toolbar_detach_btn = false;
    let mut tb_stack = vec![gtk_win.clone().upcast::<gtk4::Widget>()];
    while let Some(w) = tb_stack.pop() {
        if let Some(btn) = w.downcast_ref::<gtk4::Button>()
            && btn.has_css_class("compact-toolbar")
            && btn.action_name().as_deref() == Some("win.detach-split")
        {
            toolbar_detach_btn = true;
            break;
        }
        let mut c = w.first_child();
        while let Some(ch) = c {
            tb_stack.push(ch.clone());
            c = ch.next_sibling();
        }
    }
    assert!(
        !toolbar_detach_btn,
        "detach-split must be grouped inside the split dropdown rather than a standalone toolbar button"
    );

    // Copy toast starts hidden, becomes visible on copy, and stays click-through.
    let mut toast_widget = None;
    let mut toast_stack = vec![gtk_win.clone().upcast::<gtk4::Widget>()];
    while let Some(w) = toast_stack.pop() {
        if let Some(lbl) = w.downcast_ref::<gtk4::Label>()
            && lbl.has_css_class("copy-toast")
        {
            toast_widget = Some(lbl.clone());
            break;
        }
        let mut c = w.first_child();
        while let Some(ch) = c {
            toast_stack.push(ch.clone());
            c = ch.next_sibling();
        }
    }
    let toast = toast_widget.expect("window must include a .copy-toast overlay label");
    assert!(!toast.is_visible(), "copy toast must start hidden");
    assert!(!toast.can_target(), "copy toast must be click-through");
    assert!(!toast.is_focusable(), "copy toast must not steal focus");
    ctrl.show_copy_toast_for_pane(p_attached);
    assert!(
        toast.is_visible(),
        "show_copy_toast_for_pane must show toast"
    );

    // Close Tab really closes it.
    gtk4::prelude::WidgetExt::activate_action(
        &gtk_win,
        "win.close-tab-target",
        Some(&gtk4::glib::Variant::from(t_attached.0)),
    )
    .expect("the action must exist and activate");
    settle(&ctrl, 10);
    assert!(
        ctrl.workspace
            .borrow()
            .window(w)
            .map(|wm| wm.tabs.iter().all(|t| t.id != t_attached))
            .unwrap_or(true),
        "close-tab-target must remove the tab"
    );

    // Closing the LAST remaining open tab while the window is active closes it
    // cleanly without panicking when GTK synchronously fires `notify::is-active`
    // during `gtk_window.close()` -> `any_window_focused()`.
    gtk_win.present();
    settle(&ctrl, 20);
    gtk4::prelude::WidgetExt::activate_action(
        &gtk_win,
        "win.close-tab-target",
        Some(&gtk4::glib::Variant::from(t_plain.0)),
    )
    .expect("closing the last tab must activate cleanly");
    settle(&ctrl, 10);
    assert!(
        ctrl.workspace.borrow().windows().is_empty(),
        "closing the last open tab must remove its window cleanly"
    );
    let _ = p_attached;

    ctrl.shutdown_ipc();
    let _ = std::fs::remove_dir_all(&dir);
}
