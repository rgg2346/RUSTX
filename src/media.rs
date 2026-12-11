use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_foundation::{NSError, NSString};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};
use serde_json::json;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaMode {
    Standard,
    #[default]
    LightPhotos,
    NoVideo,
    TextOnly,
}

impl MediaMode {
    pub fn title(self) -> &'static str {
        match self {
            Self::Standard => "Standar",
            Self::LightPhotos => "Foto hemat",
            Self::NoVideo => "Tanpa video",
            Self::TextOnly => "Teks saja",
        }
    }

    pub fn from_menu(id: &str) -> Option<Self> {
        match id {
            "standard" => Some(Self::Standard),
            "light-photos" => Some(Self::LightPhotos),
            "no-video" => Some(Self::NoVideo),
            "text-only" => Some(Self::TextOnly),
            _ => None,
        }
    }

    fn content_rules(self) -> Option<(&'static str, &'static [&'static str])> {
        const PATTERNS: &[&str] = &[
            "^https?://video[.]twimg[.]com/",
            "^https?://video[.]x[.]com/",
            "^https?://pbs[.]twimg[.]com/ext_tw_video_thumb/",
            "^https?://pbs[.]twimg[.]com/amplify_video_thumb/",
            "^https?://pbs[.]twimg[.]com/tweet_video_thumb/",
            "^https?://pbs[.]twimg[.]com/media/",
        ];
        match self {
            Self::Standard | Self::LightPhotos => None,
            Self::NoVideo => Some(("timeline-rust-no-video-v2", &PATTERNS[..2])),
            Self::TextOnly => Some(("timeline-rust-text-only-v1", PATTERNS)),
        }
    }

    pub fn compile(
        self,
        main_thread: MainThreadMarker,
        finish: impl Fn(Result<Option<&WKContentRuleList>, ()>) + 'static,
    ) {
        let Some((identifier, patterns)) = self.content_rules() else {
            finish(Ok(None));
            return;
        };

        let rules = patterns
            .iter()
            .map(|pattern| {
                json!({
                    "trigger": { "url-filter": pattern },
                    "action": { "type": "block" },
                })
            })
            .collect::<Vec<_>>();
        // The main-thread marker and the completion block keep all WebKit calls on the UI thread.
        unsafe {
            let Some(store) = WKContentRuleListStore::defaultStore(main_thread) else {
                finish(Err(()));
                return;
            };
            let callback = RcBlock::new(move |list: *mut WKContentRuleList, _: *mut NSError| {
                // WebKit owns the returned rule list for the duration of this callback.
                finish(list.as_ref().map(Some).ok_or(()));
            });
            store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&NSString::from_str(identifier)),
                Some(&NSString::from_str(&json!(rules).to_string())),
                Some(&callback),
            );
        }
    }
}
