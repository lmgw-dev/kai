//! The configuration window (WP21b, ruling 26, K29): a normal GTK toplevel, with KWin's frame, that
//! shows the page of `ui/` (Leptos, built by trunk, embedded: [`assets`]) in a WebKitGTK view of
//! its own ephemeral `WebContext`, created when the owner opens it from the tray's Settings and
//! destroyed when it is closed (K1's RAM rule: nothing of it lingers).
//!
//! **The page reaches Kai through the scheme handler only.** The context serves `kai://settings/`:
//! the page's files, `GET /api/tools`, and `POST /api/apply`, which is [`super::Request`] in and
//! [`super::Response`] out, run by the core (`Command::Setting`) like the owner tools' calls, so
//! the core's copy of the configuration and the host's policy follow every change. The Personality
//! page adds `GET /api/conversation` (`Command::WindowConversation`), every page `GET /api/notices`
//! (`Command::WindowNotices`: lines above the pages, such as kai-firefox's warning about web pages
//! and lmgw's admin tools; read again on the `kai-notices` event Kai sends the page when they
//! change, `UiCmd::NoticesChanged`), and lmgw's profile editor's
//! requests under `/lmgw/` ([`profiles`]), which the core sends to the paired lmgw with the device
//! key (`Command::WindowProxy`), so the page holds no key and opens no connection. The Desktop page
//! shows and forgets the RemoteDesktop portal's stored permission ([`remote`],
//! `Command::WindowRemoteControl`). The Firefox section reads `GET /api/browser` (whether this build
//! has a link to Kai for Firefox's extension and whether one is linked now, read again on the
//! `kai-browser` event, `UiCmd::BrowserChanged`) and `POST /api/browser/install` opens that link
//! (`Command::WindowBrowser`, `crate::browser::install`). [`route`]
//! decides what a request gets and refuses every other origin; the view itself may not navigate
//! away, open a window, ask for a permission or show WebKit's context menu. Kai opens no network
//! listener.
//!
//! **Look.** The kit's tokens (`kit.css`) and `ui/assets/window.css`, in the desktop's own fonts;
//! the view is zoomed to the default interface scale ([`UI_SCALE`], Ctrl+plus, Ctrl+minus and
//! Ctrl+0 change it while the window is open). The desktop draws no frame: the page carries the
//! window's bar and its buttons, and GTK's client-side decorations around a hidden title bar give
//! the window its radius, its shadow and the band the edges resize in ([`dress`]). The corners
//! themselves are the page's, since WebKitGTK paints past any clip the shell sets on the view;
//! [`tell_state`] hands the page the states it squares them in (maximized, fullscreen, tiled).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use tokio::sync::{mpsc, oneshot};
use webkit2gtk::{
    NavigationPolicyDecision, NavigationPolicyDecisionExt, PermissionRequestExt, PolicyDecisionExt,
    PolicyDecisionType, SecurityManagerExt, SettingsExt, URIRequestExt, URISchemeRequest,
    URISchemeRequestExt, URISchemeResponse, URISchemeResponseExt, WebContext, WebContextExt,
    WebView, WebViewExt,
};

use self::route::{Answer, HOST, Incoming, Routed, SCHEME, WindowAction};
use crate::core::Command;

pub mod assets;
pub mod devices;
pub mod profiles;
pub mod remote;
pub mod route;
pub mod tools;

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod tests;

/// The page's zoom when the window opens: 125 %, lmgw's default interface scale.
pub const UI_SCALE: f64 = 1.25;
const MIN_SCALE: f64 = 0.5;
const MAX_SCALE: f64 = 3.0;
const SCALE_STEP: f64 = 0.1;

/// The style class the frame's rules are scoped to, so Kai's other GTK windows (a file dialog)
/// keep the theme's own.
const CSD_CLASS: &str = "kai-csd";

/// The window's corners in the page's own pixels: the kit's `--r-win`, which the page clips itself
/// to (`ui/assets/window.css`). WebKitGTK paints its frames past any clip the shell sets on the
/// view, so the rounding has to be the page's; the frame's radius only follows it, in device
/// pixels, which is this times the view's zoom.
const WIN_RADIUS: f64 = 14.0;

/// How far outside the drawn edge a drag resizes the window, in px. GTK 3 makes the resize edges
/// as deep as the decoration's margin and grows the window's input region by it, so the margin is
/// the band; 10 px is KWin's invisible border around a Breeze-decorated window (lmgw measured it
/// for its own frame, `src-tauri/src/window_chrome/linux.rs`).
const RESIZE_BAND: u32 = 10;

/// The window's size in logical pixels, before the zoom, on a screen big enough.
const SIZE: (i32, i32) = (1100, 760);
/// How much of the screen's work area the window takes at most.
const SCREEN_SHARE: f64 = 0.94;

/// [`SIZE`], or what a small work area (`(width, height)`, if known) leaves.
pub fn fit_size(workarea: Option<(i32, i32)>) -> (i32, i32) {
    match workarea {
        Some((w, h)) => (
            SIZE.0.min((f64::from(w) * SCREEN_SHARE) as i32),
            SIZE.1.min((f64::from(h) * SCREEN_SHARE) as i32),
        ),
        None => SIZE,
    }
}

/// The primary monitor's work area, in logical pixels.
fn workarea() -> Option<(i32, i32)> {
    let display = gdk::Display::default()?;
    let monitor = display.primary_monitor().or_else(|| display.monitor(0))?;
    let area = monitor.workarea();
    Some((area.width(), area.height()))
}

/// The zoom after Ctrl+plus (`1`), Ctrl+minus (`-1`) or Ctrl+0 (`0`: back to [`UI_SCALE`]).
pub fn next_scale(current: f64, step: i32) -> f64 {
    match step {
        0 => UI_SCALE,
        s => {
            // Rounded to the hundredth, so repeated steps do not drift (1.25 + 0.1 - 0.1).
            let next = (current + SCALE_STEP * f64::from(s.signum())) * 100.0;
            (next.round() / 100.0).clamp(MIN_SCALE, MAX_SCALE)
        }
    }
}

/// The open window. Dropping it destroys the window, its view and the context.
pub struct SettingsWindow {
    window: gtk::Window,
    view: WebView,
}

/// The event the page reads its notices again on ([`SettingsWindow::notices_changed`]).
pub const NOTICES_EVENT: &str = "kai-notices";
/// The event the page reads `GET /api/browser` again on ([`SettingsWindow::browser_changed`]).
pub const BROWSER_EVENT: &str = "kai-browser";

impl SettingsWindow {
    /// Creates, loads and shows the window; `on_closed` runs once when it is gone (the owner closed
    /// it, or it was dropped).
    pub fn open(cmds: mpsc::UnboundedSender<Command>, on_closed: impl Fn() + 'static) -> Self {
        // Its own context per window (K1): a dropped ephemeral context takes its processes along.
        let context = WebContext::new_ephemeral();
        // The window the page's own buttons act on; filled once it exists, below. The scheme is
        // served before the window is built, and both live on this thread.
        let acts_on: Rc<RefCell<Option<gtk::Window>>> = Rc::new(RefCell::new(None));
        serve(&context, cmds, acts_on.clone());
        let view = WebView::with_context(&context);
        if let Some(s) = WebViewExt::settings(&view) {
            s.set_enable_developer_extras(false);
            // A debugging aid: the page's console (a CSP violation, a panic) on stdout.
            s.set_enable_write_console_messages_to_stdout(
                std::env::var_os("KAI_WINDOW_CONSOLE").is_some(),
            );
            s.set_enable_page_cache(false);
            s.set_enable_back_forward_navigation_gestures(false);
            s.set_javascript_can_open_windows_automatically(false);
        }
        // Clear behind the page: what it leaves transparent outside its rounded corners is the
        // window's own background, which `dress` makes transparent too, so the frame's shadow and
        // hairline show there instead of a square of the page's grey.
        view.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));
        view.set_zoom_level(UI_SCALE);
        guard(&view);

        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        // No frame of the desktop's: the page draws the bar and its buttons itself, as lmgw does
        // (the owner's wish of 2026-11-23). An empty title bar widget is what puts GTK3 on
        // client-side decorations, and only then does the compositor leave the frame to the app;
        // `set_decorated(false)` alone leaves KWin drawing its own. Moving, maximizing by double
        // click and resizing at the edges are handed to the compositor below.
        // The widget stays hidden (`show_all` leaves it alone), so the header is 0 px high: the
        // theme would give an empty one its own height.
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.set_no_show_all(true);
        bar.hide();
        window.set_titlebar(Some(&bar));
        let frame = gtk::CssProvider::new();
        dress(&window, &frame, UI_SCALE);
        {
            let view = view.clone();
            window.connect_window_state_event(move |_, ev| {
                tell_state(&view, ev.new_window_state());
                glib::Propagation::Proceed
            });
        }
        window.set_title(crate::i18n::tr("Kai Settings"));
        // The page names itself in its language, and again when `ui.language` changes there.
        {
            let window = window.clone();
            view.connect_title_notify(move |view| {
                if let Some(title) = view.title().filter(|t| !t.is_empty()) {
                    window.set_title(&title);
                }
            });
        }
        window.set_icon_name(Some(crate::APP_ID));
        let (w, h) = fit_size(workarea());
        window.set_default_size(w, h);
        window.set_position(gtk::WindowPosition::Center);
        window.add(&view);
        let scale = Rc::new(Cell::new(UI_SCALE));
        {
            let view = view.clone();
            let scale = scale.clone();
            let frame = frame.clone();
            window.connect_key_press_event(move |window, ev| {
                if !ev.state().contains(gdk::ModifierType::CONTROL_MASK) {
                    return glib::Propagation::Proceed;
                }
                let key = ev.keyval();
                let step = if key == gdk::keys::constants::plus
                    || key == gdk::keys::constants::equal
                    || key == gdk::keys::constants::KP_Add
                {
                    1
                } else if key == gdk::keys::constants::minus
                    || key == gdk::keys::constants::KP_Subtract
                {
                    -1
                } else if key == gdk::keys::constants::_0 || key == gdk::keys::constants::KP_0 {
                    0
                } else {
                    return glib::Propagation::Proceed;
                };
                scale.set(next_scale(scale.get(), step));
                view.set_zoom_level(scale.get());
                // The page's corners are its own pixels, which the zoom scales; the frame's radius
                // follows them.
                restyle(&frame, scale.get());
                window.queue_draw();
                glib::Propagation::Stop
            });
        }
        *acts_on.borrow_mut() = Some(window.clone());
        drag_and_resize(&window, &view, &scale);
        let gone = Rc::new(Cell::new(false));
        window.connect_destroy(move |_| {
            if !gone.replace(true) {
                on_closed();
            }
        });
        // The view and the context live as long as the window: they are owned by its handlers. The
        // frame's rules go off the screen with it, so a window opened again adds its own.
        let keep = (view.clone(), context);
        window.connect_destroy(move |_| {
            let _ = &keep;
            if let Some(screen) = gdk::Screen::default() {
                gtk::StyleContext::remove_provider_for_screen(&screen, &frame);
            }
        });
        view.load_uri(&format!("{SCHEME}://{HOST}/"));
        window.show_all();
        window.present();
        Self { window, view }
    }

    /// Runs `js` in the page; the result is its string value (the live check).
    #[cfg(test)]
    pub async fn eval(&self, js: &str) -> Result<String, String> {
        use javascriptcore::ValueExt;
        self.view
            .evaluate_javascript_future(js, None, None)
            .await
            .map(|v| v.to_str().to_string())
            .map_err(|e| e.to_string())
    }

    /// Brings an open window to the front.
    pub fn present(&self) {
        self.window.present();
    }

    /// Tells the page that its notices changed: it reads `GET /api/notices` again. A page that is
    /// still loading reads them when it starts.
    pub fn notices_changed(&self) {
        self.tell_page(NOTICES_EVENT);
    }

    /// Tells the page that the Firefox extensions linked to Kai changed: it reads `GET
    /// /api/browser` again.
    pub fn browser_changed(&self) {
        self.tell_page(BROWSER_EVENT);
    }

    fn tell_page(&self, event: &'static str) {
        self.view.evaluate_javascript(
            &format!("window.dispatchEvent(new Event('{event}'))"),
            None,
            None,
            None::<&gio::Cancellable>,
            move |r| {
                if let Err(e) = r {
                    tracing::debug!("the settings page did not take the {event} event: {e}");
                }
            },
        );
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        // SAFETY: Kai holds no other reference to the window; its handlers capture only the view,
        // the context and plain flags, none of which is used after this.
        unsafe { self.window.destroy() };
    }
}

/// The window's own frame: GTK's client-side decorations around the hidden title bar, in lmgw's
/// look. The rules are scoped to [`CSD_CLASS`], so nothing else of Kai's takes them.
///
/// The window's background is transparent, the view's is too, and the page clips itself to
/// [`WIN_RADIUS`]: what GTK draws in the corners is the decoration's shadow and its hairline, not
/// a square of the page. Maximized, fullscreen or tiled there is no radius, no shadow and no
/// resize band, and the page squares its corners for the same states ([`tell_state`]).
fn dress(window: &gtk::Window, provider: &gtk::CssProvider, zoom: f64) {
    window.style_context().add_class(CSD_CLASS);
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    }
    restyle(provider, zoom);
}

/// Writes the frame's rules for the radius the page draws at this zoom.
fn restyle(provider: &gtk::CssProvider, zoom: f64) {
    if let Err(e) = provider.load_from_data(frame_css(WIN_RADIUS * zoom).as_bytes()) {
        tracing::warn!("the window's frame was refused its CSS: {e}");
    }
}

/// The frame's rules at a radius in device pixels.
///
/// The shadows are lmgw's, which measured them against GTK's own blur (`window_chrome/linux.rs`):
/// the unfocused list keeps the focused one's widest layer, transparent, so both reach equally far
/// and a focus change never resizes the surface — GTK sizes the window's surface by the shadow's
/// extents, and the page would lay itself out again at every step of the transition.
fn frame_css(radius: f64) -> String {
    const ACTIVE: &str = "0 0 0 1px rgba(0,0,0,0.75), 0 18px 30px rgba(0,0,0,0.55), \
                          0 4px 7px rgba(0,0,0,0.35)";
    const BACKDROP: &str = "0 0 0 1px rgba(0,0,0,0.6), 0 18px 30px transparent, \
                            0 10px 18px rgba(0,0,0,0.4), 0 2px 4px rgba(0,0,0,0.25)";
    const HAIRLINE: &str = "0 0 0 1px rgba(0,0,0,0.75)";
    let w = format!("window.{CSD_CLASS}");
    format!(
        "{w}, {w}.background {{ background-color: transparent; background-image: none; }}\n\
         {w} decoration {{ border-radius: {radius}px; border: none; padding: 0; \
         margin: {RESIZE_BAND}px; box-shadow: {ACTIVE}; }}\n\
         {w}:backdrop decoration {{ box-shadow: {BACKDROP}; }}\n\
         {w}.tiled decoration, {w}.tiled-top decoration, {w}.tiled-right decoration, \
         {w}.tiled-bottom decoration, {w}.tiled-left decoration {{ border-radius: 0; \
         box-shadow: {HAIRLINE}; }}\n\
         {w}.tiled-top decoration {{ margin-top: 0; }}\n\
         {w}.tiled-right decoration {{ margin-right: 0; }}\n\
         {w}.tiled-bottom decoration {{ margin-bottom: 0; }}\n\
         {w}.tiled-left decoration {{ margin-left: 0; }}\n\
         {w}.tiled:not(.tiled-top):not(.tiled-right):not(.tiled-bottom):not(.tiled-left) \
         decoration {{ margin: 0; }}\n\
         {w}.maximized decoration, {w}.fullscreen decoration {{ border-radius: 0; \
         box-shadow: none; margin: 0; }}\n"
    )
}

/// The states KWin tiles a window in: a quick tile sets the edges it put against the screen's,
/// and a compositor that names none of them sets `TILED` alone.
const TILED: gdk::WindowState = gdk::WindowState::TILED
    .union(gdk::WindowState::TOP_TILED)
    .union(gdk::WindowState::RIGHT_TILED)
    .union(gdk::WindowState::BOTTOM_TILED)
    .union(gdk::WindowState::LEFT_TILED);

/// Hands the page the window's state as classes on its document, so it squares its corners where
/// the frame has none (`ui/assets/window.css`). A page that is still loading starts square-less
/// and hears at the next change; the window opens in none of these states.
fn tell_state(view: &WebView, state: gdk::WindowState) {
    let js = format!(
        "{{ const c = document.documentElement.classList; \
         c.toggle('maximized', {}); c.toggle('fullscreen', {}); c.toggle('tiled', {}); }}",
        state.contains(gdk::WindowState::MAXIMIZED),
        state.contains(gdk::WindowState::FULLSCREEN),
        state.intersects(TILED),
    );
    view.evaluate_javascript(&js, None, None, None::<&gio::Cancellable>, |r| {
        if let Err(e) = r {
            tracing::debug!("the settings page did not take the window's state: {e}");
        }
    });
}

/// The view may show `kai://settings/` and nothing else: no other navigation, no window, no
/// permission, no WebKit menu (Reload, Back, Inspect).
fn guard(view: &WebView) {
    view.connect_decide_policy(|_, decision, kind| {
        if !matches!(
            kind,
            PolicyDecisionType::NavigationAction | PolicyDecisionType::NewWindowAction
        ) {
            return false;
        }
        let uri = decision
            .downcast_ref::<NavigationPolicyDecision>()
            .and_then(|d| d.navigation_action())
            .and_then(|a| a.request())
            .and_then(|r| r.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        if kind == PolicyDecisionType::NavigationAction
            && uri.starts_with(&format!("{SCHEME}://{HOST}/"))
        {
            return false;
        }
        tracing::warn!(
            scheme = uri.split(':').next().unwrap_or(""),
            "the settings page tried to leave kai://settings/; ignored"
        );
        decision.ignore();
        true
    });
    view.connect_permission_request(|_, request| {
        request.deny();
        true
    });
    view.connect_context_menu(|_, _, _, _| true);
    view.connect_load_failed(|_, _, uri, error| {
        tracing::warn!(%uri, "the settings page did not load: {error}");
        false
    });
    view.connect_web_process_terminated(|_, reason| {
        tracing::warn!(
            ?reason,
            "the settings page's web process ended; close the window and open it again"
        );
    });
}

/// `kai://settings/…` for this window's context.
/// Moving and resizing a window the desktop draws no frame for: a press in the page's bar moves
/// it, a double click there maximizes or restores it, and a press at an edge resizes it. The
/// buttons' own end of the bar is left to them. Plasma's Meta+drag works as it always does.
fn drag_and_resize(window: &gtk::Window, view: &WebView, scale: &Rc<Cell<f64>>) {
    /// The height of the page's bar, in the page's own pixels (`ui/assets/window.css`, `.wbar`).
    const BAR_H: f64 = 40.0;
    /// What the window buttons take at the bar's end, in the page's pixels.
    const BUTTONS_W: f64 = 130.0;
    /// How near an edge a press resizes instead of moving.
    const EDGE: f64 = 6.0;
    let window = window.clone();
    let scale = scale.clone();
    view.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
    view.connect_button_press_event(move |view, ev| {
        if ev.button() != gdk::ffi::GDK_BUTTON_PRIMARY as u32 {
            return glib::Propagation::Proceed;
        }
        let (x, y) = ev.position();
        let (root_x, root_y) = ev.root();
        let (w, h) = (
            f64::from(view.allocated_width()),
            f64::from(view.allocated_height()),
        );
        let near = |a: f64, b: f64| (a - b).abs() < EDGE;
        let edge = match (x < EDGE, near(x, w), y < EDGE, near(y, h)) {
            (true, _, true, _) => Some(gdk::WindowEdge::NorthWest),
            (_, true, true, _) => Some(gdk::WindowEdge::NorthEast),
            (true, _, _, true) => Some(gdk::WindowEdge::SouthWest),
            (_, true, _, true) => Some(gdk::WindowEdge::SouthEast),
            (true, ..) => Some(gdk::WindowEdge::West),
            (_, true, ..) => Some(gdk::WindowEdge::East),
            (_, _, true, _) => Some(gdk::WindowEdge::North),
            (.., true) => Some(gdk::WindowEdge::South),
            _ => None,
        };
        if let Some(edge) = edge.filter(|_| window.is_resizable() && !window.is_maximized()) {
            window.begin_resize_drag(edge, 1, root_x as i32, root_y as i32, ev.time());
            return glib::Propagation::Stop;
        }
        // The bar: the page's own, so its measures are the page's, zoomed as the view is.
        let zoom = scale.get();
        if y > BAR_H * zoom || x > w - BUTTONS_W * zoom {
            return glib::Propagation::Proceed;
        }
        if ev.event_type() == gdk::EventType::DoubleButtonPress {
            if window.is_maximized() {
                window.unmaximize();
            } else {
                window.maximize();
            }
        } else {
            window.begin_move_drag(1, root_x as i32, root_y as i32, ev.time());
        }
        glib::Propagation::Stop
    });
}

fn serve(
    context: &WebContext,
    cmds: mpsc::UnboundedSender<Command>,
    acts_on: Rc<RefCell<Option<gtk::Window>>>,
) {
    if let Some(sm) = context.security_manager() {
        sm.register_uri_scheme_as_secure(SCHEME);
        sm.register_uri_scheme_as_cors_enabled(SCHEME);
    }
    context.register_uri_scheme(SCHEME, move |request| {
        let cmds = cmds.clone();
        let acts_on = acts_on.clone();
        let request = request.clone();
        glib::MainContext::default().spawn_local(async move {
            let answer = handle(&request, &cmds, &acts_on).await;
            finish(&request, &answer);
        });
    });
}

async fn handle(
    request: &URISchemeRequest,
    cmds: &mpsc::UnboundedSender<Command>,
    acts_on: &Rc<RefCell<Option<gtk::Window>>>,
) -> Answer {
    let uri = request.uri().map(|u| u.to_string()).unwrap_or_default();
    let method = request
        .http_method()
        .map(|m| m.to_string())
        .unwrap_or_default();
    let header = |name: &str| {
        request
            .http_headers()
            .and_then(|h| h.one(name))
            .map(|v| v.to_string())
    };
    let (origin, fetch_site) = (header("Origin"), header("Sec-Fetch-Site"));
    let body = match request.http_body() {
        Some(stream) => read_all(&stream).await,
        None => Vec::new(),
    };
    let routed = route::route(&Incoming {
        method: &method,
        uri: &uri,
        origin: origin.as_deref(),
        fetch_site: fetch_site.as_deref(),
        body: &body,
    });
    match routed {
        Routed::Answer(a) => {
            if a.status >= 400 {
                tracing::debug!(%uri, status = a.status, "the settings page's request was not served");
            }
            a
        }
        Routed::Apply(op) => {
            let (tx, rx) = oneshot::channel();
            if cmds
                .send(Command::Setting {
                    request: op,
                    reply: tx,
                })
                .is_err()
            {
                return Answer::refused(503, "Kai is quitting");
            }
            match rx.await {
                Ok(Ok(response)) => Answer::json(&response),
                Ok(Err(refusal)) => Answer::refused(422, &refusal.0),
                Err(_) => Answer::refused(503, "Kai is quitting"),
            }
        }
        Routed::Conversation => {
            let (reply, rx) = oneshot::channel();
            if cmds.send(Command::WindowConversation { reply }).is_err() {
                return Answer::refused(503, "Kai is quitting");
            }
            match rx.await {
                Ok(facts) => Answer::json(&facts),
                Err(_) => Answer::refused(503, "Kai is quitting"),
            }
        }
        Routed::RemoteControl { forget } => {
            let (reply, rx) = oneshot::channel();
            if cmds
                .send(Command::WindowRemoteControl { forget, reply })
                .is_err()
            {
                return Answer::refused(503, "Kai is quitting");
            }
            match rx.await {
                Ok(Ok(state)) => Answer::json(&state),
                Ok(Err(why)) => Answer::refused(500, &why),
                Err(_) => Answer::refused(503, "Kai is quitting"),
            }
        }
        Routed::Browser { install } => {
            let (reply, rx) = oneshot::channel();
            if cmds
                .send(Command::WindowBrowser { install, reply })
                .is_err()
            {
                return Answer::refused(503, "Kai is quitting");
            }
            match rx.await {
                Ok(Ok(facts)) => Answer::json(&facts),
                Ok(Err(why)) => Answer::refused(422, &why),
                Err(_) => Answer::refused(503, "Kai is quitting"),
            }
        }
        Routed::Notices => {
            let (reply, rx) = oneshot::channel();
            if cmds.send(Command::WindowNotices { reply }).is_err() {
                return Answer::refused(503, "Kai is quitting");
            }
            match rx.await {
                Ok(lines) => Answer::json(&serde_json::json!({ "lines": lines })),
                Err(_) => Answer::refused(503, "Kai is quitting"),
            }
        }
        Routed::Devices => {
            let (reply, rx) = oneshot::channel();
            if cmds.send(Command::WindowDevices { reply }).is_err() {
                return Answer::refused(503, "Kai is quitting");
            }
            let Ok(devices) = rx.await else {
                return Answer::refused(503, "Kai is quitting");
            };
            // The screens come from the compositor over a Wayland connection of their own,
            // blocking for a few ms: off the GTK thread, one query at a time. Unreadable: none.
            let screens = match crate::overlay::outputs::Query::start() {
                Some(query) => gio::spawn_blocking(move || query.run())
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .unwrap_or_default(),
                None => Vec::new(),
            };
            Answer::json(&devices.with_screens(&screens))
        }
        Routed::Restart => {
            if cmds.send(Command::Restart).is_err() {
                return Answer::refused(503, "Kai is quitting");
            }
            Answer::json(&serde_json::json!({ "restarting": true }))
        }
        Routed::Window(action) => {
            let Some(window) = acts_on.borrow().clone() else {
                return Answer::refused(503, "the window is not up yet");
            };
            match action {
                WindowAction::Minimize => window.iconify(),
                WindowAction::ToggleMaximize if window.is_maximized() => window.unmaximize(),
                WindowAction::ToggleMaximize => window.maximize(),
                // As the desktop's close button does: the window goes, Kai stays.
                WindowAction::Close => window.close(),
            }
            Answer::json(&serde_json::json!({ "done": true }))
        }
        Routed::Proxy(forward) => {
            use crate::lmgw_link::proxy::Proxied;
            let quitting =
                || Answer::from(Proxied::refused(503, "kai_quitting", "Kai is quitting"));
            let (reply, rx) = oneshot::channel();
            if cmds.send(Command::WindowProxy { forward, reply }).is_err() {
                return quitting();
            }
            match rx.await {
                Ok(p) => Answer::from(p),
                Err(_) => quitting(),
            }
        }
    }
}

async fn read_all(stream: &gio::InputStream) -> Vec<u8> {
    let mut out = Vec::new();
    while let Ok(chunk) = stream
        .read_bytes_future(16 * 1024, glib::Priority::DEFAULT)
        .await
    {
        if chunk.is_empty() {
            break;
        }
        out.extend_from_slice(&chunk);
    }
    out
}

fn finish(request: &URISchemeRequest, answer: &Answer) {
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from(&answer.body[..]));
    let response = URISchemeResponse::new(&stream, answer.body.len() as i64);
    response.set_status(u32::from(answer.status), None);
    response.set_content_type(answer.mime);
    // The headers replace the response's content type: it goes in them too (a stylesheet under
    // nosniff is applied empty).
    let headers = soup::MessageHeaders::new(soup::MessageHeadersType::Response);
    headers.append("Content-Type", answer.mime);
    headers.append("X-Content-Type-Options", "nosniff");
    headers.append("Cache-Control", "no-store");
    if let Some(csp) = &answer.csp {
        headers.append("Content-Security-Policy", csp);
    }
    response.set_http_headers(headers);
    request.finish_with_response(&response);
}
