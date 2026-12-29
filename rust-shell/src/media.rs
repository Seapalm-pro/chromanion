//! Global Media Controller & Picture-in-Picture (PiP) state, target resolution, and WebView2 helpers.

use serde::Serialize;
use serde_json::json;
use wry::WebView;

const MAX_ARTWORK_URL_LEN: usize = 65_536;
const MAX_MEDIA_TEXT_LEN: usize = 240;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TabMediaState {
    pub has_media: bool,
    pub has_video: bool,
    pub is_playing: bool,
    pub in_pip: bool,
    pub can_pip: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub artwork_url: Option<String>,
    pub current_time: f64,
    pub duration: f64,
    pub is_live: bool,
    pub can_seek: bool,
    pub can_prev: bool,
    pub can_next: bool,
    pub updated_at_ms: u64,
}

impl TabMediaState {
    pub fn sanitize_text(raw: &str) -> String {
        raw.trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_MEDIA_TEXT_LEN)
            .collect()
    }

    pub fn is_relevant(&self, is_audible: bool) -> bool {
        is_audible || self.has_media || self.is_playing || self.in_pip
    }
}

/// Validates and normalizes an artwork URL from `MediaSession.metadata.artwork` or `<video poster>`.
/// Only `https://`, `http://`, and `data:image/` URLs within size bounds are accepted.
pub fn sanitize_artwork_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_ARTWORK_URL_LEN {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("data:image/")
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaControlAction {
    TogglePlay,
    Play,
    Pause,
    Prev,
    Next,
    SeekBack,
    SeekForward,
    SeekTo(f64),
    TogglePip,
    EnterPip,
    ExitPip,
}

impl MediaControlAction {
    pub fn from_str_and_value(action: &str, value: Option<f64>) -> Option<Self> {
        match action.trim().to_ascii_lowercase().as_str() {
            "toggle_play" => Some(Self::TogglePlay),
            "play" => Some(Self::Play),
            "pause" => Some(Self::Pause),
            "prev" | "previous" => Some(Self::Prev),
            "next" => Some(Self::Next),
            "seek_back" | "seek_backward" => Some(Self::SeekBack),
            "seek_forward" => Some(Self::SeekForward),
            "seek_to" | "seek" => {
                let sec = value?;
                if sec.is_finite() && sec >= 0.0 {
                    Some(Self::SeekTo(sec))
                } else {
                    None
                }
            }
            "toggle_pip" | "pip" => Some(Self::TogglePip),
            "enter_pip" => Some(Self::EnterPip),
            "exit_pip" => Some(Self::ExitPip),
            _ => None,
        }
    }

    pub fn is_pip_action(self) -> bool {
        matches!(self, Self::TogglePip | Self::EnterPip | Self::ExitPip)
    }

    pub fn as_js_expression(self) -> String {
        let (act, val_js) = match self {
            Self::TogglePlay => ("toggle_play", "null".to_string()),
            Self::Play => ("play", "null".to_string()),
            Self::Pause => ("pause", "null".to_string()),
            Self::Prev => ("prev", "null".to_string()),
            Self::Next => ("next", "null".to_string()),
            Self::SeekBack => ("seek_back", "10".to_string()),
            Self::SeekForward => ("seek_forward", "10".to_string()),
            Self::SeekTo(sec) => ("seek_to", format!("{:.3}", sec.max(0.0))),
            Self::TogglePip => ("toggle_pip", "null".to_string()),
            Self::EnterPip => ("enter_pip", "null".to_string()),
            Self::ExitPip => ("exit_pip", "null".to_string()),
        };
        format!(
            "(window.__chromanionMediaControl ? window.__chromanionMediaControl({act:?}, {val_js}) : Promise.resolve({{ ok: false, error: 'Contrôleur média indisponible sur cette page.' }}))"
        )
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MediaHubItem {
    pub tab_id: u64,
    pub window_id: u64,
    pub workspace_id: u64,
    pub workspace_name: String,
    pub workspace_color: String,
    pub is_active_tab: bool,
    pub is_current_window: bool,
    pub is_private: bool,
    pub tab_title: String,
    pub url: String,
    pub domain: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favicon_key: Option<String>,
    pub media_title: String,
    pub media_artist: String,
    pub media_album: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artwork_url: Option<String>,
    pub is_playing: bool,
    pub is_audible: bool,
    pub is_muted: bool,
    pub has_video: bool,
    pub can_pip: bool,
    pub in_pip: bool,
    pub current_time: f64,
    pub duration: f64,
    pub is_live: bool,
    pub can_seek: bool,
    pub can_prev: bool,
    pub can_next: bool,
    #[serde(skip_serializing)]
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MediaHubSnapshot {
    pub effective_theme: String,
    pub is_private: bool,
    pub accent_color: String,
    pub active_tab_id: Option<u64>,
    pub items: Vec<MediaHubItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
}

/// Orders Media Hub cards deterministically:
/// 1) Picture-in-Picture active
/// 2) Actively playing / audible
/// 3) Active tab in current window
/// 4) Current window before other windows
/// 5) Most recently updated media state
pub fn sort_media_hub_items(items: &mut [MediaHubItem]) {
    items.sort_by(|a, b| {
        b.in_pip
            .cmp(&a.in_pip)
            .then_with(|| (b.is_playing || b.is_audible).cmp(&(a.is_playing || a.is_audible)))
            .then_with(|| b.is_active_tab.cmp(&a.is_active_tab))
            .then_with(|| b.is_current_window.cmp(&a.is_current_window))
            .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
            .then_with(|| a.tab_id.cmp(&b.tab_id))
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipCandidate {
    pub tab_id: u64,
    pub is_current_window: bool,
    pub is_active: bool,
    pub in_pip: bool,
    pub is_playing: bool,
    pub can_pip: bool,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipDecision {
    Enter(u64),
    Exit(u64),
}

/// Smart Picture-in-Picture shortcut (`Alt+P`) target resolution:
/// 1. If the active tab is already in PiP -> exit PiP on the active tab.
/// 2. Else if the active tab has a playable video (`can_pip`) -> enter PiP on the active tab.
/// 3. Else if another tab is currently in PiP (prefer current window) -> exit PiP on that tab.
/// 4. Else if a background tab is playing a video (prefer current window) -> enter PiP on it.
/// 5. Else if any tab has a paused video (prefer current window) -> enter PiP on it.
pub fn resolve_pip_shortcut_target(
    active_tab_id: Option<u64>,
    candidates: &[PipCandidate],
) -> Option<PipDecision> {
    if let Some(aid) = active_tab_id {
        if let Some(c) = candidates.iter().find(|c| c.tab_id == aid) {
            if c.in_pip {
                return Some(PipDecision::Exit(aid));
            }
            if c.can_pip {
                return Some(PipDecision::Enter(aid));
            }
        }
    }

    // Exit any active PiP tab if active tab didn't claim PiP
    if let Some(pip_tab) = candidates
        .iter()
        .filter(|c| c.in_pip)
        .max_by_key(|c| (c.is_current_window, c.updated_at_ms))
    {
        return Some(PipDecision::Exit(pip_tab.tab_id));
    }

    // Otherwise enter PiP on the best available video tab (preferring current window & playing)
    candidates
        .iter()
        .filter(|c| c.can_pip)
        .max_by_key(|c| (c.is_current_window, c.is_playing, c.is_active, c.updated_at_ms))
        .map(|c| PipDecision::Enter(c.tab_id))
}

#[derive(Debug, Clone)]
pub struct MediaControlOutcome {
    pub ok: bool,
    pub in_pip: Option<bool>,
    pub is_playing: Option<bool>,
    pub error: Option<String>,
}

/// Attaches a native WebView2 `IsDocumentPlayingAudioChanged` listener so tab audio badges
/// and the Global Media Controller update instantaneously instead of waiting for periodic polls.
pub fn attach_webview2_audio_changed_handler<F>(
    webview: &WebView,
    on_changed: F,
) -> Result<(), String>
where
    F: Fn(bool) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::attach_audio_changed_com(webview, on_changed)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (webview, on_changed);
        Ok(())
    }
}

/// Executes a media or Picture-in-Picture action inside a tab WebView with Chromium transient
/// user activation (`Runtime.evaluate` with `userGesture: true, awaitPromise: true`), so
/// `video.requestPictureInPicture()` and `.play()` succeed reliably even from browser chrome or shortcuts.
pub fn execute_media_control_with_user_gesture<F>(
    webview: &WebView,
    action: MediaControlAction,
    on_done: F,
) where
    F: FnOnce(MediaControlOutcome) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::execute_media_cdp(webview, action, on_done);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let expr = action.as_js_expression();
        let _ = webview.evaluate_script(&expr);
        on_done(MediaControlOutcome {
            ok: true,
            in_pip: None,
            is_playing: None,
            error: None,
        });
    }
}

/// Pings a tab's in-page media observer to emit an up-to-date timestamp & playback snapshot.
/// Called only while the Media Hub popover is open (zero overhead otherwise).
pub fn query_tab_media_state(webview: &WebView) {
    let _ = webview.evaluate_script(
        "window.__chromanionQueryMediaState && window.__chromanionQueryMediaState();",
    );
}

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, IsDocumentPlayingAudioChangedEventHandler,
        Microsoft::Web::WebView2::Win32::ICoreWebView2_8,
    };
    use windows::core::{Interface, BOOL, HSTRING, PCWSTR};
    use wry::WebViewExtWindows;

    pub fn attach_audio_changed_com<F>(webview: &WebView, on_changed: F) -> Result<(), String>
    where
        F: Fn(bool) + 'static,
    {
        let wv = webview.webview();
        let wv8: ICoreWebView2_8 = wv
            .cast()
            .map_err(|e| format!("ICoreWebView2_8 unavailable: {e}"))?;
        let handler = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(
            move |sender, _args| {
                if let Some(core_wv) = sender {
                    unsafe {
                        if let Ok(core8) = core_wv.cast::<ICoreWebView2_8>() {
                            let mut playing = BOOL(0);
                            if core8.IsDocumentPlayingAudio(&mut playing).is_ok() {
                                on_changed(playing.as_bool());
                            }
                        }
                    }
                }
                Ok(())
            },
        ));
        let mut token = 0i64;
        unsafe { wv8.add_IsDocumentPlayingAudioChanged(&handler, &mut token) }
            .map_err(|e| format!("add_IsDocumentPlayingAudioChanged failed: {e}"))
    }

    pub fn execute_media_cdp<F>(webview: &WebView, action: MediaControlAction, on_done: F)
    where
        F: FnOnce(MediaControlOutcome) + 'static,
    {
        let expr = action.as_js_expression();
        let params = json!({
            "expression": expr,
            "userGesture": true,
            "awaitPromise": true,
            "returnByValue": true,
        })
        .to_string();

        let cb = Rc::new(RefCell::new(Some(on_done)));
        let cb_clone = Rc::clone(&cb);
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |hr, result_json| {
                let outcome = match hr {
                    Ok(()) => parse_cdp_media_outcome(&result_json),
                    Err(e) => MediaControlOutcome {
                        ok: false,
                        in_pip: None,
                        is_playing: None,
                        error: Some(format!("Erreur de contrôle média ({e})")),
                    },
                };
                if let Some(f) = cb_clone.borrow_mut().take() {
                    f(outcome);
                }
                Ok(())
            },
        ));

        let method = HSTRING::from("Runtime.evaluate");
        let params_h = HSTRING::from(&params);
        let wv = webview.webview();
        let call_res = unsafe {
            wv.CallDevToolsProtocolMethod(
                PCWSTR(method.as_ptr()),
                PCWSTR(params_h.as_ptr()),
                &handler,
            )
        };
        if call_res.is_err() {
            // Fallback to standard script evaluation if CDP is unavailable
            let _ = webview.evaluate_script(&expr);
            if let Some(f) = cb.borrow_mut().take() {
                f(MediaControlOutcome {
                    ok: true,
                    in_pip: None,
                    is_playing: None,
                    error: None,
                });
            }
        }
    }
}

fn parse_cdp_media_outcome(raw_json: &str) -> MediaControlOutcome {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_json) else {
        return MediaControlOutcome {
            ok: true,
            in_pip: None,
            is_playing: None,
            error: None,
        };
    };
    if let Some(exc) = val.get("exceptionDetails") {
        let msg = exc
            .pointer("/exception/description")
            .and_then(|v| v.as_str())
            .or_else(|| exc.get("text").and_then(|v| v.as_str()))
            .unwrap_or("Erreur lors du contrôle média.");
        return MediaControlOutcome {
            ok: false,
            in_pip: None,
            is_playing: None,
            error: Some(msg.to_string()),
        };
    }
    if let Some(res_val) = val.pointer("/result/value") {
        let ok = res_val.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
        let in_pip = res_val.get("in_pip").and_then(|v| v.as_bool());
        let is_playing = res_val.get("is_playing").and_then(|v| v.as_bool());
        let error = res_val
            .get("error")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string());
        return MediaControlOutcome {
            ok,
            in_pip,
            is_playing,
            error,
        };
    }
    MediaControlOutcome {
        ok: true,
        in_pip: None,
        is_playing: None,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_artwork_url_accepts_safe_schemes_and_rejects_unsafe() {
        assert_eq!(
            sanitize_artwork_url("https://i.ytimg.com/vi/abc/hqdefault.jpg"),
            Some("https://i.ytimg.com/vi/abc/hqdefault.jpg".to_string())
        );
        assert_eq!(
            sanitize_artwork_url("http://localhost:8080/thumb.png"),
            Some("http://localhost:8080/thumb.png".to_string())
        );
        assert_eq!(
            sanitize_artwork_url("data:image/png;base64,iVBORw0KGgo="),
            Some("data:image/png;base64,iVBORw0KGgo=".to_string())
        );
        assert_eq!(sanitize_artwork_url("javascript:alert(1)"), None);
        assert_eq!(sanitize_artwork_url("file:///C:/Windows/win.ini"), None);
        assert_eq!(sanitize_artwork_url("data:text/html,<script>1</script>"), None);
        assert_eq!(sanitize_artwork_url("   "), None);
    }

    #[test]
    fn resolve_pip_shortcut_target_prioritizes_active_then_existing_pip_then_playing_video() {
        // 1. Active tab already in PiP -> exit PiP on active tab
        let c1 = vec![
            PipCandidate {
                tab_id: 1,
                is_current_window: true,
                is_active: true,
                in_pip: true,
                is_playing: true,
                can_pip: true,
                updated_at_ms: 100,
            },
            PipCandidate {
                tab_id: 2,
                is_current_window: true,
                is_active: false,
                in_pip: false,
                is_playing: true,
                can_pip: true,
                updated_at_ms: 200,
            },
        ];
        assert_eq!(resolve_pip_shortcut_target(Some(1), &c1), Some(PipDecision::Exit(1)));

        // 2. Active tab has a playable video while another tab is in PiP -> switch PiP to active tab
        let c2 = vec![
            PipCandidate {
                tab_id: 1,
                is_current_window: true,
                is_active: true,
                in_pip: false,
                is_playing: true,
                can_pip: true,
                updated_at_ms: 100,
            },
            PipCandidate {
                tab_id: 2,
                is_current_window: true,
                is_active: false,
                in_pip: true,
                is_playing: true,
                can_pip: true,
                updated_at_ms: 200,
            },
        ];
        assert_eq!(resolve_pip_shortcut_target(Some(1), &c2), Some(PipDecision::Enter(1)));

        // 3. Active tab has NO video while a background tab is in PiP -> exit PiP on background tab
        let c3 = vec![
            PipCandidate {
                tab_id: 1,
                is_current_window: true,
                is_active: true,
                in_pip: false,
                is_playing: false,
                can_pip: false,
                updated_at_ms: 100,
            },
            PipCandidate {
                tab_id: 2,
                is_current_window: true,
                is_active: false,
                in_pip: true,
                is_playing: true,
                can_pip: true,
                updated_at_ms: 200,
            },
        ];
        assert_eq!(resolve_pip_shortcut_target(Some(1), &c3), Some(PipDecision::Exit(2)));

        // 4. Active tab has NO video, no PiP active, background tab is playing a video -> enter PiP on playing video
        let c4 = vec![
            PipCandidate {
                tab_id: 2,
                is_current_window: true,
                is_active: false,
                in_pip: false,
                is_playing: false,
                can_pip: true,
                updated_at_ms: 500,
            },
            PipCandidate {
                tab_id: 3,
                is_current_window: true,
                is_active: false,
                in_pip: false,
                is_playing: true,
                can_pip: true,
                updated_at_ms: 200,
            },
        ];
        assert_eq!(resolve_pip_shortcut_target(Some(1), &c4), Some(PipDecision::Enter(3)));

        // 5. No video anywhere -> None
        assert_eq!(resolve_pip_shortcut_target(Some(1), &[]), None);
    }

    #[test]
    fn media_control_action_parsing_and_cdp_outcome_parsing() {
        assert_eq!(
            MediaControlAction::from_str_and_value("toggle_play", None),
            Some(MediaControlAction::TogglePlay)
        );
        assert_eq!(
            MediaControlAction::from_str_and_value("seek_to", Some(42.5)),
            Some(MediaControlAction::SeekTo(42.5))
        );
        assert_eq!(MediaControlAction::from_str_and_value("seek_to", Some(-3.0)), None);
        assert_eq!(MediaControlAction::from_str_and_value("unknown", None), None);

        let parsed = parse_cdp_media_outcome(
            r#"{"result":{"type":"object","value":{"ok":true,"in_pip":true,"is_playing":true}}}"#,
        );
        assert!(parsed.ok);
        assert_eq!(parsed.in_pip, Some(true));
        assert_eq!(parsed.is_playing, Some(true));
        assert!(parsed.error.is_none());

        let err = parse_cdp_media_outcome(
            r#"{"result":{"type":"object","value":{"ok":false,"error":"Aucune vidéo disponible"}}}"#,
        );
        assert!(!err.ok);
        assert_eq!(err.error.as_deref(), Some("Aucune vidéo disponible"));
    }

    #[test]
    fn sort_media_hub_items_orders_pip_then_playing_then_active() {
        let mk = |tab_id: u64, in_pip: bool, is_playing: bool, is_active: bool| MediaHubItem {
            tab_id,
            window_id: 1,
            workspace_id: 1,
            workspace_name: "Principal".into(),
            workspace_color: "#2563eb".into(),
            is_active_tab: is_active,
            is_current_window: true,
            is_private: false,
            tab_title: format!("Tab {tab_id}"),
            url: format!("https://example.com/{tab_id}"),
            domain: "example.com".into(),
            favicon_key: None,
            media_title: format!("Media {tab_id}"),
            media_artist: String::new(),
            media_album: String::new(),
            artwork_url: None,
            is_playing,
            is_audible: is_playing,
            is_muted: false,
            has_video: true,
            can_pip: true,
            in_pip,
            current_time: 0.0,
            duration: 120.0,
            is_live: false,
            can_seek: true,
            can_prev: false,
            can_next: false,
            updated_at_ms: tab_id * 10,
        };
        let mut items = vec![
            mk(1, false, false, false),
            mk(2, false, true, false),
            mk(3, true, true, false),
            mk(4, false, true, true),
        ];
        sort_media_hub_items(&mut items);
        let ids: Vec<u64> = items.iter().map(|i| i.tab_id).collect();
        assert_eq!(ids, vec![3, 4, 2, 1]);
    }
}
