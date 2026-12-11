mod media;
mod site;

use std::{error::Error, sync::Mutex, time::Duration};

use dispatch2::DispatchQueue;
use media::MediaMode;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSBundle, NSString};
use objc2_web_kit::{
    WKAudiovisualMediaTypes, WKContentRuleList, WKContentWorld, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use site::{READER_BUNDLE_ID, READER_NAME, home, open_in_browser, profile_identifier};
use tauri::{
    AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    menu::{Menu, MenuBuilder, MenuItem, SubmenuBuilder},
    webview::NewWindowResponse,
};

const PARK_AFTER: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
struct Browser {
    generation: u64,
    active: Option<(WebviewWindow, MediaMode)>,
    replacing: bool,
    blur_generation: u64,
    parked: bool,
}

fn is_away(window: &WebviewWindow, main_thread: MainThreadMarker) -> bool {
    window.is_minimized().unwrap_or(false)
        || !window.is_visible().unwrap_or(true)
        || NSApplication::sharedApplication(main_thread).isHidden()
}

fn park_after() -> Duration {
    std::env::var("TIMELINE_READER_PARK_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .filter(|seconds| *seconds > 0)
        .map(Duration::from_secs)
        .unwrap_or(PARK_AFTER)
}

fn handle_window_focus(app: &AppHandle, window: &WebviewWindow, focused: bool) {
    let browser = app.state::<Mutex<Browser>>();
    let mut state = browser.lock().expect("browser state is available");
    if state.replacing
        || state.active.as_ref().map(|(active, _)| active.label()) != Some(window.label())
    {
        return;
    }
    state.blur_generation += 1;
    let generation = state.blur_generation;
    if focused {
        if MainThreadMarker::new().is_some_and(|main_thread| is_away(window, main_thread)) {
            return;
        }
        if state.parked {
            state.parked = false;
            drop(state);
            if let Err(error) = window.navigate(home()) {
                eprintln!("Could not resume the feed: {error}");
            }
        }
        return;
    }
    drop(state);

    let app = app.clone();
    let window = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(park_after());
        let on_main = app.clone();
        if let Err(error) = app.run_on_main_thread(move || {
            let Some(main_thread) = MainThreadMarker::new() else {
                return;
            };
            let browser = on_main.state::<Mutex<Browser>>();
            let mut state = browser.lock().expect("browser state is available");
            if state.blur_generation != generation
                || state.replacing
                || state.parked
                || state.active.as_ref().map(|(active, _)| active.label()) != Some(window.label())
                || !is_away(&window, main_thread)
            {
                return;
            }
            state.parked = true;
            drop(state);
            if let Err(error) = window.navigate(Url::parse("about:blank").expect("valid URL")) {
                eprintln!("Could not park the feed: {error}");
                let browser = on_main.state::<Mutex<Browser>>();
                browser.lock().expect("browser state is available").parked = false;
            }
        }) {
            eprintln!("Could not schedule the idle transition: {error}");
        }
    });
}

fn show_window(
    app: &AppHandle,
    main_thread: MainThreadMarker,
    generation: u64,
    mode: MediaMode,
    rules: Option<&WKContentRuleList>,
) -> tauri::Result<()> {
    let browser = app.state::<Mutex<Browser>>();
    let previous = {
        let state = browser.lock().expect("browser state is available");
        if state.generation != generation {
            return Ok(());
        }
        state.active.clone()
    };

    let identifier = profile_identifier(app)?;
    let configuration = unsafe {
        // The builder takes ownership of a retained configuration created on the AppKit thread.
        let configuration = WKWebViewConfiguration::new(main_thread);
        let profile = WKWebsiteDataStore::dataStoreForIdentifier(&identifier, main_thread);
        configuration.setWebsiteDataStore(&profile);
        configuration.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::All);
        let controller = configuration.userContentController();
        if let Some(rules) = rules {
            controller.addContentRuleList(rules);
        }
        if mode == MediaMode::LightPhotos {
            let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(main_thread),
                &NSString::from_str(include_str!("feed_photos.js")),
                WKUserScriptInjectionTime::AtDocumentStart,
                true,
                &WKContentWorld::defaultClientWorld(main_thread),
            );
            controller.addUserScript(&script);
        }
        configuration
    };

    let initial_url = if previous.is_some() {
        Url::parse("about:blank").expect("about:blank is a valid URL")
    } else {
        home()
    };
    let mut builder = WebviewWindowBuilder::new(
        app,
        format!("home-{generation}"),
        WebviewUrl::External(initial_url),
    )
    .title(format!("{} · {}", app.package_info().name, mode.title()))
    .inner_size(1020.0, 740.0)
    .min_inner_size(570.0, 460.0)
    .with_webview_configuration(configuration)
    .on_navigation(|url| url.scheme() == "https" || url.as_str() == "about:blank")
    .on_new_window(|url, _| {
        open_in_browser(&url);
        NewWindowResponse::Deny
    });

    if let Some((window, _)) = previous.as_ref() {
        builder = builder.visible(false);
        if let Ok(scale) = window.scale_factor() {
            if let Ok(size) = window.inner_size() {
                let size = size.to_logical::<f64>(scale);
                builder = builder.inner_size(size.width, size.height);
            }
            if let Ok(position) = window.outer_position() {
                let position = position.to_logical::<f64>(scale);
                builder = builder.position(position.x, position.y);
            }
        }
    }

    let window = builder.build()?;
    {
        let app = app.clone();
        let observed = window.clone();
        window.on_window_event(move |event| match event {
            WindowEvent::Focused(focused) => handle_window_focus(&app, &observed, *focused),
            WindowEvent::Resized(_) => {
                if let Some(main_thread) = MainThreadMarker::new() {
                    handle_window_focus(&app, &observed, !is_away(&observed, main_thread));
                }
            }
            _ => {}
        });
    }
    if std::env::var_os("TIMELINE_READER_INSPECT").is_some() {
        window.with_webview(|platform_view| {
            let view = unsafe { &*platform_view.inner().cast::<WKWebView>() };
            unsafe { view.setInspectable(true) };
        })?;
    }
    {
        let mut state = browser.lock().expect("browser state is available");
        state.active = Some((window.clone(), mode));
        state.replacing = previous.is_some();
        state.parked = false;
        state.blur_generation += 1;
    }

    if let Some((old, old_mode)) = previous {
        let app = app.clone();
        let replacement = window.clone();
        old.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                let app = app.clone();
                let replacement = replacement.clone();
                // The runtime releases the old WebView after its Destroyed listeners return.
                DispatchQueue::main().exec_async(move || {
                    {
                        let browser = app.state::<Mutex<Browser>>();
                        let mut state = browser.lock().expect("browser state is available");
                        let active_label = state.active.as_ref().map(|(window, _)| window.label());
                        if active_label != Some(replacement.label()) {
                            return;
                        }
                        state.replacing = false;
                    }
                    if let Err(error) = replacement
                        .show()
                        .and_then(|()| replacement.navigate(home()))
                        .and_then(|()| replacement.set_focus())
                    {
                        eprintln!("Could not restart the feed: {error}");
                    }
                });
            }
        });
        if let Err(error) = old.destroy() {
            let mut state = browser.lock().expect("browser state is available");
            state.active = Some((old, old_mode));
            state.replacing = false;
            drop(state);
            let _ = window.destroy();
            return Err(error);
        }
    }
    Ok(())
}

fn select_mode(app: &AppHandle, mode: MediaMode) {
    let Some(main_thread) = MainThreadMarker::new() else {
        eprintln!("Changing the webview requires the AppKit thread.");
        return;
    };
    let browser = app.state::<Mutex<Browser>>();
    let generation = {
        let mut state = browser.lock().expect("browser state is available");
        state.generation += 1;
        state.generation
    };

    let app = app.clone();
    mode.compile(main_thread, move |result| {
        let Some(main_thread) = MainThreadMarker::new() else {
            eprintln!("WebKit compiled rules outside the AppKit thread.");
            return;
        };
        let Ok(rules) = result else {
            if let Some((window, _)) = app
                .state::<Mutex<Browser>>()
                .lock()
                .ok()
                .and_then(|state| state.active.clone())
            {
                let _ = window.set_title(&format!(
                    "{} · Mode media gagal dimuat",
                    app.package_info().name
                ));
            }
            return;
        };
        if let Err(error) = show_window(&app, main_thread, generation, mode, rules) {
            eprintln!("Could not open Timeline Rust: {error}");
        }
    });
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let app_menu = SubmenuBuilder::new(app, &app.package_info().name)
        .hide()
        .hide_others()
        .separator()
        .quit()
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let back = MenuItem::with_id(app, "back", "Kembali", true, Some("CmdOrCtrl+["))?;
    let reload = MenuItem::with_id(app, "reload", "Muat ulang", true, Some("CmdOrCtrl+R"))?;
    let reset = MenuItem::with_id(
        app,
        "reset",
        "Mulai ulang feed",
        true,
        Some("CmdOrCtrl+Shift+R"),
    )?;
    let page = SubmenuBuilder::new(app, "Halaman")
        .text("home", "Beranda X")
        .items(&[&back, &reload, &reset])
        .separator()
        .text("open", "Buka di browser")
        .build()?;
    let media = SubmenuBuilder::new(app, "Media")
        .text("light-photos", MediaMode::LightPhotos.title())
        .text("standard", MediaMode::Standard.title())
        .text("no-video", MediaMode::NoVideo.title())
        .text("text-only", MediaMode::TextOnly.title())
        .build()?;

    MenuBuilder::new(app)
        .items(&[&app_menu, &edit, &page, &media])
        .build()
}

fn handle_menu(app: &AppHandle, event: tauri::menu::MenuEvent) {
    let browser = app.state::<Mutex<Browser>>();
    let active = {
        let state = browser.lock().expect("browser state is available");
        if state.replacing {
            return;
        }
        state.active.clone()
    };

    let id = event.id().as_ref();
    if let Some(mode) = MediaMode::from_menu(id) {
        select_mode(app, mode);
        return;
    }
    let Some((window, mode)) = active else {
        return;
    };

    let result = match id {
        "home" => window.navigate(home()),
        "reload" => window.reload(),
        "reset" => {
            select_mode(app, mode);
            Ok(())
        }
        "open" => {
            open_in_browser(&window.url().unwrap_or_else(|_| home()));
            Ok(())
        }
        "back" => window.with_webview(|platform_view| {
            // Tauri guarantees a live WKWebView pointer on the main thread for this callback.
            let view = unsafe { &*platform_view.inner().cast::<WKWebView>() };
            unsafe {
                if view.canGoBack() {
                    let _ = view.goBack();
                }
            }
        }),
        _ => Ok(()),
    };
    if let Err(error) = result {
        eprintln!("Page action failed: {error}");
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut context = tauri::generate_context!();
    let bundle_id = NSBundle::mainBundle().bundleIdentifier();
    if bundle_id.is_some_and(|id| id.to_string() == READER_BUNDLE_ID) {
        context.config_mut().identifier = READER_BUNDLE_ID.into();
        context.config_mut().product_name = Some(READER_NAME.into());
        context.package_info_mut().name = READER_NAME.into();
    }

    tauri::Builder::default()
        .manage(Mutex::new(Browser::default()))
        .menu(menu)
        .on_menu_event(handle_menu)
        .setup(|app| {
            let main_thread = MainThreadMarker::new().ok_or("AppKit main thread unavailable")?;
            show_window(app.handle(), main_thread, 0, MediaMode::default(), None)?;
            Ok(())
        })
        .run(context)?;
    Ok(())
}
