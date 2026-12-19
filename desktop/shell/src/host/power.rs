//! Shut down, Restart and Log out (design 9.5.3), the restart toast
//! (9.5.2) and "Pikko was updated", the host's side. The rules are
//! [`pikko_shell_core::power`]'s.
//!
//! - **It asks first** (design 9.2.8), for every way in (the menu bar, the
//!   command bar, labwc's root menu through `pikko-shellctl log-out`, the
//!   restart toast's Now): "Shut down now?" with Cancel focused and the
//!   action armed a moment later. The question takes the keyboard (it is
//!   the user's own request) and Esc, seen by the host first, is Cancel.
//!   Nothing is asked to close before it is answered.
//! - **Then one flow**: every app window is asked to close (apps show their own save
//!   dialogs); when all have closed it goes ahead; after 10 seconds the
//!   shut-down dialog lists the apps still open (and what holds the
//!   computer up), with "Shut down anyway" and Cancel. When something
//!   holds it up or an update is ready, the dialog shows even once every
//!   app has closed, so the user chooses.
//! - **Going ahead** is one fixed call: logind's `PowerOff(true)`,
//!   `Reboot(true)` or `TerminateSession` (this session), or for "Update
//!   and …", PackageKit's `Offline.Trigger` then `Reboot(true)`. No shell,
//!   no other program. Once per flow.
//! - **The dialog's calls** (`power_confirm`, `power_cancel`,
//!   `power_update_and`) are taken only from the dialog the host opened,
//!   and Confirm only a moment after it showed ([`ARMED_AFTER`]); the
//!   toast's (`power_restart_toast`) only from the toast. Esc on the
//!   dialog, seen by the host first, is always Cancel (never a trap). The
//!   list of apps still open takes the keyboard only when the question was
//!   answered from the keyboard (else an app's own save dialog keeps it);
//!   asking for the same action again puts the keyboard in the open
//!   dialog. The toast never has the keyboard.
//! - **The restart toast** shows while `/run/reboot-required` exists (a
//!   GIO file monitor), never while the screen is locked or presenting (it
//!   waits); Remind me hides it for 4 hours, in memory.
//! - **Updated**: when `/proc/self/exe` reads "(deleted)" (the package was
//!   upgraded), "Pikko was updated. Log out and in to finish." shows once.
//!   The shell never restarts itself.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use gtk4_layer_shell::{KeyboardMode, LayerShell};
use pikko_bridge::{Call, Event, PowerAction, PowerView, ToastChoice};
use pikko_shell_core::notify::HoldReason;
use pikko_shell_core::power::{
    self as rules, PowerFlow, PowerStep, REBOOT_REQUIRED, REMIND_AFTER, RestartToast, ask_view,
    busy_words, exe_was_replaced, failed_words, power_view, update_and_go, updated_notification,
};
use pikko_shell_core::toplevel::ToplevelId;
use serde_json::{Value, json};

use super::{Host, NOT_OPEN, layer};
use crate::services::{logind, packagekit};
use crate::surfaces::dialog;
use crate::wl::WlCommand;

/// The dialog's and the toast's buttons take a click only a moment after
/// they show (the pages arm them at 600 ms).
pub const ARMED_AFTER: Duration = Duration::from_millis(500);
/// How long the host waits for logind's inhibitors and PackageKit before
/// deciding without them.
const ASK_SERVICES: Duration = Duration::from_secs(3);

const NOT_THE_DIALOG: &str = "That's answered in the shut-down dialog.";
const NOT_THE_TOAST: &str = "That's answered on the restart toast.";
const NOTHING_UNDER_WAY: &str = "Nothing is waiting to shut down.";
const TOO_SOON: &str = "Wait a moment, then try again.";
const NO_UPDATE: &str = "There is no update to install.";
const NOT_A_FLOW: &str = "That isn't in this preview of Plutos yet.";
/// Log out, Restart and Shut down are asked for from the menu bar or the
/// command bar (or labwc's root menu and the restart toast, host-side).
pub const NOT_FROM_HERE: &str = "That's asked from the menu bar or the command bar.";

fn under_way(action: PowerAction) -> String {
    let doing = match action {
        PowerAction::ShutDown => "shutting down",
        PowerAction::Restart => "restarting",
        _ => "logging out",
    };
    format!("Plutos is already {doing}. Cancel that first.")
}

/// What the host keeps for shutting down and the restart toast.
#[derive(Default)]
pub struct PowerState {
    /// The question asked first ("Shut down now?"), while it is open.
    asking: Option<PowerAction>,
    /// The flow under way, if any, and whether its question was answered
    /// from the keyboard (then the list takes the keyboard too).
    flow: Option<PowerFlow>,
    by_keyboard: bool,
    /// The last thing that reached the dialog: a key that presses a button
    /// (true) or a pointer press (false).
    last_input_key: bool,
    /// When the list of apps still open is due.
    timer: Option<glib::SourceId>,
    /// What holds it up and whether an update is ready (`None` until
    /// logind and PackageKit have answered).
    busy: Option<(Vec<String>, bool)>,
    /// The shut-down dialog, what it shows, and when it first showed.
    dialog: Option<gtk4::Window>,
    view: Option<PowerView>,
    shown_at: Option<Instant>,
    /// The restart toast: whether it is wanted, its window, when it
    /// showed, and the timer for the end of Remind me.
    toast: RestartToast,
    toast_window: Option<gtk4::Window>,
    toast_shown_at: Option<Instant>,
    toast_timer: Option<glib::SourceId>,
    /// Kept: a file monitor stops when the last reference goes.
    monitors: Vec<gio::FileMonitor>,
    /// "Pikko was updated" was shown.
    updated_shown: bool,
}

impl Host {
    // ------------------------------------------------------ the flow

    /// Shut down, Restart or Log out, from anywhere (Lock and Sleep are
    /// not flows): the question first, with the keyboard. Asked again for
    /// the same action, the open dialog gets the keyboard; another action
    /// is refused until this one is cancelled.
    pub(super) fn power_request(self: &Rc<Self>, action: PowerAction) -> Result<Value, String> {
        if !matches!(
            action,
            PowerAction::ShutDown | PowerAction::Restart | PowerAction::LogOut
        ) {
            return Err(NOT_A_FLOW.to_owned());
        }
        let current = {
            let p = self.power.borrow();
            p.asking.or_else(|| p.flow.as_ref().map(PowerFlow::action))
        };
        if let Some(a) = current {
            if a != action {
                return Err(under_way(a));
            }
            let dialog = self.power.borrow().dialog.clone();
            if let Some(w) = dialog {
                self.dialog_take_keyboard(&w);
            }
            return Ok(json!(true));
        }
        self.power.borrow_mut().asking = Some(action);
        self.show_power_dialog(ask_view(action), true);
        Ok(json!(true))
    }

    /// The question was answered: every app window is asked to close, and
    /// the flow begins (`by_keyboard`: the answer came from the keyboard).
    fn start_flow(self: &Rc<Self>, action: PowerAction, by_keyboard: bool) {
        let windows = self.toplevels();
        let apps = self.menubar.borrow_mut().apps();
        let now = Instant::now();
        let (flow, ask) = PowerFlow::start_with_apps(action, &windows, &apps, now);
        let deadline = flow.deadline();
        {
            let mut p = self.power.borrow_mut();
            p.flow = Some(flow);
            p.by_keyboard = by_keyboard;
            p.busy = None;
        }
        // Each window is asked once, as its close button would.
        for id in ask {
            self.window_command(WlCommand::Close(id));
        }
        if let Some(at) = deadline {
            let host = Rc::downgrade(self);
            let timer =
                glib::timeout_add_local_once(at.saturating_duration_since(now), move || {
                    if let Some(host) = host.upgrade() {
                        // This timer is done; forget it rather than remove it.
                        let _done = host.power.borrow_mut().timer.take();
                        host.power_tick();
                    }
                });
            self.power.borrow_mut().timer = Some(timer);
        }
        // What holds it up, and whether an update is ready: asked once,
        // with a limit; the flow decides only once they answered.
        let host = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let ask = async {
                let list = logind::inhibitors().await;
                let update = match action {
                    PowerAction::ShutDown | PowerAction::Restart => {
                        packagekit::update_prepared().await
                    }
                    _ => false,
                };
                (busy_words(action, &list), update)
            };
            let late = glib::timeout_future(ASK_SERVICES);
            let answer = match futures_util::future::select(Box::pin(ask), late).await {
                futures_util::future::Either::Left((a, _)) => a,
                futures_util::future::Either::Right(((), _)) => (Vec::new(), false),
            };
            let Some(host) = host.upgrade() else {
                return;
            };
            {
                let mut p = host.power.borrow_mut();
                // A flow cancelled (or another started) meanwhile.
                if p.flow
                    .as_ref()
                    .is_none_or(|f| f.is_over() || f.action() != action)
                {
                    return;
                }
                p.busy = Some(answer);
            }
            host.power_tick();
        });
    }

    /// Puts the keyboard in the shut-down dialog (the user's own request:
    /// the question, a list they asked for from the keyboard, or asking
    /// again). Esc, seen by the host first, always cancels.
    fn dialog_take_keyboard(&self, w: &gtk4::Window) {
        w.set_keyboard_mode(KeyboardMode::Exclusive);
        let view = self
            .open
            .borrow()
            .iter()
            .find(|o| &o.window == w)
            .and_then(|o| o.view.clone());
        if let Some(v) = view {
            v.grab_focus();
        }
    }

    /// `Shell1.LogOut` (labwc's root menu, through `pikko-shellctl
    /// log-out`): the Log out flow.
    pub fn log_out_request(self: &Rc<Self>) -> Result<(), String> {
        self.power_request(PowerAction::LogOut).map(|_| ())
    }

    /// A window closed: one fewer for the flow to wait for.
    pub(super) fn power_window_closed(self: &Rc<Self>, id: ToplevelId) {
        let under_way = {
            let mut p = self.power.borrow_mut();
            match p.flow.as_mut() {
                Some(f) => {
                    f.on_closed(id);
                    true
                }
                None => false,
            }
        };
        if under_way {
            self.power_tick();
        }
    }

    /// Where the flow is now: wait, show (or update) the dialog, or go
    /// ahead.
    fn power_tick(self: &Rc<Self>) {
        let (step, action, busy, update, keyboard) = {
            let mut p = self.power.borrow_mut();
            let Some((busy, update)) = p.busy.clone() else {
                // logind and PackageKit haven't answered yet.
                return;
            };
            let Some(flow) = p.flow.as_mut() else {
                return;
            };
            let action = flow.action();
            let holds = !busy.is_empty() || (update && rules::offline_action(action).is_some());
            // Every app closed, but something holds it up or an update is
            // ready: the user chooses (never past it silently).
            let step = if holds && flow.all_closed() && !flow.is_over() {
                PowerStep::ShowStillOpen(Vec::new())
            } else {
                flow.tick(Instant::now())
            };
            (step, action, busy, update, p.by_keyboard)
        };
        match step {
            PowerStep::Waiting => {}
            PowerStep::ShowStillOpen(apps) => {
                self.show_power_dialog(power_view(action, &apps, &busy, update), keyboard);
            }
            PowerStep::Proceed => self.power_go(action, false),
        }
    }

    /// Opens the shut-down dialog on the main display, or sends it what
    /// it shows now; `keyboard`: it takes the keyboard when it opens.
    fn show_power_dialog(self: &Rc<Self>, view: PowerView, keyboard: bool) {
        let open = self.power.borrow().dialog.clone();
        if let Some(w) = open {
            let same = self.power.borrow().view.as_ref() == Some(&view);
            if !same {
                self.power.borrow_mut().view = Some(view.clone());
                self.emit_to_window(&w, &Event::Power(view));
            }
            return;
        }
        let Some(monitor) = self.main_monitor() else {
            // No screen to ask on: nothing goes ahead by itself.
            eprintln!("pikko-shell: no screen for the shut-down dialog; cancelled");
            self.power_end();
            return;
        };
        self.power.borrow_mut().view = Some(view);
        let window = self.open_web(
            pikko_bridge::Surface::Dialog,
            &dialog::spec(&monitor),
            dialog::POWER_SIZE,
            dialog::POWER_QUERY,
        );
        {
            let mut p = self.power.borrow_mut();
            p.dialog = Some(window.clone());
            p.shown_at = Some(Instant::now());
            p.last_input_key = false;
        }
        // What reached it last: a key that presses a button, or a pointer.
        let seen = gtk4::EventControllerLegacy::new();
        seen.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let host = Rc::downgrade(self);
        seen.connect_event(move |_, ev| {
            if let Some(host) = host.upgrade() {
                let key = match ev.event_type() {
                    gdk::EventType::KeyPress => ev.downcast_ref::<gdk::KeyEvent>().map(|k| {
                        matches!(
                            k.keyval(),
                            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space
                        )
                    }),
                    gdk::EventType::ButtonPress | gdk::EventType::TouchBegin => Some(false),
                    _ => None,
                };
                if let Some(key) = key {
                    host.power.borrow_mut().last_input_key = key;
                }
            }
            glib::Propagation::Proceed
        });
        window.add_controller(seen);
        // Esc is Cancel, seen here before the page (a stuck page can't
        // keep the dialog up).
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let host = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape
                && let Some(host) = host.upgrade()
            {
                host.power_cancel();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        if keyboard {
            self.dialog_take_keyboard(&window);
        }
        // Closed by anything else (its screen went): that is Cancel too.
        let host = Rc::downgrade(self);
        window.connect_close_request(move |w| {
            if let Some(host) = host.upgrade() {
                let ours = host.power.borrow().dialog.as_ref() == Some(w);
                if ours {
                    host.power.borrow_mut().dialog = None;
                    host.power_cancel();
                }
            }
            glib::Propagation::Proceed
        });
    }

    /// Closes the shut-down dialog (never the other dialogs).
    fn close_power_dialog(&self) {
        let w = {
            let mut p = self.power.borrow_mut();
            p.view = None;
            p.shown_at = None;
            p.dialog.take()
        };
        if let Some(w) = w {
            self.close_with_exit(&w);
        }
    }

    /// The flow is over (gone ahead or cancelled): its timer and dialog go.
    fn power_end(&self) {
        let timer = {
            let mut p = self.power.borrow_mut();
            p.asking = None;
            p.flow = None;
            p.busy = None;
            p.timer.take()
        };
        if let Some(t) = timer {
            t.remove();
        }
        self.close_power_dialog();
    }

    /// Cancel (the dialog's button, Esc, the dialog going away).
    fn power_cancel(&self) {
        if let Some(f) = self.power.borrow_mut().flow.as_mut() {
            f.cancel();
        }
        self.power_end();
    }

    /// Goes ahead, once: the fixed call for the action (with the update
    /// first, for "Update and …"). A failure is said in a notification.
    fn power_go(self: &Rc<Self>, action: PowerAction, with_update: bool) {
        self.power_end();
        let host = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let done = match (action, with_update) {
                // The computer restarts into the update, which then shuts
                // down or restarts as asked; a refused restart untriggers it.
                (_, true) => {
                    update_and_go(
                        action,
                        packagekit::trigger,
                        || logind::power_off_or_reboot(true),
                        packagekit::cancel,
                    )
                    .await
                }
                (PowerAction::LogOut, false) => logind::log_out().await.map_err(str::to_owned),
                (PowerAction::Restart, false) => logind::power_off_or_reboot(true).await,
                (_, false) => logind::power_off_or_reboot(false).await,
            };
            if let Err(e) = done {
                eprintln!("pikko-shell: {e}");
                if let Some(host) = host.upgrade() {
                    host.notifications.notify_own(power_failed(action), |_| {});
                }
            }
        });
    }

    /// The dialog's and the toast's calls, each only from its own window.
    pub(super) fn power_call(
        self: &Rc<Self>,
        call: Call,
        window: Option<&gtk4::Window>,
    ) -> Result<Value, String> {
        if let Call::PowerRestartToast { choice } = call {
            return self.restart_toast_choice(choice, window);
        }
        let (dialog, shown_at, view) = {
            let p = self.power.borrow();
            (p.dialog.clone(), p.shown_at, p.view.clone())
        };
        if dialog.is_none() || dialog.as_ref() != window {
            return Err(NOT_THE_DIALOG.to_owned());
        }
        // The question's answer: the flow begins (the dialog goes, so apps'
        // own save dialogs can be used).
        let asking = self.power.borrow().asking;
        if let (Some(action), Call::PowerConfirm) = (asking, &call) {
            if shown_at.is_none_or(|t| t.elapsed() < ARMED_AFTER) {
                return Err(TOO_SOON.to_owned());
            }
            let by_keyboard = self.power.borrow().last_input_key;
            self.close_power_dialog();
            self.power.borrow_mut().asking = None;
            self.start_flow(action, by_keyboard);
            return Ok(json!(true));
        }
        if asking.is_some() && matches!(call, Call::PowerUpdateAnd { .. }) {
            return Err(NO_UPDATE.to_owned());
        }
        match call {
            Call::PowerCancel => {
                self.power_cancel();
                Ok(json!(true))
            }
            Call::PowerConfirm | Call::PowerUpdateAnd { .. } => {
                if shown_at.is_none_or(|t| t.elapsed() < ARMED_AFTER) {
                    return Err(TOO_SOON.to_owned());
                }
                let with_update = matches!(call, Call::PowerUpdateAnd { .. });
                let (step, action) = {
                    let mut p = self.power.borrow_mut();
                    let Some(flow) = p.flow.as_mut() else {
                        return Err(NOTHING_UNDER_WAY.to_owned());
                    };
                    if let Call::PowerUpdateAnd { action } = call
                        && (action != flow.action() || !view.as_ref().is_some_and(|v| v.update))
                    {
                        return Err(NO_UPDATE.to_owned());
                    }
                    (flow.force(), flow.action())
                };
                match step {
                    PowerStep::Proceed => {
                        self.power_go(action, with_update);
                        Ok(json!(true))
                    }
                    _ => Err(NOTHING_UNDER_WAY.to_owned()),
                }
            }
            _ => Err(NOT_OPEN.to_owned()),
        }
    }

    /// The dialog's page is ready: it gets what it shows.
    pub(super) fn power_dialog_ready(&self, w: &gtk4::Window) -> bool {
        let (dialog, view) = {
            let p = self.power.borrow();
            (p.dialog.clone(), p.view.clone())
        };
        if dialog.as_ref() != Some(w) {
            return self.power.borrow().toast_window.as_ref() == Some(w);
        }
        if let Some(v) = view {
            self.emit_to_window(w, &Event::Power(v));
        }
        true
    }

    /// The main display changed (`main`): the shut-down dialog moves there
    /// with what it shows, rather than being cancelled (the question is
    /// still the user's), its buttons armed again and with the keyboard if
    /// it had it; the restart toast closes, and
    /// [`restart_toast_sync`](Self::restart_toast_sync) opens it again on
    /// the main display. With no screen at all, both are left to close
    /// with theirs (the dialog's closing is Cancel).
    pub(super) fn power_follow_main(self: &Rc<Self>, main: Option<&gdk::Monitor>) {
        let Some(main) = main else { return };
        let (dialog, toast) = self.power_windows();
        if let Some(t) = toast
            && layer::layer_monitor(&t).as_ref() != Some(main)
        {
            self.power.borrow_mut().toast_window = None;
            t.close();
        }
        let Some(d) = dialog else { return };
        if layer::layer_monitor(&d).as_ref() == Some(main) {
            return;
        }
        let Some(view) = self.power.borrow().view.clone() else {
            return;
        };
        let keyboard = d.keyboard_mode() != KeyboardMode::None;
        // No longer ours, so its closing isn't Cancel.
        self.power.borrow_mut().dialog = None;
        d.close();
        self.show_power_dialog(view, keyboard);
    }

    /// The shut-down dialog's window and the restart toast's.
    pub(super) fn power_windows(&self) -> (Option<gtk4::Window>, Option<gtk4::Window>) {
        let p = self.power.borrow();
        (p.dialog.clone(), p.toast_window.clone())
    }

    // ------------------------------------------------ the restart toast

    /// Follows `/run/reboot-required` (shows the toast while it exists)
    /// and the shell's own binary (says once that Pikko was updated).
    pub fn start_power_watch(self: &Rc<Self>) {
        self.watch_reboot_required();
        self.watch_own_binary();
    }

    fn watch_reboot_required(self: &Rc<Self>) {
        let path = reboot_required_path();
        let file = gio::File::for_path(&path);
        match file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE) {
            Ok(m) => {
                let host = Rc::downgrade(self);
                let p = path.clone();
                m.connect_changed(move |_, _, _, _| {
                    if let Some(host) = host.upgrade() {
                        host.power.borrow_mut().toast.set_required(p.exists());
                        host.restart_toast_sync();
                    }
                });
                self.power.borrow_mut().monitors.push(m);
            }
            Err(e) => eprintln!("pikko-shell: can't follow {}: {e}", path.display()),
        }
        self.power.borrow_mut().toast.set_required(path.exists());
        self.restart_toast_sync();
    }

    /// Shows the toast when it is wanted (and hides it while the screen is
    /// locked or presenting, or while what rings has its place: it waits),
    /// and sets the timer for the end of Remind me. Called whenever one of
    /// these changes too.
    pub(super) fn restart_toast_sync(self: &Rc<Self>) {
        let held = self.notifications.holding(HoldReason::Locked)
            || self.notifications.holding(HoldReason::Presenting)
            || self.ring_shows();
        let now = Instant::now();
        let (want, open, next) = {
            let p = self.power.borrow();
            (
                p.toast.want(now, held),
                p.toast_window.clone(),
                p.toast.next_check(now),
            )
        };
        match (want, open) {
            (true, None) => self.open_restart_toast(),
            (false, Some(w)) => {
                self.power.borrow_mut().toast_window = None;
                self.close_with_exit(&w);
            }
            _ => {}
        }
        if let Some(t) = self.power.borrow_mut().toast_timer.take() {
            t.remove();
        }
        if let Some(at) = next {
            let host = Rc::downgrade(self);
            let timer =
                glib::timeout_add_local_once(at.saturating_duration_since(now), move || {
                    if let Some(host) = host.upgrade() {
                        let _done = host.power.borrow_mut().toast_timer.take();
                        host.restart_toast_sync();
                    }
                });
            self.power.borrow_mut().toast_timer = Some(timer);
        }
    }

    fn open_restart_toast(self: &Rc<Self>) {
        let Some(monitor) = self.main_monitor() else {
            return;
        };
        let window = self.open_web(
            pikko_bridge::Surface::Dialog,
            &dialog::restart_spec(&monitor),
            dialog::RESTART_SIZE,
            dialog::RESTART_QUERY,
        );
        {
            let mut p = self.power.borrow_mut();
            p.toast_window = Some(window.clone());
            p.toast_shown_at = Some(Instant::now());
        }
        let host = Rc::downgrade(self);
        window.connect_close_request(move |w| {
            if let Some(host) = host.upgrade() {
                let mut p = host.power.borrow_mut();
                if p.toast_window.as_ref() == Some(w) {
                    p.toast_window = None;
                }
            }
            glib::Propagation::Proceed
        });
    }

    /// Now (the Restart flow; the toast stays away for Remind me's time,
    /// so a cancelled restart doesn't bring it straight back) or Remind me.
    fn restart_toast_choice(
        self: &Rc<Self>,
        choice: ToastChoice,
        window: Option<&gtk4::Window>,
    ) -> Result<Value, String> {
        let (toast, shown_at) = {
            let p = self.power.borrow();
            (p.toast_window.clone(), p.toast_shown_at)
        };
        if toast.is_none() || toast.as_ref() != window {
            return Err(NOT_THE_TOAST.to_owned());
        }
        // Now starts something: a click a moment after it showed only.
        if choice == ToastChoice::Now && shown_at.is_none_or(|t| t.elapsed() < ARMED_AFTER) {
            return Err(TOO_SOON.to_owned());
        }
        // Now asks first ("Restart now?"); the toast stays away for Remind
        // me's time only once that question is up.
        let answer = match choice {
            ToastChoice::RemindMe => Ok(json!(true)),
            ToastChoice::Now => self.power_request(PowerAction::Restart),
        };
        if answer.is_ok() {
            self.power
                .borrow_mut()
                .toast
                .snooze(Instant::now(), remind_after());
            self.restart_toast_sync();
        }
        answer
    }

    // ------------------------------------------------------- updated

    /// "Pikko was updated": the binary this process runs was replaced on
    /// disk. Only `/proc/self/exe` is read; the shell carries on as it is.
    fn watch_own_binary(self: &Rc<Self>) {
        let Ok(exe) = std::fs::read_link("/proc/self/exe") else {
            return;
        };
        if exe_was_replaced(&exe) {
            self.say_updated();
            return;
        }
        let file = gio::File::for_path(&exe);
        match file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE) {
            Ok(m) => {
                let host = Rc::downgrade(self);
                m.connect_changed(move |_, _, _, _| {
                    if let Some(host) = host.upgrade()
                        && std::fs::read_link("/proc/self/exe").is_ok_and(|l| exe_was_replaced(&l))
                    {
                        host.say_updated();
                    }
                });
                self.power.borrow_mut().monitors.push(m);
            }
            Err(e) => eprintln!("pikko-shell: can't follow {}: {e}", exe.display()),
        }
    }

    /// Once per shell process.
    fn say_updated(&self) {
        if std::mem::replace(&mut self.power.borrow_mut().updated_shown, true) {
            return;
        }
        self.notifications
            .notify_own(updated_notification(), |_| {});
    }
}

/// `/run/reboot-required` (test builds: `PIKKO_TEST_REBOOT_REQUIRED`, as the
/// rig's user can't write to `/run`).
fn reboot_required_path() -> std::path::PathBuf {
    #[cfg(feature = "test-hooks")]
    if let Some(p) = std::env::var_os("PIKKO_TEST_REBOOT_REQUIRED").filter(|p| !p.is_empty()) {
        return p.into();
    }
    REBOOT_REQUIRED.into()
}

/// Remind me's snooze: [`REMIND_AFTER`] (test builds:
/// `PIKKO_TEST_REMIND_AFTER_MS`, so the rig sees one end).
fn remind_after() -> Duration {
    #[cfg(feature = "test-hooks")]
    if let Some(ms) = std::env::var("PIKKO_TEST_REMIND_AFTER_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        return Duration::from_millis(ms);
    }
    REMIND_AFTER
}

/// The notification when going ahead failed.
fn power_failed(action: PowerAction) -> pikko_shell_core::notify::Incoming {
    pikko_shell_core::notify::Incoming {
        app_name: rules::UPDATED_FROM.to_owned(),
        summary: failed_words(action).to_owned(),
        body: String::new(),
        actions: Vec::new(),
        expire_timeout: -1,
        replaces_id: 0,
        desktop_entry: None,
        critical: false,
    }
}
