// Chromanion Extension Runtime Compatibility Layer
// Injected automatically into staged extension Service Workers and Extension Pages.
// Keeps working native WebView2 APIs (storage.local, runtime, declarativeNetRequest, cookies,
// scripting, alarms, i18n, permissions) intact while mapping browser-host APIs
// (tabs, windows, tabGroups, action, bookmarks, history, downloads, contextMenus,
// sessions, commands, notifications) to the Chromanion Rust runtime.
(function initChromanionExtensionRuntime(BRIDGE_URL, BRIDGE_TOKEN, EXT_KEY) {
  if (globalThis.__chromanionBridgeInstalled) return;
  globalThis.__chromanionBridgeInstalled = true;

  const chromeObj = (globalThis.chrome = globalThis.chrome || {});
  const origTabs = chromeObj.tabs ? Object.assign({}, chromeObj.tabs) : null;
  const origScripting = chromeObj.scripting ? Object.assign({}, chromeObj.scripting) : null;
  const origRuntime = chromeObj.runtime || null;

  // Lock bridged namespaces on `chrome` so Chromium/WebView2's asynchronous
  // UpdateBindings() cannot silently clobber them back to native stubs mid-session.
  function installChromeNamespace(name, apiObj) {
    try {
      Object.defineProperty(chromeObj, name, {
        get() { return apiObj; },
        set() {},
        enumerable: true,
        configurable: false,
      });
    } catch (_) {
      try {
        Object.defineProperty(chromeObj, name, { value: apiObj, enumerable: true, configurable: true, writable: true });
      } catch (_) {
        try { chromeObj[name] = apiObj; } catch (_) {}
      }
    }
  }

  // Bijection between Chromanion Rust tab IDs and WebView2 native tab IDs
  const rustToNativeTab = new Map();
  const nativeToRustTab = new Map();
  const knownNativeTabIds = new Set();
  const nativeTabUrls = new Map();

  function rpc(method, args) {
    return fetch(BRIDGE_URL + "/rpc", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "X-Chromanion-Token": BRIDGE_TOKEN,
      },
      body: JSON.stringify({
        ext_key: EXT_KEY,
        wv2_id: (origRuntime && origRuntime.id) || null,
        method,
        args: args || [],
      }),
    })
      .then((res) => {
        if (!res.ok) throw new Error("Chromanion runtime HTTP " + res.status);
        return res.json();
      })
      .then((data) => {
        if (!data || !data.ok) {
          throw new Error((data && data.error) || "Chromanion extension RPC failed");
        }
        return data.result;
      });
  }

  // Helper supporting both Manifest V3 Promises and legacy callback(result) style
  function withCallback(promise, callback) {
    if (typeof callback === "function") {
      promise.then(
        (res) => {
          try { callback(res); } catch (_) {}
        },
        (err) => {
          const msg = String((err && err.message) || err || "Unknown error");
          if (chromeObj.runtime) {
            try { chromeObj.runtime.lastError = { message: msg }; } catch (_) {}
          }
          try { callback(undefined); } catch (_) {}
          if (chromeObj.runtime) {
            try { delete chromeObj.runtime.lastError; } catch (_) {}
          }
        }
      );
      return;
    }
    return promise;
  }

  function createEvent() {
    const listeners = new Set();
    return {
      addListener(fn) { if (typeof fn === "function") listeners.add(fn); },
      removeListener(fn) { listeners.delete(fn); },
      hasListener(fn) { return listeners.has(fn); },
      hasListeners() { return listeners.size > 0; },
      _emit(...args) {
        for (const fn of Array.from(listeners)) {
          try { fn(...args); } catch (e) { console.warn("[chromanion-ext] listener error:", e); }
        }
      },
    };
  }

  function resolveExtensionUrl(url) {
    if (typeof url !== "string") return url;
    const trimmed = url.trim();
    if (!trimmed) return trimmed;
    if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(trimmed)) return trimmed;
    if (trimmed.startsWith("//")) return "https:" + trimmed;
    if (origRuntime && typeof origRuntime.getURL === "function") {
      try {
        return origRuntime.getURL(trimmed.replace(/^\.?\//, ""));
      } catch (_) {}
    }
    return trimmed;
  }

  // Discover native WebView2 tab IDs so chrome.tabs.sendMessage & scripting.executeScript
  // reach the real WebView2 content script world.
  function queryNativeTabsSafe() {
    if (!origTabs || typeof origTabs.query !== "function") {
      return Promise.resolve([]);
    }
    return new Promise((resolve) => {
      try {
        let settled = false;
        const done = (tabs) => {
          if (settled) return;
          settled = true;
          resolve(Array.isArray(tabs) ? tabs : []);
        };
        const ret = origTabs.query({}, done);
        if (ret && typeof ret.then === "function") {
          ret.then(done, () => done([]));
        }
      } catch (_) {
        resolve([]);
      }
    });
  }

  function normalizeUrlForMatch(u) {
    if (!u || typeof u !== "string") return "";
    return u.replace(/\/$/, "");
  }

  function stripFragment(u) {
    if (!u || typeof u !== "string") return "";
    const idx = u.indexOf("#");
    return (idx >= 0 ? u.slice(0, idx) : u).replace(/\/$/, "");
  }

  function linkTabIds(rustId, nativeId, url) {
    if (typeof rustId !== "number" || typeof nativeId !== "number") return;
    rustToNativeTab.set(rustId, nativeId);
    nativeToRustTab.set(nativeId, rustId);
    knownNativeTabIds.add(nativeId);
    if (url) nativeTabUrls.set(nativeId, url);
  }

  function forgetRustTab(rustId) {
    const nat = rustToNativeTab.get(rustId);
    rustToNativeTab.delete(rustId);
    if (typeof nat === "number") {
      nativeToRustTab.delete(nat);
      knownNativeTabIds.delete(nat);
      nativeTabUrls.delete(nat);
    }
  }

  function syncNativeTabIds(rustTabs, nativeTabs) {
    if (!Array.isArray(rustTabs) || !Array.isArray(nativeTabs)) return rustTabs;
    for (const nt of nativeTabs) {
      if (nt && typeof nt.id === "number") {
        knownNativeTabIds.add(nt.id);
        if (nt.url) nativeTabUrls.set(nt.id, nt.url);
      }
    }

    const usedNative = new Set();
    const pendingRust = [];

    // Pass 1: exact normalized URL match
    for (const rt of rustTabs) {
      if (rt.discarded) {
        forgetRustTab(rt.id);
        continue;
      }
      if (!rt.url) continue;
      const target = normalizeUrlForMatch(rt.url);
      const match = nativeTabs.find(
        (nt) =>
          nt &&
          typeof nt.id === "number" &&
          !usedNative.has(nt.id) &&
          normalizeUrlForMatch(nt.url) === target
      );
      if (match) {
        usedNative.add(match.id);
        linkTabIds(rt.id, match.id, match.url);
        rt._nativeTabId = match.id;
      } else {
        pendingRust.push(rt);
      }
    }

    // Pass 2: URL match ignoring #fragment
    const stillPending = [];
    for (const rt of pendingRust) {
      const target = stripFragment(rt.url);
      const match = nativeTabs.find(
        (nt) =>
          nt &&
          typeof nt.id === "number" &&
          !usedNative.has(nt.id) &&
          stripFragment(nt.url) === target
      );
      if (match) {
        usedNative.add(match.id);
        linkTabIds(rt.id, match.id, match.url);
        rt._nativeTabId = match.id;
      } else {
        stillPending.push(rt);
      }
    }

    // Pass 3: active tab fallback (non-extension, non-shell UI)
    for (const rt of stillPending) {
      if (!rt.active) continue;
      const match = nativeTabs.find(
        (nt) =>
          nt &&
          typeof nt.id === "number" &&
          !usedNative.has(nt.id) &&
          nt.url &&
          !nt.url.startsWith("chrome-extension://") &&
          !nt.url.includes("chromanion-ui.localhost")
      );
      if (match) {
        usedNative.add(match.id);
        linkTabIds(rt.id, match.id, match.url);
        rt._nativeTabId = match.id;
      }
    }

    return rustTabs;
  }

  let warmMapTimer = null;
  function scheduleWarmNativeTabMap() {
    if (!origTabs || typeof origTabs.query !== "function") return;
    if (warmMapTimer) return;
    warmMapTimer = setTimeout(() => {
      warmMapTimer = null;
      Promise.all([rpc("tabs.query", [{}]), queryNativeTabsSafe()])
        .then(([rustTabs, nativeTabs]) => syncNativeTabIds(rustTabs, nativeTabs))
        .catch(() => {});
    }, 80);
  }

  function toRustTabId(tabId) {
    if (typeof tabId !== "number") return tabId;
    return nativeToRustTab.has(tabId) ? nativeToRustTab.get(tabId) : tabId;
  }

  function toNativeTabIdSync(tabId) {
    if (typeof tabId !== "number") return tabId;
    if (rustToNativeTab.has(tabId)) return rustToNativeTab.get(tabId);
    return tabId;
  }

  async function ensureNativeTabId(tabId) {
    if (typeof tabId !== "number") return tabId;
    if (rustToNativeTab.has(tabId)) return rustToNativeTab.get(tabId);
    if (knownNativeTabIds.has(tabId)) return tabId;
    const [rustTabs, nativeTabs] = await Promise.all([
      rpc("tabs.query", [{}]),
      queryNativeTabsSafe(),
    ]);
    syncNativeTabIds(rustTabs, nativeTabs);
    if (rustToNativeTab.has(tabId)) return rustToNativeTab.get(tabId);
    return tabId;
  }

  function mapDetailsTabId(details) {
    if (!details || typeof details !== "object") return details || {};
    if (typeof details.tabId === "number") {
      return Object.assign({}, details, { tabId: toRustTabId(details.tabId) });
    }
    return details;
  }

  // ==================== chrome.tabs ====================
  const tabsEvents = {
    onCreated: createEvent(),
    onUpdated: createEvent(),
    onActivated: createEvent(),
    onRemoved: createEvent(),
    onMoved: createEvent(),
    onHighlighted: createEvent(),
    onReplaced: createEvent(),
    onAttached: createEvent(),
    onDetached: createEvent(),
    onZoomChange: createEvent(),
    onActiveChanged: createEvent(),
    onSelectionChanged: createEvent(),
  };

  const tabsApi = {
    TAB_ID_NONE: -1,
    ...tabsEvents,

    query(queryInfo, callback) {
      if (typeof queryInfo === "function") {
        callback = queryInfo;
        queryInfo = {};
      }
      const p = Promise.all([rpc("tabs.query", [queryInfo || {}]), queryNativeTabsSafe()]).then(
        ([rustTabs, nativeTabs]) => syncNativeTabIds(rustTabs, nativeTabs)
      );
      return withCallback(p, callback);
    },

    get(tabId, callback) {
      const p = (async () => {
        try {
          return await rpc("tabs.get", [toRustTabId(tabId)]);
        } catch (_) {
          // tabId might be a WebView2 native tab ID (e.g. from sender.tab.id in content scripts)
          const [rustTabs, nativeTabs] = await Promise.all([
            rpc("tabs.query", [{}]),
            queryNativeTabsSafe(),
          ]);
          syncNativeTabIds(rustTabs, nativeTabs);
          const mapped = toRustTabId(tabId);
          const byId = rustTabs.find((t) => t.id === mapped || t._nativeTabId === tabId);
          if (byId) return byId;
          const ntUrl = nativeTabUrls.get(tabId);
          if (ntUrl) {
            const byUrl = rustTabs.find(
              (t) => stripFragment(t.url) === stripFragment(ntUrl)
            );
            if (byUrl) {
              linkTabIds(byUrl.id, tabId, ntUrl);
              return byUrl;
            }
          }
          const nt = nativeTabs.find((t) => t && t.id === tabId);
          if (nt) return nt;
          const active = rustTabs.find((t) => t.active);
          if (active) return active;
          throw new Error("Tab not found: " + tabId);
        }
      })();
      return withCallback(p, callback);
    },

    getCurrent(callback) {
      if (typeof window === "undefined") {
        return withCallback(Promise.resolve(undefined), callback);
      }
      const p = rpc("tabs.query", [{ active: true, currentWindow: true }]).then((arr) => arr[0]);
      return withCallback(p, callback);
    },

    create(createProperties, callback) {
      const props = Object.assign({}, createProperties || {});
      if (typeof props.url === "string") {
        props.url = resolveExtensionUrl(props.url);
      }
      if (typeof props.openerTabId === "number") {
        props.openerTabId = toRustTabId(props.openerTabId);
      }
      const p = rpc("tabs.create", [props]);
      return withCallback(p, callback);
    },

    update(tabId, updateProperties, callback) {
      if (typeof tabId === "object" && tabId !== null) {
        callback = updateProperties;
        updateProperties = tabId;
        tabId = null;
      }
      const props = Object.assign({}, updateProperties || {});
      if (typeof props.url === "string") {
        props.url = resolveExtensionUrl(props.url);
      }
      const p = rpc("tabs.update", [tabId == null ? null : toRustTabId(tabId), props]);
      return withCallback(p, callback);
    },

    remove(tabIds, callback) {
      const ids = (Array.isArray(tabIds) ? tabIds : [tabIds]).map(toRustTabId);
      const p = rpc("tabs.remove", [ids]);
      return withCallback(p, callback);
    },

    reload(tabId, reloadProperties, callback) {
      if (typeof tabId === "function") { callback = tabId; tabId = null; reloadProperties = {}; }
      else if (typeof tabId === "object") { callback = reloadProperties; reloadProperties = tabId; tabId = null; }
      else if (typeof reloadProperties === "function") { callback = reloadProperties; reloadProperties = {}; }
      const p = rpc("tabs.reload", [tabId == null ? null : toRustTabId(tabId), reloadProperties || {}]);
      return withCallback(p, callback);
    },

    duplicate(tabId, callback) {
      return withCallback(rpc("tabs.duplicate", [toRustTabId(tabId)]), callback);
    },

    discard(tabId, callback) {
      if (typeof tabId === "function") { callback = tabId; tabId = null; }
      return withCallback(rpc("tabs.discard", [tabId == null ? null : toRustTabId(tabId)]), callback);
    },

    move(tabIds, moveProperties, callback) {
      const ids = (Array.isArray(tabIds) ? tabIds : [tabIds]).map(toRustTabId);
      return withCallback(rpc("tabs.move", [ids, moveProperties || {}]), callback);
    },

    group(options, callback) {
      const opts = Object.assign({}, options || {});
      if (Array.isArray(opts.tabIds)) {
        opts.tabIds = opts.tabIds.map(toRustTabId);
      } else if (typeof opts.tabIds === "number") {
        opts.tabIds = [toRustTabId(opts.tabIds)];
      }
      return withCallback(rpc("tabs.group", [opts]), callback);
    },

    ungroup(tabIds, callback) {
      const ids = (Array.isArray(tabIds) ? tabIds : [tabIds]).map(toRustTabId);
      return withCallback(rpc("tabs.ungroup", [ids]), callback);
    },

    sendMessage(tabId, message, options, callback) {
      if (typeof options === "function") {
        callback = options;
        options = undefined;
      }
      const sendNative = (resolvedNativeId) => {
        if (!origTabs || typeof origTabs.sendMessage !== "function") {
          return Promise.resolve(undefined);
        }
        return new Promise((resolve, reject) => {
          try {
            let settled = false;
            const cb = (resp) => {
              if (settled) return;
              settled = true;
              if (chromeObj.runtime && chromeObj.runtime.lastError) {
                reject(new Error(chromeObj.runtime.lastError.message));
              } else {
                resolve(resp);
              }
            };
            const ret = options !== undefined
              ? origTabs.sendMessage(resolvedNativeId, message, options, cb)
              : origTabs.sendMessage(resolvedNativeId, message, cb);
            if (ret && typeof ret.then === "function") {
              ret.then(
                (v) => { if (!settled) { settled = true; resolve(v); } },
                (e) => { if (!settled) { settled = true; reject(e); } }
              );
            }
          } catch (e) {
            reject(e);
          }
        });
      };

      const p = (async () => {
        const nativeId = await ensureNativeTabId(tabId);
        return sendNative(nativeId);
      })();
      return withCallback(p, callback);
    },

    connect(tabId, connectInfo) {
      if (origTabs && typeof origTabs.connect === "function") {
        return origTabs.connect(toNativeTabIdSync(tabId), connectInfo);
      }
      return null;
    },

    goBack(tabId, callback) {
      if (typeof tabId === "function") { callback = tabId; tabId = null; }
      return withCallback(rpc("tabs.goBack", [tabId == null ? null : toRustTabId(tabId)]), callback);
    },

    goForward(tabId, callback) {
      if (typeof tabId === "function") { callback = tabId; tabId = null; }
      return withCallback(rpc("tabs.goForward", [tabId == null ? null : toRustTabId(tabId)]), callback);
    },

    highlight(highlightInfo, callback) {
      return withCallback(rpc("tabs.highlight", [highlightInfo || {}]), callback);
    },

    getZoom(tabId, callback) {
      if (typeof tabId === "function") { callback = tabId; tabId = null; }
      return withCallback(rpc("tabs.getZoom", [tabId == null ? null : toRustTabId(tabId)]), callback);
    },

    setZoom(tabId, zoomFactor, callback) {
      if (typeof zoomFactor === "function") {
        callback = zoomFactor;
        zoomFactor = tabId;
        tabId = null;
      }
      return withCallback(
        rpc("tabs.setZoom", [tabId == null ? null : toRustTabId(tabId), zoomFactor]),
        callback
      );
    },

    detectLanguage(tabId, callback) {
      if (typeof tabId === "function") { callback = tabId; tabId = null; }
      return withCallback(Promise.resolve("und"), callback);
    },

    captureVisibleTab(windowId, options, callback) {
      if (typeof windowId === "function") { callback = windowId; windowId = undefined; options = undefined; }
      else if (typeof windowId === "object") { callback = options; options = windowId; windowId = undefined; }
      else if (typeof options === "function") { callback = options; options = undefined; }
      if (origTabs && typeof origTabs.captureVisibleTab === "function") {
        const p = new Promise((resolve, reject) => {
          try {
            const ret = origTabs.captureVisibleTab(options || {}, (url) => {
              if (chromeObj.runtime && chromeObj.runtime.lastError) {
                reject(new Error(chromeObj.runtime.lastError.message));
              } else {
                resolve(url);
              }
            });
            if (ret && typeof ret.then === "function") ret.then(resolve, reject);
          } catch (e) {
            reject(e);
          }
        });
        return withCallback(p, callback);
      }
      return withCallback(Promise.reject(new Error("captureVisibleTab not available")), callback);
    },

    executeScript(tabId, details, callback) {
      if (typeof tabId === "object") { callback = details; details = tabId; tabId = null; }
      const p = (async () => {
        if (!origTabs || typeof origTabs.executeScript !== "function") return [];
        const targetId = tabId == null ? null : await ensureNativeTabId(tabId);
        return await new Promise((resolve, reject) => {
          try {
            const ret = targetId == null
              ? origTabs.executeScript(details, resolve)
              : origTabs.executeScript(targetId, details, resolve);
            if (ret && typeof ret.then === "function") ret.then(resolve, reject);
          } catch (e) {
            reject(e);
          }
        });
      })();
      return withCallback(p, callback);
    },

    insertCSS(tabId, details, callback) {
      if (typeof tabId === "object") { callback = details; details = tabId; tabId = null; }
      const p = (async () => {
        if (!origTabs || typeof origTabs.insertCSS !== "function") return;
        const targetId = tabId == null ? null : await ensureNativeTabId(tabId);
        return await new Promise((resolve, reject) => {
          try {
            const ret = targetId == null
              ? origTabs.insertCSS(details, resolve)
              : origTabs.insertCSS(targetId, details, resolve);
            if (ret && typeof ret.then === "function") ret.then(resolve, reject);
          } catch (e) {
            reject(e);
          }
        });
      })();
      return withCallback(p, callback);
    },

    removeCSS(tabId, details, callback) {
      if (typeof tabId === "object") { callback = details; details = tabId; tabId = null; }
      const p = (async () => {
        if (!origTabs || typeof origTabs.removeCSS !== "function") return;
        const targetId = tabId == null ? null : await ensureNativeTabId(tabId);
        return await new Promise((resolve, reject) => {
          try {
            const ret = targetId == null
              ? origTabs.removeCSS(details, resolve)
              : origTabs.removeCSS(targetId, details, resolve);
            if (ret && typeof ret.then === "function") ret.then(resolve, reject);
          } catch (e) {
            reject(e);
          }
        });
      })();
      return withCallback(p, callback);
    },
  };

  installChromeNamespace("tabs", tabsApi);

  // ==================== chrome.scripting (async native tabId resolution) ====================
  if (origScripting) {
    function wrapScriptingMethod(methodName) {
      const origFn = origScripting[methodName];
      if (typeof origFn !== "function") return origFn;
      return function (injection, callback) {
        const p = (async () => {
          const cloned = Object.assign({}, injection);
          if (cloned.target && typeof cloned.target.tabId === "number") {
            const nativeId = await ensureNativeTabId(cloned.target.tabId);
            cloned.target = Object.assign({}, cloned.target, { tabId: nativeId });
          }
          return await new Promise((resolve, reject) => {
            try {
              let settled = false;
              const cb = (res) => {
                if (settled) return;
                settled = true;
                if (chromeObj.runtime && chromeObj.runtime.lastError) {
                  reject(new Error(chromeObj.runtime.lastError.message));
                } else {
                  resolve(res);
                }
              };
              const ret = origFn.call(origScripting, cloned, cb);
              if (ret && typeof ret.then === "function") {
                ret.then(
                  (v) => { if (!settled) { settled = true; resolve(v); } },
                  (e) => { if (!settled) { settled = true; reject(e); } }
                );
              }
            } catch (e) {
              reject(e);
            }
          });
        })();
        return withCallback(p, callback);
      };
    }

    const wrappedScripting = Object.assign({}, origScripting, {
      executeScript: wrapScriptingMethod("executeScript"),
      insertCSS: wrapScriptingMethod("insertCSS"),
      removeCSS: wrapScriptingMethod("removeCSS"),
    });
    installChromeNamespace("scripting", wrappedScripting);
  }

  // ==================== chrome.windows ====================
  const windowsEvents = {
    onCreated: createEvent(),
    onRemoved: createEvent(),
    onFocusChanged: createEvent(),
    onBoundsChanged: createEvent(),
  };

  const windowsApi = {
    WINDOW_ID_NONE: -1,
    WINDOW_ID_CURRENT: -2,
    ...windowsEvents,
    getCurrent(queryOptions, callback) {
      if (typeof queryOptions === "function") { callback = queryOptions; queryOptions = {}; }
      return withCallback(rpc("windows.getCurrent", [queryOptions || {}]), callback);
    },
    getLastFocused(queryOptions, callback) {
      if (typeof queryOptions === "function") { callback = queryOptions; queryOptions = {}; }
      return withCallback(rpc("windows.getCurrent", [queryOptions || {}]), callback);
    },
    get(windowId, queryOptions, callback) {
      if (typeof queryOptions === "function") { callback = queryOptions; queryOptions = {}; }
      return withCallback(rpc("windows.get", [windowId, queryOptions || {}]), callback);
    },
    getAll(queryOptions, callback) {
      if (typeof queryOptions === "function") { callback = queryOptions; queryOptions = {}; }
      return withCallback(rpc("windows.getAll", [queryOptions || {}]), callback);
    },
    create(createData, callback) {
      if (typeof createData === "function") { callback = createData; createData = {}; }
      const data = Object.assign({}, createData || {});
      if (typeof data.url === "string") {
        data.url = resolveExtensionUrl(data.url);
      } else if (Array.isArray(data.url)) {
        data.url = data.url.map((u) => (typeof u === "string" ? resolveExtensionUrl(u) : u));
      }
      if (typeof data.tabId === "number") {
        data.tabId = toRustTabId(data.tabId);
      }
      return withCallback(rpc("windows.create", [data]), callback);
    },
    update(windowId, updateInfo, callback) {
      if (typeof updateInfo === "function") { callback = updateInfo; updateInfo = {}; }
      return withCallback(rpc("windows.update", [windowId, updateInfo || {}]), callback);
    },
    remove(windowId, callback) {
      return withCallback(rpc("windows.remove", [windowId]), callback);
    },
  };
  installChromeNamespace("windows", windowsApi);

  // ==================== chrome.tabGroups (mapped to Chromanion Workspaces) ====================
  const tabGroupsEvents = {
    onCreated: createEvent(),
    onUpdated: createEvent(),
    onRemoved: createEvent(),
    onMoved: createEvent(),
  };

  const tabGroupsApi = {
    TAB_GROUP_ID_NONE: -1,
    Color: {
      GREY: "grey",
      BLUE: "blue",
      RED: "red",
      YELLOW: "yellow",
      GREEN: "green",
      PINK: "pink",
      PURPLE: "purple",
      CYAN: "cyan",
      ORANGE: "orange",
    },
    ...tabGroupsEvents,
    query(queryInfo, callback) {
      if (typeof queryInfo === "function") { callback = queryInfo; queryInfo = {}; }
      return withCallback(rpc("tabGroups.query", [queryInfo || {}]), callback);
    },
    get(groupId, callback) {
      return withCallback(rpc("tabGroups.get", [groupId]), callback);
    },
    update(groupId, updateProps, callback) {
      return withCallback(rpc("tabGroups.update", [groupId, updateProps || {}]), callback);
    },
    move(groupId, moveProps, callback) {
      return withCallback(rpc("tabGroups.get", [groupId]), callback);
    },
  };
  installChromeNamespace("tabGroups", tabGroupsApi);

  // ==================== chrome.action (+ browserAction alias) ====================
  const actionEvents = {
    onClicked: createEvent(),
  };

  const actionApi = {
    ...actionEvents,
    setBadgeText(details, callback) {
      return withCallback(rpc("action.setBadgeText", [mapDetailsTabId(details)]), callback);
    },
    getBadgeText(details, callback) {
      if (typeof details === "function") { callback = details; details = {}; }
      return withCallback(rpc("action.getBadgeText", [mapDetailsTabId(details)]), callback);
    },
    setBadgeBackgroundColor(details, callback) {
      return withCallback(rpc("action.setBadgeBackgroundColor", [mapDetailsTabId(details)]), callback);
    },
    getBadgeBackgroundColor(details, callback) {
      if (typeof details === "function") { callback = details; details = {}; }
      return withCallback(rpc("action.getBadgeBackgroundColor", [mapDetailsTabId(details)]), callback);
    },
    setBadgeTextColor(details, callback) {
      return withCallback(Promise.resolve(), callback);
    },
    getBadgeTextColor(details, callback) {
      if (typeof details === "function") { callback = details; details = {}; }
      return withCallback(Promise.resolve([255, 255, 255, 255]), callback);
    },
    setTitle(details, callback) {
      return withCallback(rpc("action.setTitle", [mapDetailsTabId(details)]), callback);
    },
    getTitle(details, callback) {
      if (typeof details === "function") { callback = details; details = {}; }
      return withCallback(rpc("action.getTitle", [mapDetailsTabId(details)]), callback);
    },
    setPopup(details, callback) {
      return withCallback(rpc("action.setPopup", [mapDetailsTabId(details)]), callback);
    },
    getPopup(details, callback) {
      if (typeof details === "function") { callback = details; details = {}; }
      return withCallback(rpc("action.getPopup", [mapDetailsTabId(details)]), callback);
    },
    setIcon(details, callback) {
      return withCallback(Promise.resolve(), callback);
    },
    enable(tabId, callback) {
      if (typeof tabId === "function") { callback = tabId; tabId = null; }
      return withCallback(rpc("action.setEnabled", [tabId == null ? null : toRustTabId(tabId), true]), callback);
    },
    disable(tabId, callback) {
      if (typeof tabId === "function") { callback = tabId; tabId = null; }
      return withCallback(rpc("action.setEnabled", [tabId == null ? null : toRustTabId(tabId), false]), callback);
    },
    isEnabled(tabId, callback) {
      if (typeof tabId === "function") { callback = tabId; tabId = null; }
      return withCallback(rpc("action.isEnabled", [tabId == null ? null : toRustTabId(tabId)]), callback);
    },
    getUserSettings(callback) {
      return withCallback(rpc("action.getUserSettings", []), callback);
    },
    openPopup(options, callback) {
      if (typeof options === "function") { callback = options; }
      return withCallback(rpc("action.openPopup", []), callback);
    },
  };
  installChromeNamespace("action", actionApi);
  installChromeNamespace("browserAction", actionApi);

  // Popup UX: route window.close(), Escape, and intrinsic content auto-resizing cleanly
  if (typeof window !== "undefined" && globalThis.__chromanionIsPopup) {
    try {
      window.close = function () {
        rpc("action.closePopup", []).catch(() => {});
      };
    } catch (_) {}
    window.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        rpc("action.closePopup", []).catch(() => {});
      }
    });

    let lastW = 0;
    let lastH = 0;
    let resizeTimer = null;
    function measureAndSendPopupSize() {
      const body = document.body;
      const html = document.documentElement;
      if (!body || !html) return;
      const bodyCs = getComputedStyle(body);
      const htmlCs = getComputedStyle(html);
      let maxRight = 0;
      let maxBottom = 0;
      for (const child of body.children) {
        try {
          const cs = getComputedStyle(child);
          if (cs.display === "none" || cs.visibility === "hidden") continue;
          const r = child.getBoundingClientRect();
          if (r.width > 0) maxRight = Math.max(maxRight, r.right);
          if (r.height > 0) maxBottom = Math.max(maxBottom, r.bottom);
        } catch (_) {}
      }
      const padR = parseFloat(bodyCs.paddingRight) || 0;
      const padB = parseFloat(bodyCs.paddingBottom) || 0;
      const minW = parseFloat(bodyCs.minWidth) || parseFloat(htmlCs.minWidth) || 0;
      const minH = parseFloat(bodyCs.minHeight) || parseFloat(htmlCs.minHeight) || 0;
      const bodyExplicitW = body.style.width ? parseFloat(bodyCs.width) || 0 : 0;
      const htmlExplicitW = html.style.width ? parseFloat(htmlCs.width) || 0 : 0;

      let w = Math.ceil(Math.max(body.scrollWidth, bodyExplicitW, htmlExplicitW, minW));
      if (maxRight > 0 && w >= window.innerWidth && maxRight + padR + 8 < w && bodyExplicitW === 0 && htmlExplicitW === 0) {
        w = Math.ceil(Math.max(maxRight + padR, minW));
      }
      let h = Math.ceil(Math.max(body.scrollHeight, minH));
      if (maxBottom > 0 && h >= window.innerHeight && maxBottom + padB + 8 < h && bodyCs.height !== "100vh") {
        h = Math.ceil(Math.max(maxBottom + padB, minH));
      }
      if (w < 40 || h < 40) return;
      const clampedW = Math.min(800, Math.max(220, w));
      const clampedH = Math.min(600, Math.max(120, h));
      if (Math.abs(clampedW - lastW) < 2 && Math.abs(clampedH - lastH) < 2) return;
      lastW = clampedW;
      lastH = clampedH;
      rpc("action.resizePopup", [{ width: clampedW, height: clampedH }]).catch(() => {});
    }
    function schedulePopupResize() {
      if (resizeTimer) return;
      resizeTimer = setTimeout(() => {
        resizeTimer = null;
        requestAnimationFrame(measureAndSendPopupSize);
      }, 35);
    }
    function initPopupAutoResize() {
      schedulePopupResize();
      setTimeout(measureAndSendPopupSize, 120);
      setTimeout(measureAndSendPopupSize, 380);
      if (typeof ResizeObserver === "function" && document.body) {
        const ro = new ResizeObserver(schedulePopupResize);
        ro.observe(document.body);
        if (document.documentElement) ro.observe(document.documentElement);
      }
      if (typeof MutationObserver === "function" && document.body) {
        const mo = new MutationObserver(schedulePopupResize);
        mo.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["style", "class"] });
      }
    }
    if (document.readyState === "loading") {
      window.addEventListener("DOMContentLoaded", initPopupAutoResize, { once: true });
    } else {
      initPopupAutoResize();
    }
    window.addEventListener("load", schedulePopupResize);
  }

  // SidePanel UX: route window.close() cleanly to closing the docked Chromanion side panel
  if (typeof window !== "undefined" && globalThis.__chromanionIsSidePanel) {
    try {
      window.close = function () {
        rpc("sidePanel.close", []).catch(() => {});
      };
    } catch (_) {}
  }

  // ==================== chrome.runtime enhancements ====================
  if (origRuntime) {
    try {
      origRuntime.openOptionsPage = function (callback) {
        return withCallback(rpc("runtime.openOptionsPage", []), callback);
      };
    } catch (_) {}
    try {
      origRuntime.getContexts = function (filter, callback) {
        if (typeof filter === "function") { callback = filter; filter = {}; }
        const contexts = [];
        const isIncog = !!globalThis.__chromanionIsPrivate;
        if (typeof window !== "undefined" && globalThis.__chromanionIsPopup) {
          contexts.push({
            contextType: "POPUP",
            documentUrl: location.href,
            documentOrigin: location.origin,
            incognito: isIncog,
            tabId: -1,
            windowId: -2,
          });
        } else if (typeof window !== "undefined" && globalThis.__chromanionIsSidePanel) {
          contexts.push({
            contextType: "SIDE_PANEL",
            documentUrl: location.href,
            documentOrigin: location.origin,
            incognito: isIncog,
            tabId: -1,
            windowId: -2,
          });
        }
        const filtered = (filter && Array.isArray(filter.contextTypes))
          ? contexts.filter((c) => filter.contextTypes.includes(c.contextType))
          : contexts;
        return withCallback(Promise.resolve(filtered), callback);
      };
    } catch (_) {}
  }

  // ==================== chrome.extension incognito access ====================
  try {
    const extNs = Object.assign({}, chromeObj.extension || {}, {
      isAllowedIncognitoAccess(callback) {
        return withCallback(rpc("extension.isAllowedIncognitoAccess", []), callback);
      },
      isAllowedFileSchemeAccess(callback) {
        return withCallback(Promise.resolve(false), callback);
      },
    });
    installChromeNamespace("extension", extNs);
  } catch (_) {}

  // ==================== chrome.storage resilience ====================
  (function ensureStorageFallbacks() {
    if (!chromeObj.storage) return;
    const storageObj = chromeObj.storage;

    function createMemoryArea() {
      const store = new Map();
      const onChanged = createEvent();
      return {
        onChanged,
        get(keys, cb) {
          const p = Promise.resolve().then(() => {
            const out = {};
            if (keys == null) {
              for (const [k, v] of store.entries()) out[k] = v;
            } else if (typeof keys === "string") {
              if (store.has(keys)) out[keys] = store.get(keys);
            } else if (Array.isArray(keys)) {
              for (const k of keys) if (store.has(k)) out[k] = store.get(k);
            } else if (typeof keys === "object") {
              for (const [k, defVal] of Object.entries(keys)) {
                out[k] = store.has(k) ? store.get(k) : defVal;
              }
            }
            return out;
          });
          return withCallback(p, cb);
        },
        set(items, cb) {
          const p = Promise.resolve().then(() => {
            const changes = {};
            for (const [k, v] of Object.entries(items || {})) {
              changes[k] = { oldValue: store.get(k), newValue: v };
              store.set(k, v);
            }
            onChanged._emit(changes);
          });
          return withCallback(p, cb);
        },
        remove(keys, cb) {
          const p = Promise.resolve().then(() => {
            const list = Array.isArray(keys) ? keys : [keys];
            const changes = {};
            for (const k of list) {
              if (store.has(k)) {
                changes[k] = { oldValue: store.get(k) };
                store.delete(k);
              }
            }
            onChanged._emit(changes);
          });
          return withCallback(p, cb);
        },
        clear(cb) {
          const p = Promise.resolve().then(() => {
            store.clear();
          });
          return withCallback(p, cb);
        },
        getBytesInUse(keys, cb) {
          if (typeof keys === "function") cb = keys;
          return withCallback(Promise.resolve(0), cb);
        },
        setAccessLevel(opts, cb) {
          if (typeof opts === "function") cb = opts;
          return withCallback(Promise.resolve(), cb);
        },
      };
    }

    if (!storageObj.sync && storageObj.local) {
      try { storageObj.sync = storageObj.local; } catch (_) {}
    }
    if (!storageObj.session) {
      try { storageObj.session = createMemoryArea(); } catch (_) {}
    } else if (typeof storageObj.session.setAccessLevel !== "function") {
      try {
        storageObj.session.setAccessLevel = function (opts, cb) {
          if (typeof opts === "function") cb = opts;
          return withCallback(Promise.resolve(), cb);
        };
      } catch (_) {}
    }
    if (!storageObj.managed) {
      try {
        storageObj.managed = {
          onChanged: createEvent(),
          get(keys, cb) {
            if (typeof keys === "function") cb = keys;
            return withCallback(Promise.resolve({}), cb);
          },
        };
      } catch (_) {}
    }
  })();

  // ==================== chrome.bookmarks ====================
  const bookmarksEvents = {
    onCreated: createEvent(),
    onRemoved: createEvent(),
    onChanged: createEvent(),
    onMoved: createEvent(),
  };
  const bookmarksApi = {
    ...bookmarksEvents,
    getTree(callback) {
      return withCallback(rpc("bookmarks.getTree", []), callback);
    },
    getChildren(id, callback) {
      return withCallback(rpc("bookmarks.getChildren", [String(id)]), callback);
    },
    get(idOrIds, callback) {
      const ids = Array.isArray(idOrIds) ? idOrIds.map(String) : [String(idOrIds)];
      return withCallback(rpc("bookmarks.get", [ids]), callback);
    },
    search(query, callback) {
      return withCallback(rpc("bookmarks.search", [query]), callback);
    },
    create(bookmark, callback) {
      return withCallback(rpc("bookmarks.create", [bookmark || {}]), callback);
    },
    update(id, changes, callback) {
      return withCallback(rpc("bookmarks.update", [String(id), changes || {}]), callback);
    },
    remove(id, callback) {
      return withCallback(rpc("bookmarks.remove", [String(id)]), callback);
    },
    removeTree(id, callback) {
      return withCallback(rpc("bookmarks.remove", [String(id)]), callback);
    },
  };
  installChromeNamespace("bookmarks", bookmarksApi);

  // ==================== chrome.history ====================
  const historyEvents = {
    onVisited: createEvent(),
    onVisitRemoved: createEvent(),
  };
  const historyApi = {
    ...historyEvents,
    search(query, callback) {
      return withCallback(rpc("history.search", [query || {}]), callback);
    },
    getVisits(details, callback) {
      return withCallback(rpc("history.getVisits", [details || {}]), callback);
    },
    addUrl(details, callback) {
      return withCallback(rpc("history.addUrl", [details || {}]), callback);
    },
    deleteUrl(details, callback) {
      return withCallback(rpc("history.deleteUrl", [details || {}]), callback);
    },
    deleteAll(callback) {
      return withCallback(rpc("history.deleteAll", []), callback);
    },
  };
  installChromeNamespace("history", historyApi);

  // ==================== chrome.downloads ====================
  const downloadsEvents = {
    onCreated: createEvent(),
    onChanged: createEvent(),
    onErased: createEvent(),
  };
  const downloadsApi = {
    ...downloadsEvents,
    search(query, callback) {
      if (typeof query === "function") { callback = query; query = {}; }
      return withCallback(rpc("downloads.search", [query || {}]), callback);
    },
    pause(downloadId, callback) {
      return withCallback(rpc("downloads.pause", [downloadId]), callback);
    },
    resume(downloadId, callback) {
      return withCallback(rpc("downloads.resume", [downloadId]), callback);
    },
    cancel(downloadId, callback) {
      return withCallback(rpc("downloads.cancel", [downloadId]), callback);
    },
    open(downloadId) {
      rpc("downloads.open", [downloadId]).catch(() => {});
    },
    show(downloadId) {
      rpc("downloads.show", [downloadId]).catch(() => {});
    },
    showDefaultFolder() {
      rpc("downloads.showDefaultFolder", []).catch(() => {});
    },
    erase(query, callback) {
      return withCallback(rpc("downloads.erase", [query || {}]), callback);
    },
  };
  installChromeNamespace("downloads", downloadsApi);

  // ==================== chrome.contextMenus ====================
  const contextMenusEvents = { onClicked: createEvent() };
  const contextMenuOnClickHandlers = new Map();
  const contextMenusApi = {
    ACTION_MENU_TOP_LEVEL_LIMIT: 6,
    ItemType: {
      NORMAL: "normal",
      CHECKBOX: "checkbox",
      RADIO: "radio",
      SEPARATOR: "separator",
    },
    ContextType: {
      ALL: "all",
      PAGE: "page",
      FRAME: "frame",
      SELECTION: "selection",
      LINK: "link",
      EDITABLE: "editable",
      IMAGE: "image",
      VIDEO: "video",
      AUDIO: "audio",
      ACTION: "action",
      BROWSER_ACTION: "browser_action",
      PAGE_ACTION: "page_action",
    },
    ...contextMenusEvents,
    create(createProps, callback) {
      const props = Object.assign({}, createProps || {});
      const id =
        props.id !== undefined && props.id !== null && props.id !== ""
          ? props.id
          : "cm_" + Math.random().toString(36).slice(2, 10);
      props.id = id;
      if (typeof props.onclick === "function") {
        contextMenuOnClickHandlers.set(String(id), props.onclick);
        delete props.onclick;
      }
      withCallback(rpc("contextMenus.create", [props]), callback);
      return id;
    },
    update(id, updateProps, callback) {
      const props = Object.assign({}, updateProps || {});
      if (typeof props.onclick === "function") {
        contextMenuOnClickHandlers.set(String(id), props.onclick);
        delete props.onclick;
      } else if (props.onclick === null) {
        contextMenuOnClickHandlers.delete(String(id));
        delete props.onclick;
      }
      return withCallback(rpc("contextMenus.update", [id, props]), callback);
    },
    remove(menuItemId, callback) {
      contextMenuOnClickHandlers.delete(String(menuItemId));
      return withCallback(rpc("contextMenus.remove", [menuItemId]), callback);
    },
    removeAll(callback) {
      contextMenuOnClickHandlers.clear();
      return withCallback(rpc("contextMenus.removeAll", []), callback);
    },
  };
  installChromeNamespace("contextMenus", contextMenusApi);

  // ==================== chrome.sessions ====================
  const sessionsApi = {
    MAX_SESSION_RESULTS: 25,
    onChanged: createEvent(),
    getRecentlyClosed(filter, callback) {
      if (typeof filter === "function") { callback = filter; filter = {}; }
      return withCallback(rpc("sessions.getRecentlyClosed", [filter || {}]), callback);
    },
    restore(sessionId, callback) {
      if (typeof sessionId === "function") { callback = sessionId; sessionId = null; }
      return withCallback(rpc("sessions.restore", [sessionId]), callback);
    },
    getDevices(filter, callback) {
      if (typeof filter === "function") { callback = filter; filter = {}; }
      return withCallback(Promise.resolve([]), callback);
    },
  };
  installChromeNamespace("sessions", sessionsApi);

  // ==================== chrome.notifications ====================
  if (!chromeObj.notifications) {
    chromeObj.notifications = {
      onClicked: createEvent(),
      onClosed: createEvent(),
      onButtonClicked: createEvent(),
      create(id, options, callback) {
        if (typeof id === "object") { callback = options; options = id; id = "notif_" + Date.now(); }
        return withCallback(Promise.resolve(id), callback);
      },
      update(id, options, callback) {
        return withCallback(Promise.resolve(true), callback);
      },
      clear(id, callback) {
        return withCallback(Promise.resolve(true), callback);
      },
      getAll(callback) {
        return withCallback(Promise.resolve({}), callback);
      },
      getPermissionLevel(callback) {
        return withCallback(Promise.resolve("granted"), callback);
      },
    };
  }

  // ==================== chrome.commands ====================
  const commandsEvents = { onCommand: createEvent() };
  const commandsApi = {
    ...commandsEvents,
    getAll(callback) {
      const p = rpc("commands.getAll", []).catch(() => {
        const list = [];
        try {
          const manifest = origRuntime && origRuntime.getManifest ? origRuntime.getManifest() : null;
          const cmds = (manifest && manifest.commands) || {};
          for (const [name, cfg] of Object.entries(cmds)) {
            const sk = cfg && cfg.suggested_key;
            const shortcut = typeof sk === "string" ? sk : (sk && (sk.windows || sk.default)) || "";
            list.push({
              name,
              description: (cfg && cfg.description) || "",
              shortcut,
            });
          }
        } catch (_) {}
        return list;
      });
      return withCallback(p, callback);
    },
  };
  installChromeNamespace("commands", commandsApi);

  // ==================== chrome.sidePanel ====================
  const sidePanelEvents = {
    onOpened: createEvent(),
    onClosed: createEvent(),
  };
  const sidePanelApi = {
    ...sidePanelEvents,
    setPanelBehavior(behavior, cb) {
      return withCallback(rpc("sidePanel.setPanelBehavior", [behavior || {}]), cb);
    },
    getPanelBehavior(cb) {
      return withCallback(rpc("sidePanel.getPanelBehavior", []), cb);
    },
    setOptions(options, cb) {
      return withCallback(rpc("sidePanel.setOptions", [mapDetailsTabId(options)]), cb);
    },
    getOptions(options, cb) {
      if (typeof options === "function") { cb = options; options = {}; }
      return withCallback(rpc("sidePanel.getOptions", [mapDetailsTabId(options)]), cb);
    },
    open(options, cb) {
      if (typeof options === "function") { cb = options; options = {}; }
      return withCallback(rpc("sidePanel.open", [mapDetailsTabId(options)]), cb);
    },
  };
  installChromeNamespace("sidePanel", sidePanelApi);
  if (!chromeObj.idle) {
    chromeObj.idle = {
      onStateChanged: createEvent(),
      queryState(interval, cb) { return withCallback(Promise.resolve("active"), cb); },
      setDetectionInterval() {},
      getAutoLockDelay(cb) { return withCallback(Promise.resolve(0), cb); },
    };
  }
  if (!chromeObj.privacy) {
    const noopSetting = () => ({
      get(details, cb) {
        if (typeof details === "function") cb = details;
        return withCallback(Promise.resolve({ value: false, levelOfControl: "not_controllable" }), cb);
      },
      set(details, cb) { return withCallback(Promise.resolve(), cb); },
      clear(details, cb) { return withCallback(Promise.resolve(), cb); },
      onChange: createEvent(),
    });
    chromeObj.privacy = {
      services: {
        autofillEnabled: noopSetting(),
        autofillAddressEnabled: noopSetting(),
        autofillCreditCardEnabled: noopSetting(),
        passwordSavingEnabled: noopSetting(),
      },
      websites: {
        hyperlinkAuditingEnabled: noopSetting(),
        referrersEnabled: noopSetting(),
        thirdPartyCookiesAllowed: noopSetting(),
        doNotTrackEnabled: noopSetting(),
      },
      network: {
        networkPredictionEnabled: noopSetting(),
        webRTCIPHandlingPolicy: noopSetting(),
      },
    };
  }
  if (!chromeObj.management) {
    chromeObj.management = {
      getSelf(cb) {
        const p = Promise.resolve().then(() => {
          const m = origRuntime && origRuntime.getManifest ? origRuntime.getManifest() : {};
          return {
            id: (origRuntime && origRuntime.id) || EXT_KEY,
            name: m.name || EXT_KEY,
            shortName: m.short_name || m.name || EXT_KEY,
            description: m.description || "",
            version: m.version || "0.0.0",
            enabled: true,
            mayDisable: true,
            installType: "normal",
            type: "extension",
            permissions: Array.isArray(m.permissions) ? m.permissions : [],
            hostPermissions: Array.isArray(m.host_permissions) ? m.host_permissions : [],
          };
        });
        return withCallback(p, cb);
      },
    };
  }
  if (!chromeObj.browsingData) {
    const noopRemove = (opts, cb) => {
      if (typeof opts === "function") cb = opts;
      return withCallback(Promise.resolve(), cb);
    };
    chromeObj.browsingData = {
      remove: noopRemove,
      removeCache: noopRemove,
      removeCookies: noopRemove,
      removeDownloads: noopRemove,
      removeFormData: noopRemove,
      removeHistory: (opts, cb) => {
        if (typeof opts === "function") cb = opts;
        return withCallback(rpc("history.deleteAll", []), cb);
      },
      removeLocalStorage: noopRemove,
    };
  }

  // Learn native WebView2 tabId <-> Rust tabId automatically when content scripts connect or message
  function learnSenderTab(sender) {
    if (!sender || !sender.tab || typeof sender.tab.id !== "number") return;
    const ntId = sender.tab.id;
    const ntUrl = sender.tab.url || "";
    knownNativeTabIds.add(ntId);
    if (ntUrl) nativeTabUrls.set(ntId, ntUrl);
    if (!nativeToRustTab.has(ntId) && ntUrl) {
      const targetNorm = normalizeUrlForMatch(ntUrl);
      const targetBase = stripFragment(ntUrl);
      rpc("tabs.query", [{}]).then((rustTabs) => {
        const match =
          rustTabs.find((t) => normalizeUrlForMatch(t.url) === targetNorm) ||
          rustTabs.find((t) => stripFragment(t.url) === targetBase) ||
          rustTabs.find((t) => t.active);
        if (match) {
          linkTabIds(match.id, ntId, ntUrl);
        }
      }, () => {});
    }
  }

  if (origRuntime && origRuntime.onMessage && typeof origRuntime.onMessage.addListener === "function") {
    try {
      origRuntime.onMessage.addListener((_msg, sender) => {
        learnSenderTab(sender);
        return false;
      });
    } catch (_) {}
  }
  if (origRuntime && origRuntime.onConnect && typeof origRuntime.onConnect.addListener === "function") {
    try {
      origRuntime.onConnect.addListener((port) => {
        if (port && port.sender) learnSenderTab(port.sender);
      });
    } catch (_) {}
  }

  // ==================== Live Event Stream from Rust (SSE via fetch) ====================
  function dispatchBridgeEvent(evt) {
    if (!evt || !evt.event) return;
    if (evt.target_ext && evt.target_ext !== EXT_KEY) return;
    const p = evt.payload || {};
    switch (evt.event) {
      case "tabs.onCreated":
        scheduleWarmNativeTabMap();
        tabsEvents.onCreated._emit(p.tab);
        break;
      case "tabs.onUpdated":
        if (p.changeInfo && p.changeInfo.discarded) {
          forgetRustTab(p.tabId);
        } else {
          scheduleWarmNativeTabMap();
        }
        tabsEvents.onUpdated._emit(p.tabId, p.changeInfo || {}, p.tab);
        break;
      case "tabs.onActivated":
        scheduleWarmNativeTabMap();
        tabsEvents.onActivated._emit({ tabId: p.tabId, windowId: p.windowId || 1 });
        tabsEvents.onActiveChanged._emit(p.tabId, { windowId: p.windowId || 1 });
        tabsEvents.onSelectionChanged._emit(p.tabId, { windowId: p.windowId || 1 });
        break;
      case "tabs.onRemoved":
        forgetRustTab(p.tabId);
        tabsEvents.onRemoved._emit(p.tabId, {
          windowId: p.windowId || 1,
          isWindowClosing: !!p.isWindowClosing,
        });
        break;
      case "tabs.onMoved":
        tabsEvents.onMoved._emit(p.tabId, {
          windowId: p.windowId || 1,
          fromIndex: p.fromIndex || 0,
          toIndex: p.toIndex || 0,
        });
        break;
      case "action.onClicked":
        actionEvents.onClicked._emit(p.tab);
        break;
      case "contextMenus.onClicked": {
        const info = p.info || {};
        const itemHandler =
          info.menuItemId !== undefined
            ? contextMenuOnClickHandlers.get(String(info.menuItemId))
            : null;
        if (typeof itemHandler === "function") {
          try {
            itemHandler(info, p.tab);
          } catch (_) {}
        }
        contextMenusEvents.onClicked._emit(info, p.tab);
        break;
      }
      case "tabGroups.onCreated":
        tabGroupsEvents.onCreated._emit(p.group);
        break;
      case "tabGroups.onUpdated":
        tabGroupsEvents.onUpdated._emit(p.group);
        break;
      case "tabGroups.onRemoved":
        tabGroupsEvents.onRemoved._emit(p.group);
        break;
      case "windows.onCreated":
        windowsEvents.onCreated._emit(p.window);
        break;
      case "windows.onRemoved":
        windowsEvents.onRemoved._emit(p.windowId);
        break;
      case "windows.onFocusChanged":
        windowsEvents.onFocusChanged._emit(p.windowId);
        break;
      case "commands.onCommand":
        commandsEvents.onCommand._emit(p.command, p.tab);
        break;
      case "sidePanel.onOpened":
        sidePanelEvents.onOpened._emit(p);
        break;
      case "sidePanel.onClosed":
        sidePanelEvents.onClosed._emit(p);
        break;
      case "bookmarks.onCreated":
        bookmarksEvents.onCreated._emit(String(p.id), p.bookmark);
        break;
      case "bookmarks.onRemoved":
        bookmarksEvents.onRemoved._emit(String(p.id), p.removeInfo || {});
        break;
      case "bookmarks.onChanged":
        bookmarksEvents.onChanged._emit(String(p.id), p.changeInfo || {});
        break;
      case "history.onVisited":
        historyEvents.onVisited._emit(p.item);
        break;
      case "history.onVisitRemoved":
        historyEvents.onVisitRemoved._emit(p.removed || { allHistory: false, urls: [] });
        break;
      case "downloads.onCreated":
        downloadsEvents.onCreated._emit(p.item);
        break;
      case "downloads.onChanged":
        downloadsEvents.onChanged._emit(p.delta);
        break;
    }
  }

  async function startEventStream() {
    let backoffMs = 500;
    while (true) {
      try {
        const res = await fetch(
          BRIDGE_URL +
            "/events?token=" +
            encodeURIComponent(BRIDGE_TOKEN) +
            "&ext=" +
            encodeURIComponent(EXT_KEY),
          { cache: "no-store" }
        );
        if (!res.ok || !res.body) {
          await new Promise((r) => setTimeout(r, backoffMs));
          backoffMs = Math.min(backoffMs * 2, 5000);
          continue;
        }
        backoffMs = 500;
        const reader = res.body.getReader();
        const decoder = new TextDecoder();
        let buffer = "";
        while (true) {
          const { value, done } = await reader.read();
          if (done) break;
          buffer += decoder.decode(value, { stream: true });
          const frames = buffer.split("\n\n");
          buffer = frames.pop() || "";
          for (const frame of frames) {
            for (const line of frame.split("\n")) {
              if (line.startsWith("data:")) {
                try {
                  dispatchBridgeEvent(JSON.parse(line.slice(5).trim()));
                } catch (_) {}
              }
            }
          }
        }
      } catch (_) {
        await new Promise((r) => setTimeout(r, backoffMs));
        backoffMs = Math.min(backoffMs * 2, 5000);
      }
    }
  }

  scheduleWarmNativeTabMap();
  startEventStream();
})("__CHROMANION_BRIDGE_URL__", "__CHROMANION_BRIDGE_TOKEN__", "__CHROMANION_EXT_KEY__");
