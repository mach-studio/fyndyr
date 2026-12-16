// House rule: no bare unwrap() in the app. Set here, not in Cargo.toml, so integration tests aren't covered.
#![warn(clippy::unwrap_used)]

use fyndyr::app::launch::LaunchPlan;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::settings::{resolve_home_dir, write_atomically, Settings};
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::hosts::connection::HostConnection;
use fyndyr::hosts::host::Host;
use fyndyr::services::file_ops::download_cache::{
    clear_download_cache, download_cache_root, remove_old_download_cache_in_background,
    trim_download_cache_in_background,
};
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::services::persistence::layout::{
    restore_layout, saved_window_size, DEFAULT_WINDOW_SIZE, MIN_WINDOW_SIZE,
};
use fyndyr::services::persistence::sidebar::load_sidebar;
use fyndyr::ui::fonts::{default_font, BUNDLED_FONTS};
use fyndyr::ui::shared::window_buttons::shows_window_controls;
use fyndyr::ui::toast::state::ToastKind;
use fyndyr::utils::{is_trash_empty, DEFAULT_LOG_FILTER};
use iced::{event, window, Result, Subscription, Task};
use std::fs;
use std::path::PathBuf;
use tracing_subscriber::{fmt, EnvFilter};

/// Copies the default settings installed by the PKGBUILD.
/// Without a config folder (no HOME) the built-in defaults are used instead.
fn init_config() {
    let Some(settings_path) = Settings::config_path() else {
        return;
    };
    if !settings_path.exists() {
        if let Ok(defaults) = fs::read("/usr/share/fyndyr/settings.toml") {
            if let Err(e) = write_atomically(&settings_path, &defaults) {
                eprintln!("Couldn't copy the default settings.toml: {e}");
            }
        }
    }
}

/// Sets up logging: warnings from everything, and Fyndyr's own messages at info (see `DEFAULT_LOG_FILTER`).
/// RUST_LOG can ask for more. Colors only when stderr is a terminal.
fn init_tracing() {
    use std::io::IsTerminal;
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER));
    fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_line_number(true)
        .with_target(true)
        .with_ansi(std::io::stderr().is_terminal())
        .compact()
        .init();
}

pub fn main() -> Result {
    init_config();
    init_tracing();
    tracing::info!("Application starting...");

    let (settings, settings_problem) = Settings::load();
    let font = default_font(&settings);

    // Parses the %F paths once and launches extra windows before iced calls boot.
    let mut launch = LaunchPlan::from_args(std::env::args_os().skip(1));
    launch.spawn_additional_windows();
    let folder = launch.folders.first().cloned();
    let launch_problems = launch.problems;

    let window_size = Schema::new()
        .map(|schema| saved_window_size(&schema))
        .unwrap_or(DEFAULT_WINDOW_SIZE);

    let clear_cache_on_quit = settings.clear_download_cache_on_quit;

    let result = iced::application(
        move || {
            boot(
                settings.clone(),
                settings_problem.clone(),
                folder.clone(),
                launch_problems.clone(),
            )
        },
        update,
        view,
    )
    .title(fyndyr::ui::navigation::title::window_title)
    .theme(|model: &Fyndyr| model.settings.theme())
    .font(font)
    .scale_factor(|model: &Fyndyr| model.settings.scale_factor)
    .window(window::Settings {
        size: window_size,
        min_size: Some(MIN_WINDOW_SIZE),
        exit_on_close_request: false,
        // Wayland and X11 match the window to fyndyr.desktop by this id, for the icon and name
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: "fyndyr".to_string(),
            ..Default::default()
        },
        ..Default::default()
    })
    .subscription(|model: &Fyndyr| {
        Subscription::batch([
            event::listen().map(|event| Message::Event { event }),
            window::resize_events().map(|(_id, size)| Message::WindowResized { size }),
            window::close_requests().map(|_| Message::ExitProgram),
            if model.autoscroll.is_some() {
                window::frames().map(|_| Message::AutoScroll)
            } else {
                Subscription::none()
            },
        ])
    })
    .run();

    if clear_cache_on_quit {
        if let Some(root) = download_cache_root() {
            match clear_download_cache(&root) {
                Ok(()) => tracing::info!("Emptied the download cache"),
                Err(e) => tracing::warn!("Couldn't empty the download cache: {e}"),
            }
        }
    }
    result
}

fn boot(
    settings: Settings,
    settings_problem: Option<String>,
    folder: Option<PathBuf>,
    launch_problems: Vec<String>,
) -> (Fyndyr, Task<Message>) {
    let mut model = Fyndyr::new(&settings);
    // Only the launched app uses the persistent sidebar and layout
    model.schema = Schema::open_user_or_memory();

    model.settings_path = Settings::config_path();
    // Hyprland draws no close button, so the sidebar gets one
    model.show_window_controls = shows_window_controls(|name| std::env::var_os(name));

    for problem in launch_problems {
        tracing::warn!("{problem}");
        model.toasts.push(
            ToastKind::Error,
            "Couldn't open a requested folder",
            problem,
        );
    }

    // A settings.toml with a mistake is left alone and reported
    if let Some(problem) = settings_problem {
        model.toasts.push(
            ToastKind::Error,
            "Settings couldn\u{2019}t be read",
            problem,
        );
    }

    let (home_dir, problem) = resolve_home_dir(&settings.home_dir, dirs::home_dir().as_deref());
    if let Some(problem) = problem {
        tracing::warn!("{problem}");
        model
            .toasts
            .push(ToastKind::Error, "Home folder not found", problem);
    }

    // Favorites and remote hosts from fyndyr.db
    load_sidebar(&home_dir, &mut model);
    model.trash_is_empty = is_trash_empty();

    trim_download_cache_in_background(settings.download_cache_max_bytes(), Vec::new());

    // Migrates the old ~/.cache/Fyndyr to lowercase
    remove_old_download_cache_in_background();

    model.host_connections.insert(
        model.host_ip.clone(),
        HostConnection::Disconnected {
            host: Host::local(),
        },
    );

    // Restores the last view, widths and place; lists the command-line folder, else the last one (or Home)
    let task = Task::batch(vec![
        Task::batch(BUNDLED_FONTS.map(|font| iced::font::load(font).discard())),
        restore_layout(&home_dir, folder, &mut model),
        window::oldest()
            .and_then(window::scale_factor)
            .map(|factor| Message::WindowScaleKnown { factor }),
    ]);

    (model, task)
}
