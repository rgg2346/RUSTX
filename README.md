# Timeline Rust

A macOS comparison app for Timeline Reader. Tauri and Rust host the official X Home page in one system WebKit view. The controls are native menu items. The X page has no Tauri capabilities or application commands.

## Build and run

Use macOS 14 or later with Rust and Apple Command Line Tools. The packaging script uses Cargo and standard macOS tools.

```sh
./scripts/build-app.sh
open "target/release/bundle/macos/Timeline Rust.app"
```

Sign in on X's website in Timeline Rust and select **For You**. The app has its own persistent WebKit profile and uses it again when the app reopens or the feed is reset.

The vendored Wry crate preserves the playback policy supplied by the app's native WebKit configuration.

## Upgrade an existing Timeline Reader

Use `./scripts/build-app.sh --reader` to build the Tauri version with Timeline Reader's existing macOS bundle identity. Quit Timeline Reader and back up its current app bundle before replacing it with the new `.app`. The upgrade reads the stored WebKit profile identifier from Timeline Reader's preferences and opens that profile directly. The original session remains subject to X's expiration and sign-out rules.

## Controls

- **Halaman** provides Home, Back, Reload, Restart feed, and Open in browser. Restart feed returns to Home by loading X in a fresh WebView after the previous one closes.
- **Foto hemat** is the default media mode. It uses smaller versions of post photos in X Home, including For You. Opening a photo requests its original resolution in X's photo viewer, with the site's normal image as a fallback. Video thumbnails stay visible and playback starts on user interaction.
- **Standar** uses X's regular photo sizes with click-to-play. **Tanpa video** blocks the video CDN and keeps thumbnails. **Teks saja** also blocks post photos and known video thumbnail URLs. Selecting a mode replaces the WebView, preserves the browsing profile, and shows the active mode in the window title.
- When the window stays minimized or the app stays hidden for five minutes, Timeline Reader unloads X Home from the WebView. Opening the window loads Home again with the same persistent WebKit profile. This may release some page memory while the app is away; WebKit decides when its processes return memory to macOS. The current scroll position and any unfinished post are lost. For a short diagnostic run, set `TIMELINE_READER_PARK_SECONDS` to a positive number before launching the app.

## Compare memory

Run one wrapper at a time. Use the same account, feed, window size, media mode, autoplay setting, and scroll duration. Record the app, WebContent, Graphics and Media, and Networking processes in Activity Monitor after one minute idle and after scrolling. Repeat each run before drawing a conclusion.

Both apps use system WebKit and require a user gesture to start audio or video. Compare the same media mode and keep X's website autoplay setting the same in both wrappers.
