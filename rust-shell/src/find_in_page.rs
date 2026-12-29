use wry::WebView;

/// Search options shared between the floating Find Bar, native WebView2 `ICoreWebView2Find`,
/// the JS fallback for older runtimes, and the internal `chromanion://` page finder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FindQueryOptions {
    pub query: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
}

/// 1-based active match index (`0` when there are no matches) and total match count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FindMatchState {
    pub active_match: u32,
    pub match_count: u32,
}

/// Normalizes WebView2 `ICoreWebView2Find` raw counters (`ActiveMatchIndex` is 1-based or `-1`,
/// `MatchCount` is `>= 0`) into a consistent `FindMatchState`.
pub fn normalize_find_counts(active_raw: i32, count_raw: i32) -> FindMatchState {
    let match_count = count_raw.max(0) as u32;
    let active_match = if match_count == 0 || active_raw <= 0 {
        0
    } else {
        (active_raw as u32).min(match_count)
    };
    FindMatchState {
        active_match,
        match_count,
    }
}

/// Wrapper around WebView2's native `ICoreWebView2Find` API (`ICoreWebView2_28::Find` +
/// `ICoreWebView2Environment15::CreateFindOptions`). Automatically unregisters COM event
/// handlers on `Drop`.
pub struct NativeFindSession {
    #[cfg(target_os = "windows")]
    inner: native::WinFindSession,
}

impl NativeFindSession {
    /// Attaches to a content tab `WebView` if the installed WebView2 Runtime exposes
    /// `ICoreWebView2_28` and `ICoreWebView2Environment15`. Returns `None` on older runtimes
    /// or non-Windows platforms so the caller can seamlessly use the JS fallback.
    pub fn attach<F>(webview: &WebView, on_update: F) -> Option<Self>
    where
        F: Fn(FindMatchState) + Clone + 'static,
    {
        #[cfg(target_os = "windows")]
        {
            native::WinFindSession::attach(webview, on_update).map(|inner| Self { inner })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (webview, on_update);
            None
        }
    }

    pub fn start<F>(&self, opts: &FindQueryOptions, on_started: F) -> Result<(), String>
    where
        F: FnOnce(FindMatchState) + 'static,
    {
        #[cfg(target_os = "windows")]
        {
            self.inner.start(opts, on_started)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (opts, on_started);
            Err("Native WebView2 Find unavailable on this platform".to_string())
        }
    }

    pub fn find_next(&self) -> Result<FindMatchState, String> {
        #[cfg(target_os = "windows")]
        {
            self.inner.find_next()
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err("Native WebView2 Find unavailable on this platform".to_string())
        }
    }

    pub fn find_previous(&self) -> Result<FindMatchState, String> {
        #[cfg(target_os = "windows")]
        {
            self.inner.find_previous()
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err("Native WebView2 Find unavailable on this platform".to_string())
        }
    }

    pub fn stop(&self) {
        #[cfg(target_os = "windows")]
        {
            self.inner.stop();
        }
    }
}

/// Evaluates a clean CSS Custom Highlight API fallback inside a content WebView when
/// `ICoreWebView2_28` is unavailable (e.g. older WebView2 Runtime). Reports results via
/// `FromContent::FindResult`.
pub fn fallback_js_start(webview: &WebView, opts: &FindQueryOptions, seq: u64) {
    let q_json = serde_json::to_string(&opts.query).unwrap_or_else(|_| "\"\"".to_string());
    let script = format!(
        r#"(() => {{
  const root = document.body || document.documentElement;
  const postRes = (active, total) => {{
    const msg = JSON.stringify({{ cmd: "find_result", seq: {seq}, active_match: active, match_count: total }});
    try {{
      if (window.ipc && typeof window.ipc.postMessage === "function") window.ipc.postMessage(msg);
      else if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(msg);
    }} catch (_) {{}}
  }};
  const st = (window.__chromanionFallbackFind ||= {{ ranges: [], index: -1, styleEl: null }});
  if (!st.styleEl && document.head) {{
    const el = document.createElement("style");
    el.id = "chromanion-fallback-find-style";
    el.textContent = "::highlight(chromanion-find){{background:rgba(250,204,21,0.45);color:inherit;}}::highlight(chromanion-find-active){{background:#f97316;color:#fff;}}";
    document.head.appendChild(el);
    st.styleEl = el;
  }}
  const clearHl = () => {{
    st.ranges = [];
    st.index = -1;
    if (window.CSS && CSS.highlights) {{
      CSS.highlights.delete("chromanion-find");
      CSS.highlights.delete("chromanion-find-active");
    }}
  }};
  const applyHl = () => {{
    if (!window.CSS || !CSS.highlights) return;
    if (!st.ranges.length) {{
      CSS.highlights.delete("chromanion-find");
      CSS.highlights.delete("chromanion-find-active");
      return;
    }}
    CSS.highlights.set("chromanion-find", new Highlight(...st.ranges));
    const active = st.ranges[st.index];
    if (active) {{
      CSS.highlights.set("chromanion-find-active", new Highlight(active));
      const el = active.startContainer.nodeType === 1 ? active.startContainer : active.startContainer.parentElement;
      if (el && el.scrollIntoView) el.scrollIntoView({{ block: "center", inline: "nearest", behavior: "smooth" }});
    }}
  }};
  st.step = (delta, stepSeq) => {{
    if (!st.ranges.length) {{ postRes(0, 0); return; }}
    st.index = (st.index + delta + st.ranges.length) % st.ranges.length;
    applyHl();
    const msg = JSON.stringify({{ cmd: "find_result", seq: stepSeq, active_match: st.index + 1, match_count: st.ranges.length }});
    try {{
      if (window.ipc && typeof window.ipc.postMessage === "function") window.ipc.postMessage(msg);
      else if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(msg);
    }} catch (_) {{}}
  }};
  st.stop = clearHl;

  const query = {q_json};
  const caseSensitive = {case_sensitive};
  const wholeWord = {whole_word};
  clearHl();
  if (!query || !root) {{ postRes(0, 0); return; }}

  const needle = caseSensitive ? query : query.toLowerCase();
  const isWordChar = (ch) => !!ch && /[\p{{L}}\p{{N}}_]/u.test(ch);
  const skipTags = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEXTAREA", "TEMPLATE"]);
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {{
    acceptNode(node) {{
      if (!node.nodeValue || !node.nodeValue.trim()) return NodeFilter.FILTER_REJECT;
      const p = node.parentElement;
      if (!p || skipTags.has(p.tagName)) return NodeFilter.FILTER_REJECT;
      const cs = getComputedStyle(p);
      if (cs.display === "none" || cs.visibility === "hidden") return NodeFilter.FILTER_REJECT;
      return NodeFilter.FILTER_ACCEPT;
    }}
  }});
  let node;
  while ((node = walker.nextNode())) {{
    const raw = node.nodeValue;
    const hay = caseSensitive ? raw : raw.toLowerCase();
    let pos = 0;
    while (pos <= hay.length - needle.length) {{
      const idx = hay.indexOf(needle, pos);
      if (idx === -1) break;
      const beforeOk = !wholeWord || idx === 0 || !isWordChar(raw[idx - 1]);
      const afterIdx = idx + needle.length;
      const afterOk = !wholeWord || afterIdx >= raw.length || !isWordChar(raw[afterIdx]);
      if (beforeOk && afterOk) {{
        const r = document.createRange();
        r.setStart(node, idx);
        r.setEnd(node, afterIdx);
        if (r.getClientRects().length > 0) st.ranges.push(r);
      }}
      pos = idx + Math.max(1, needle.length);
    }}
  }}
  if (st.ranges.length > 0) {{
    st.index = 0;
    applyHl();
    postRes(1, st.ranges.length);
  }} else {{
    postRes(0, 0);
  }}
}})();"#,
        seq = seq,
        q_json = q_json,
        case_sensitive = if opts.case_sensitive { "true" } else { "false" },
        whole_word = if opts.whole_word { "true" } else { "false" },
    );
    let _ = webview.evaluate_script(&script);
}

pub fn fallback_js_step(webview: &WebView, delta: i32, seq: u64) {
    let script = format!(
        "window.__chromanionFallbackFind && window.__chromanionFallbackFind.step({delta}, {seq});"
    );
    let _ = webview.evaluate_script(&script);
}

pub fn fallback_js_stop(webview: &WebView) {
    let _ = webview.evaluate_script(
        "window.__chromanionFallbackFind && window.__chromanionFallbackFind.stop();",
    );
}

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use webview2_com::{
        FindActiveMatchIndexChangedEventHandler, FindMatchCountChangedEventHandler,
        FindStartCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Environment15, ICoreWebView2Find, ICoreWebView2_2, ICoreWebView2_28,
        },
    };
    use windows::core::{Interface, HSTRING, PCWSTR};
    use wry::WebViewExtWindows;

    pub struct WinFindSession {
        find: ICoreWebView2Find,
        env15: ICoreWebView2Environment15,
        active_token: i64,
        count_token: i64,
    }

    fn read_state(find: &ICoreWebView2Find) -> FindMatchState {
        let mut active_raw: i32 = -1;
        let mut count_raw: i32 = 0;
        unsafe {
            let _ = find.ActiveMatchIndex(&mut active_raw);
            let _ = find.MatchCount(&mut count_raw);
        }
        normalize_find_counts(active_raw, count_raw)
    }

    impl WinFindSession {
        pub fn attach<F>(webview: &WebView, on_update: F) -> Option<Self>
        where
            F: Fn(FindMatchState) + Clone + 'static,
        {
            let wv = webview.webview();
            unsafe {
                let wv2: ICoreWebView2_2 = wv.cast().ok()?;
                let env = wv2.Environment().ok()?;
                let env15: ICoreWebView2Environment15 = env.cast().ok()?;
                let wv28: ICoreWebView2_28 = wv.cast().ok()?;
                let find = wv28.Find().ok()?;

                let on_active = on_update.clone();
                let active_handler =
                    FindActiveMatchIndexChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(f) = sender {
                            on_active(read_state(&f));
                        }
                        Ok(())
                    }));
                let mut active_token = 0i64;
                find.add_ActiveMatchIndexChanged(&active_handler, &mut active_token)
                    .ok()?;

                let count_handler =
                    FindMatchCountChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(f) = sender {
                            on_update(read_state(&f));
                        }
                        Ok(())
                    }));
                let mut count_token = 0i64;
                if find
                    .add_MatchCountChanged(&count_handler, &mut count_token)
                    .is_err()
                {
                    let _ = find.remove_ActiveMatchIndexChanged(active_token);
                    return None;
                }

                Some(Self {
                    find,
                    env15,
                    active_token,
                    count_token,
                })
            }
        }

        pub fn start<F>(&self, opts: &FindQueryOptions, on_started: F) -> Result<(), String>
        where
            F: FnOnce(FindMatchState) + 'static,
        {
            unsafe {
                let find_opts = self
                    .env15
                    .CreateFindOptions()
                    .map_err(|e| format!("CreateFindOptions failed: {e}"))?;
                let term = HSTRING::from(&opts.query);
                find_opts
                    .SetFindTerm(PCWSTR(term.as_ptr()))
                    .map_err(|e| format!("SetFindTerm failed: {e}"))?;
                let _ = find_opts.SetIsCaseSensitive(opts.case_sensitive);
                let _ = find_opts.SetShouldMatchWord(opts.whole_word);
                let _ = find_opts.SetShouldHighlightAllMatches(true);
                let _ = find_opts.SetSuppressDefaultFindDialog(true);

                let find_clone = self.find.clone();
                let mut cb_opt = Some(on_started);
                let completed = FindStartCompletedHandler::create(Box::new(move |_hr| {
                    if let Some(cb) = cb_opt.take() {
                        cb(read_state(&find_clone));
                    }
                    Ok(())
                }));

                self.find
                    .Start(&find_opts, &completed)
                    .map_err(|e| format!("ICoreWebView2Find::Start failed: {e}"))
            }
        }

        pub fn find_next(&self) -> Result<FindMatchState, String> {
            unsafe {
                self.find
                    .FindNext()
                    .map_err(|e| format!("ICoreWebView2Find::FindNext failed: {e}"))?;
                Ok(read_state(&self.find))
            }
        }

        pub fn find_previous(&self) -> Result<FindMatchState, String> {
            unsafe {
                self.find
                    .FindPrevious()
                    .map_err(|e| format!("ICoreWebView2Find::FindPrevious failed: {e}"))?;
                Ok(read_state(&self.find))
            }
        }

        pub fn stop(&self) {
            unsafe {
                let _ = self.find.Stop();
            }
        }
    }

    impl Drop for WinFindSession {
        fn drop(&mut self) {
            unsafe {
                let _ = self.find.remove_ActiveMatchIndexChanged(self.active_token);
                let _ = self.find.remove_MatchCountChanged(self.count_token);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_find_counts_handles_negative_and_zero() {
        assert_eq!(
            normalize_find_counts(-1, 0),
            FindMatchState {
                active_match: 0,
                match_count: 0,
            }
        );
        assert_eq!(
            normalize_find_counts(0, 5),
            FindMatchState {
                active_match: 0,
                match_count: 5,
            }
        );
        assert_eq!(
            normalize_find_counts(-1, -3),
            FindMatchState {
                active_match: 0,
                match_count: 0,
            }
        );
    }

    #[test]
    fn normalize_find_counts_clamps_valid_one_based_index() {
        assert_eq!(
            normalize_find_counts(1, 12),
            FindMatchState {
                active_match: 1,
                match_count: 12,
            }
        );
        assert_eq!(
            normalize_find_counts(15, 12),
            FindMatchState {
                active_match: 12,
                match_count: 12,
            }
        );
        assert_eq!(
            normalize_find_counts(3, 0),
            FindMatchState {
                active_match: 0,
                match_count: 0,
            }
        );
    }
}
