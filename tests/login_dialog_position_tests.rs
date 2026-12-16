use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::hosts::connection::HostConnection;
use fyndyr::hosts::host::Host;
use fyndyr::hosts::known_hosts::{base64_decode, HostKey};
use fyndyr::hosts::login_dialog_state::{LoginAttempt, LOGIN_USERNAME_ID};
use fyndyr::hosts::network_device::NetworkDevice;
use fyndyr::hosts::ssh_connect::{ConnectError, UnverifiedHostKey};
use fyndyr::message_handlers::authentication::open_login_dialog;
use fyndyr::services::persistence::layout::MIN_WINDOW_SIZE;
use fyndyr::ui::confirm_dialog::state::ConfirmDialog;
use fyndyr::ui::confirm_dialog::view::CONFIRM_PANEL_ID;
use fyndyr::ui::host::sidebar_item::HostSidebarItem;
use fyndyr::ui::icons::REMOTE_HOST_ICON;
use fyndyr::ui::info::overlay::InfoOverlay;
use fyndyr::ui::network::info::NetworkInfo;
use fyndyr::ui::shared::modal::{MODAL_MARGIN, MODAL_PANEL_ID};
use fyndyr::ui::sidebar::selection::SidebarSelection;
use fyndyr::ui::toast::view::{NOTICE_WIDTH, TOAST_PANEL_ID};
use iced::advanced::renderer::{Headless, Settings as RendererSettings, Style};
use iced::advanced::widget::{operation::Outcome, Id, Operation};
use iced::{mouse, Color, Rectangle, Size, Task};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::sync::Once;
use uuid::Uuid;

const IP: &str = "192.0.2.7";
const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIPdZ4VDiuVqJwpA6kvUDspONwIjXKg6v79kqAabLkFKC";

/// Window sizes in logical pixels covering small, default, 4K, tall and wide windows.
const SIZES: [Size; 7] = [
    MIN_WINDOW_SIZE,
    Size::new(860.0, 600.0),
    Size::new(1440.0, 900.0),
    Size::new(1920.0, 1080.0),
    Size::new(3840.0, 2160.0),
    Size::new(700.0, 1600.0),
    Size::new(3840.0, 540.0),
];

/// Returns a window model with its own in-memory database.
fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr::default()
}

fn host() -> Host {
    Host {
        name: "arch-station".into(),
        ip: IP.into(),
        port: 22,
        ..Default::default()
    }
}

fn device() -> NetworkDevice {
    NetworkDevice {
        name: "arch-station".into(),
        ip: IP.into(),
        port: 22,
        fullname: None,
        service: None,
    }
}

fn key_attempt() -> LoginAttempt {
    LoginAttempt {
        username: "kenny".into(),
        from_dialog: false,
        notice: None,
    }
}

fn dialog_attempt() -> LoginAttempt {
    LoginAttempt {
        username: "kenny".into(),
        from_dialog: true,
        notice: None,
    }
}

fn refused() -> ConnectError {
    ConnectError::AuthFailed("Couldn\u{2019}t log in as \u{201c}kenny\u{201d}".into())
}

fn unknown_key() -> ConnectError {
    ConnectError::UnknownHostKey(UnverifiedHostKey {
        name: IP.into(),
        key: HostKey::from_blob(&base64_decode(KEY).unwrap()).unwrap(),
        known_types: Vec::new(),
    })
}

/// Adds a host remembered from an earlier session: in the sidebar, disconnected.
fn restore(model: &mut Fyndyr) -> HostSidebarItem {
    let item = HostSidebarItem {
        id: Uuid::new_v4(),
        label: "arch-station".into(),
        icon_unicode: REMOTE_HOST_ICON,
        ip: IP.into(),
    };
    model.remote_hosts.push(item.clone());
    model.last_usernames.insert(IP.into(), "kenny".into());
    model
        .host_connections
        .insert(IP.into(), HostConnection::Disconnected { host: host() });
    item
}

fn send(model: &mut Fyndyr, message: Message) {
    drop(update(model, message));
}

/// Picks a saved host in the sidebar.
fn pick(model: &mut Fyndyr, item: &HostSidebarItem) {
    let host = model.sidebar_host(item);
    send(model, Message::RefreshHost { host });
}

fn answer(model: &mut Fyndyr, attempt: LoginAttempt, result: Result<(), ConnectError>) {
    let Err(error) = result else {
        unreachable!("only failed logins are fed in");
    };
    send(
        model,
        Message::ConnectionResult {
            host: host(),
            attempt,
            result: Err(error),
        },
    );
}

/// Returns where the panels named in `ids` were laid out.
struct FindPanels {
    ids: Vec<Id>,
    found: Vec<Vec<Rectangle>>,
}

impl Operation for FindPanels {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
        for (index, wanted) in self.ids.iter().enumerate() {
            if id == Some(wanted) {
                self.found[index].push(bounds);
            }
        }
    }

    fn finish(&self) -> Outcome<()> {
        Outcome::None
    }
}

/// A window kept across frames: a renderer and the widget state.
struct Window {
    renderer: iced::Renderer,
    cache: Option<Cache>,
    /// Whether to paint each frame; layout-only sweeps skip painting.
    paints: bool,
}

/// Panel ids of the login dialog (or any sheet or info window) and the confirmation dialog.
struct Panels {
    login: Option<Rectangle>,
    confirm: Option<Rectangle>,
    /// Returns every sheet or info window panel shown, in drawing order.
    modals: Vec<Rectangle>,
    /// Returns every toast shown.
    toasts: Vec<Rectangle>,
}

impl Window {
    fn new() -> Self {
        let renderer = futures::executor::block_on(<iced::Renderer as Headless>::new(
            RendererSettings::default(),
            Some("software"),
        ))
        .expect("a software renderer");
        Self {
            renderer,
            cache: Some(Cache::new()),
            paints: true,
        }
    }

    /// Runs one frame of `model` in a window of `size`, then the focus the dialog requests.
    fn show(&mut self, model: &Fyndyr, size: Size) -> Panels {
        let cache = self.cache.take().unwrap_or_default();
        let mut ui = UserInterface::build(view(model), size, cache, &mut self.renderer);
        if self.paints {
            ui.draw(
                &mut self.renderer,
                &model.settings.theme(),
                &Style {
                    text_color: Color::WHITE,
                },
                mouse::Cursor::Unavailable,
            );
        }
        let focus: Task<Message> = iced::widget::operation::focus(LOGIN_USERNAME_ID);
        if let Some(mut stream) = iced_runtime::task::into_stream(focus) {
            while let Some(action) =
                futures::executor::block_on(futures::StreamExt::next(&mut stream))
            {
                if let iced_runtime::Action::Widget(mut operation) = action {
                    ui.operate(&self.renderer, operation.as_mut());
                }
            }
        }
        let mut find = FindPanels {
            ids: vec![
                Id::new(MODAL_PANEL_ID),
                Id::new(CONFIRM_PANEL_ID),
                Id::new(TOAST_PANEL_ID),
            ],
            found: vec![Vec::new(), Vec::new(), Vec::new()],
        };
        ui.operate(&self.renderer, &mut find);
        self.cache = Some(ui.into_cache());
        Panels {
            login: find.found[0].last().copied(),
            confirm: find.found[1].last().copied(),
            modals: find.found[0].clone(),
            toasts: find.found[2].clone(),
        }
    }
}

fn assert_centered(panel: Option<Rectangle>, size: Size, what: &str) {
    let panel = panel.unwrap_or_else(|| panic!("{what} isn't shown at {size:?}"));
    let center = panel.center();
    assert!(
        (center.x - size.width / 2.0).abs() <= 0.5 && (center.y - size.height / 2.0).abs() <= 0.5,
        "{what} is at {panel:?}, not centered in {size:?}"
    );
    assert!(
        panel.x >= -0.5
            && panel.y >= -0.5
            && panel.x + panel.width <= size.width + 0.5
            && panel.y + panel.height <= size.height + 0.5,
        "{what} at {panel:?} runs outside {size:?}"
    );

    assert!(panel.width <= (size.width - 2.0 * MODAL_MARGIN).max(0.0) + 0.5);
    assert!(panel.height <= (size.height - 2.0 * MODAL_MARGIN).max(0.0) + 0.5);
}

/// The login dialog stays centered while one window is resized through every size.
fn login_is_centered(model: &Fyndyr) {
    let mut window = Window::new();
    for size in SIZES.iter().chain(SIZES.iter().rev()) {
        let panels = window.show(model, *size);
        assert_centered(panels.login, *size, "the login dialog");
    }

    for size in SIZES {
        let panels = Window::new().show(model, size);
        assert_centered(panels.login, size, "the login dialog");
    }
}

fn confirm_is_centered(model: &Fyndyr) {
    let mut window = Window::new();
    for size in SIZES.iter().chain(SIZES.iter().rev()) {
        let panels = window.show(model, *size);
        assert_centered(panels.confirm, *size, "the host key prompt");
    }
}

#[test]
fn a_host_found_on_the_network_that_refuses_the_keys_gets_a_centered_dialog() {
    let mut model = model();
    send(&mut model, Message::RefreshNetwork);
    let generation = model.network_scan.advance();
    send(
        &mut model,
        Message::NetworkDeviceFound {
            generation,
            device: device(),
        },
    );
    model.selected_sidebar = SidebarSelection::Network;
    send(&mut model, Message::LoginToHost { host: host() });
    assert!(model.login_dialog_state.is_none(), "keys come first");
    answer(&mut model, key_attempt(), Err(refused()));
    assert!(model.login_dialog_state.is_some());
    login_is_centered(&model);
}

#[test]
fn a_host_with_no_user_name_to_try_gets_a_centered_dialog_at_once() {
    let mut model = model();
    model.selected_sidebar = SidebarSelection::Network;
    drop(open_login_dialog(host(), &mut model));
    assert!(model.login_dialog_state.is_some());
    login_is_centered(&model);
}

#[test]
fn a_saved_host_that_refuses_the_keys_gets_a_centered_dialog_in_its_host_view() {
    let mut model = model();
    let item = restore(&mut model);
    pick(&mut model, &item);
    answer(&mut model, key_attempt(), Err(refused()));
    assert_eq!(model.selected_sidebar, SidebarSelection::Host);
    assert!(model.login_dialog_state.is_some());
    login_is_centered(&model);
}

#[test]
fn a_wrong_password_keeps_the_dialog_centered_with_its_message() {
    let mut model = model();
    drop(open_login_dialog(host(), &mut model));
    if let Some(dialog) = &mut model.login_dialog_state {
        dialog.username = "kenny".into();
    }
    send(&mut model, Message::ConnectHost);
    answer(&mut model, dialog_attempt(), Err(refused()));
    let dialog = model.login_dialog_state.as_ref().expect("still asking");
    assert!(dialog.error_message.is_some());
    login_is_centered(&model);
}

#[test]
fn a_long_error_message_keeps_the_dialog_centered() {
    let mut model = model();
    drop(open_login_dialog(host(), &mut model));
    send(
        &mut model,
        Message::UpdateLoginUsername {
            username: "kenny".into(),
        },
    );
    send(&mut model, Message::ConnectHost);
    answer(
        &mut model,
        dialog_attempt(),
        Err(ConnectError::Failed("no route to host ".repeat(40))),
    );
    login_is_centered(&model);
}

#[test]
fn reconnecting_after_a_session_dropped_gets_a_centered_dialog() {
    let mut model = model();
    let item = restore(&mut model);
    // The network went away: the key attempt failed and an error toast is up
    pick(&mut model, &item);
    answer(
        &mut model,
        key_attempt(),
        Err(ConnectError::Failed("connection reset".into())),
    );
    assert!(model.login_dialog_state.is_none());
    assert!(matches!(
        model.host_connections.get(IP),
        Some(HostConnection::Disconnected { .. })
    ));

    pick(&mut model, &item);
    answer(&mut model, key_attempt(), Err(refused()));
    assert!(model.login_dialog_state.is_some());
    login_is_centered(&model);
}

#[test]
fn the_dialog_stays_centered_with_toasts_and_a_job_notice_on_screen() {
    let mut model = model();
    send(&mut model, Message::LoginToHost { host: host() });
    // An error toast from another host sits beside "Connecting to…"
    model.toasts.push(
        fyndyr::ui::toast::state::ToastKind::Error,
        "Couldn\u{2019}t connect to nas",
        "no route to host",
    );
    answer(&mut model, key_attempt(), Err(refused()));
    assert!(!model.toasts.items().is_empty() || model.login_dialog_state.is_some());
    login_is_centered(&model);
}

#[test]
fn the_host_key_prompt_is_centered_when_the_keys_hit_an_unknown_host() {
    let mut model = model();
    send(&mut model, Message::LoginToHost { host: host() });
    answer(&mut model, key_attempt(), Err(unknown_key()));
    assert!(model.confirm_dialog.is_some());
    assert!(model.login_dialog_state.is_none());
    confirm_is_centered(&model);
}

#[test]
fn the_host_key_prompt_is_centered_over_the_login_dialog() {
    let mut model = model();
    drop(open_login_dialog(host(), &mut model));
    send(
        &mut model,
        Message::UpdateLoginUsername {
            username: "kenny".into(),
        },
    );
    send(&mut model, Message::ConnectHost);
    answer(&mut model, dialog_attempt(), Err(unknown_key()));
    assert!(model.confirm_dialog.is_some());
    assert!(model.login_dialog_state.is_some(), "typed name is kept");
    login_is_centered(&model);
    confirm_is_centered(&model);
}

#[test]
fn the_dialog_does_not_depend_on_the_size_the_model_remembers() {
    // Before the first Resized event the dialog is placed by the space the window gives it
    for remembered in [
        Size::ZERO,
        Size::new(1.0, 1.0),
        Size::new(860.0, 600.0),
        Size::new(10_000.0, 10_000.0),
    ] {
        let mut model = model();
        model.window_size = remembered;
        drop(open_login_dialog(host(), &mut model));
        login_is_centered(&model);
    }
}

#[test]
fn the_dialog_follows_a_resize_that_has_just_happened() {
    let mut model = model();
    drop(open_login_dialog(host(), &mut model));
    let mut window = Window::new();
    let mut previous = SIZES[0];
    for size in SIZES {
        // The frame for the new size can come before or after the model hears about it
        let early = window.show(&model, size);
        assert_centered(early.login, size, "the login dialog");
        send(&mut model, Message::WindowResized { size });
        let late = window.show(&model, size);
        assert_centered(late.login, size, "the login dialog");
        let stale = window.show(&model, previous);
        assert_centered(stale.login, previous, "the login dialog");
        previous = size;
    }
}

#[test]
fn a_login_opened_right_after_startup_is_centered() {
    // Right after startup, before any Resized or scale event
    let mut model = model();
    let item = restore(&mut model);
    pick(&mut model, &item);
    answer(&mut model, key_attempt(), Err(refused()));
    login_is_centered(&model);

    send(
        &mut model,
        Message::WindowResized {
            size: Size::new(1920.0, 1080.0),
        },
    );
    send(&mut model, Message::WindowScaleKnown { factor: 2.0 });
    login_is_centered(&model);
}

/// The "Connecting to…" notice closes in the same update that opens the next dialog,
/// which is drawn with the widget state the notice left behind.
fn connecting_then(result: ConnectError) -> Fyndyr {
    let mut model = model();
    send(&mut model, Message::LoginToHost { host: host() });
    assert!(
        !model.toasts.items().is_empty(),
        "the connecting notice is up"
    );

    let mut window = Window::new();
    drop(window.show(&model, SIZES[2]));
    WINDOW.with(|w| *w.borrow_mut() = Some(window));
    let notice = model.toasts.items().first().map(|toast| toast.id);
    answer(
        &mut model,
        LoginAttempt {
            notice,
            ..key_attempt()
        },
        Err(result),
    );
    model
}

thread_local! {
    static WINDOW: std::cell::RefCell<Option<Window>> = const { std::cell::RefCell::new(None) };
}

fn next_frame(model: &Fyndyr, size: Size) -> Panels {
    WINDOW.with(|w| {
        let mut window = w.borrow_mut();
        window.as_mut().expect("a window").show(model, size)
    })
}

#[test]
fn the_host_key_prompt_that_replaces_the_connecting_notice_is_centered() {
    let model = connecting_then(unknown_key());
    assert!(model.confirm_dialog.is_some());
    assert!(model.toasts.items().is_empty(), "the notice came down");
    let size = SIZES[2];
    assert_centered(
        next_frame(&model, size).confirm,
        size,
        "the host key prompt",
    );
}

#[test]
fn the_login_dialog_that_replaces_the_connecting_notice_is_centered() {
    let model = connecting_then(refused());
    assert!(model.login_dialog_state.is_some());
    assert!(model.toasts.items().is_empty(), "the notice came down");
    let size = SIZES[2];
    assert_centered(next_frame(&model, size).login, size, "the login dialog");
}

#[derive(Clone, Copy, Debug)]
enum Step {
    NoticeUp,
    NoticeDown,
    LoginUp,
    LoginDown,
    TrustUp,
    TrustDown,
    InfoUp,
    InfoDown,
}

const STEPS: [Step; 8] = [
    Step::NoticeUp,
    Step::NoticeDown,
    Step::LoginUp,
    Step::LoginDown,
    Step::TrustUp,
    Step::TrustDown,
    Step::InfoUp,
    Step::InfoDown,
];

fn apply(model: &mut Fyndyr, notices: &mut Vec<u64>, step: Step) {
    match step {
        Step::NoticeUp => notices.push(model.toasts.push(
            fyndyr::ui::toast::state::ToastKind::Info,
            "Connecting to arch-station\u{2026}",
            "Logging in as \u{201c}kenny\u{201d} with your SSH keys",
        )),
        Step::NoticeDown => {
            if let Some(id) = notices.pop() {
                model.toasts.dismiss(id);
            }
        }
        Step::LoginUp => drop(open_login_dialog(host(), model)),
        Step::LoginDown => model.login_dialog_state = None,
        Step::TrustUp => {
            model.confirm_dialog = Some(ConfirmDialog::trust_host_key("arch-station", {
                match unknown_key() {
                    ConnectError::UnknownHostKey(key) => key,
                    other => panic!("{other:?}"),
                }
            }));
        }
        Step::TrustDown => model.confirm_dialog = None,
        Step::InfoUp => {
            model.info_overlay = Some(InfoOverlay::Network(NetworkInfo {
                kind: "Network".into(),
            }));
        }
        Step::InfoDown => model.info_overlay = None,
    }
}

fn is_centered(panel: Rectangle, size: Size) -> bool {
    (panel.center().x - size.width / 2.0).abs() <= 0.5
        && (panel.center().y - size.height / 2.0).abs() <= 0.5
}

/// In any order of notices, dialogs and windows (up to three steps), every dialog drawn is centered:
/// one frame's widget state must never move the next frame's dialog.
#[test]
fn dialogs_stay_centered_through_every_order_of_notices_dialogs_and_windows() {
    let size = SIZES[2];
    let mut window = Window::new();
    window.paints = false;
    let mut bad = Vec::new();
    for length in 1..=3u32 {
        let count = (STEPS.len() as u32).pow(length);
        for code in 0..count {
            let steps: Vec<Step> = (0..length)
                .map(|at| STEPS[(code / (STEPS.len() as u32).pow(at)) as usize % STEPS.len()])
                .collect();

            if !matches!(
                steps.last(),
                Some(Step::NoticeUp | Step::LoginUp | Step::TrustUp | Step::InfoUp)
            ) {
                continue;
            }

            window.cache = Some(Cache::new());
            let mut model = model();
            let mut notices = Vec::new();
            for (index, step) in steps.iter().enumerate() {
                apply(&mut model, &mut notices, *step);
                let panels = window.show(&model, size);
                let off = panels.modals.iter().any(|panel| !is_centered(*panel, size))
                    || (model.confirm_dialog.is_some()
                        && panels.confirm.is_none_or(|panel| !is_centered(panel, size)));
                if off {
                    if index + 1 == steps.len() {
                        bad.push(format!("{steps:?}"));
                    }
                    break;
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "off-center after: {:#?}",
        &bad[..bad.len().min(5)]
    );
}

#[test]
fn a_notice_stays_a_small_panel_in_the_corner_beside_a_dialog() {
    // "Connecting to…" is a small panel at the bottom right, inside the window
    for size in SIZES {
        for dialog in [Step::LoginUp, Step::TrustUp, Step::InfoUp] {
            let mut model = model();
            let mut notices = Vec::new();
            apply(&mut model, &mut notices, Step::NoticeUp);
            let mut window = Window::new();
            let alone = window.show(&model, size);
            apply(&mut model, &mut notices, dialog);
            let both = window.show(&model, size);
            for panels in [alone, both] {
                let [toast] = panels.toasts[..] else {
                    panic!("{dialog:?} at {size:?}: {:?}", panels.toasts);
                };
                assert_eq!(toast.width, NOTICE_WIDTH);
                assert!(toast.height < 200.0, "{toast:?} is a big box");
                assert!(toast.x >= 0.0 && toast.x + toast.width <= size.width);
                assert!(toast.y >= 0.0 && toast.y + toast.height <= size.height);
                assert!(toast.center().x > size.width / 2.0 || size.width < 700.0);
                assert!(toast.center().y > size.height / 2.0);
            }
        }
    }
}
