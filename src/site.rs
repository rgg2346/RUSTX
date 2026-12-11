use std::{io, process::Command};

use objc2::{AnyThread, rc::Retained};
use objc2_foundation::{NSString, NSUUID, NSUserDefaults};
use tauri::{AppHandle, Url};

pub const HOME_URL: &str = "https://x.com/home";
pub const READER_BUNDLE_ID: &str = "local.timelinereader.app";
pub const READER_NAME: &str = "Timeline Reader";

const PROFILE_ID: [u8; 16] = [
    0xbb, 0x77, 0x7f, 0x4e, 0xe5, 0x88, 0x48, 0x1c, 0x99, 0x12, 0x06, 0xb0, 0x89, 0xba, 0xba, 0x2d,
];

pub fn home() -> Url {
    Url::parse(HOME_URL).expect("the fixed X Home URL is valid")
}

pub fn open_in_browser(url: &Url) {
    if matches!(url.scheme(), "http" | "https") {
        let _ = Command::new("/usr/bin/open").arg(url.as_str()).spawn();
    }
}

pub fn profile_identifier(app: &AppHandle) -> io::Result<Retained<NSUUID>> {
    if app.config().identifier != READER_BUNDLE_ID {
        return Ok(NSUUID::from_bytes(PROFILE_ID));
    }

    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str("XWebsiteProfileIdentifier"))
        .and_then(|identifier| NSUUID::initWithUUIDString(NSUUID::alloc(), &identifier))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Timeline Reader profile not found"))
}
