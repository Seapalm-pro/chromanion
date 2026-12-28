pub mod bridge;
pub mod webview2_loader;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

const SHIM_TEMPLATE: &str = include_str!("shim.js");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtensionCommand {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub default_shortcut: String,
    /// `None` = use `default_shortcut`; `Some("")` = explicitly unbound; `Some("Ctrl+Shift+K")` = custom.
    #[serde(default)]
    pub custom_shortcut: Option<String>,
}

impl ExtensionCommand {
    pub fn effective_shortcut(&self) -> &str {
        match self.custom_shortcut.as_deref() {
            Some(s) => s,
            None => &self.default_shortcut,
        }
    }

    pub fn is_custom(&self) -> bool {
        self.custom_shortcut.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShortcutChord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

impl ShortcutChord {
    pub fn canonical_string(&self) -> String {
        let mut parts: Vec<&str> = Vec::with_capacity(4);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(&self.key);
        parts.join("+")
    }
}

/// Parses a Chrome command shortcut (e.g. `"Ctrl+Shift+L"`, `"Alt+Shift+P"`, `"Command+Shift+Y"`)
/// into a normalized `ShortcutChord`. Rejects incomplete/modifier-only or invalid chords.
pub fn parse_shortcut_chord(raw: &str) -> Option<ShortcutChord> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut key: Option<String> = None;

    for token in trimmed.split('+').map(|t| t.trim()).filter(|t| !t.is_empty()) {
        let lower = token.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" | "command" | "macctrl" | "meta" => ctrl = true,
            "shift" => shift = true,
            "alt" | "option" => alt = true,
            _ => {
                if key.is_some() {
                    return None;
                }
                key = normalize_shortcut_key_token(token);
                key.as_ref()?;
            }
        }
    }

    let key = key?;
    // Function keys F1..F12 can stand alone or with modifiers; all other keys require Ctrl or Alt
    let is_fn_key = key.starts_with('F')
        && key.len() >= 2
        && key[1..].parse::<u8>().map(|n| (1..=12).contains(&n)).unwrap_or(false);
    if !is_fn_key && !ctrl && !alt {
        return None;
    }
    // Avoid Ctrl+Alt on Windows (AltGr conflict) unless Shift is also pressed or user explicitly only uses Ctrl/Alt
    Some(ShortcutChord {
        ctrl,
        shift,
        alt,
        key,
    })
}

pub fn normalize_command_shortcut(raw: &str) -> Option<String> {
    parse_shortcut_chord(raw).map(|c| c.canonical_string())
}

fn normalize_shortcut_key_token(token: &str) -> Option<String> {
    let upper = token.trim().to_ascii_uppercase();
    if upper.len() == 1 {
        let b = upper.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(upper);
        }
    }
    match upper.as_str() {
        "COMMA" | "," => Some("Comma".to_string()),
        "PERIOD" | "." => Some("Period".to_string()),
        "SPACE" | " " => Some("Space".to_string()),
        "UP" | "ARROWUP" => Some("Up".to_string()),
        "DOWN" | "ARROWDOWN" => Some("Down".to_string()),
        "LEFT" | "ARROWLEFT" => Some("Left".to_string()),
        "RIGHT" | "ARROWRIGHT" => Some("Right".to_string()),
        "HOME" => Some("Home".to_string()),
        "END" => Some("End".to_string()),
        "PAGEUP" | "PRIOR" => Some("PageUp".to_string()),
        "PAGEDOWN" | "NEXT" => Some("PageDown".to_string()),
        "INSERT" => Some("Insert".to_string()),
        "DELETE" | "DEL" => Some("Delete".to_string()),
        "TAB" => Some("Tab".to_string()),
        "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12" => {
            Some(upper)
        }
        _ => None,
    }
}

/// Converts a Windows Virtual-Key code to a normalized Chrome command key name.
pub fn vk_to_shortcut_key(vk: u16) -> Option<String> {
    match vk {
        0x41..=0x5A => Some(((vk as u8) as char).to_string()), // A-Z
        0x30..=0x39 => Some(((vk as u8) as char).to_string()), // 0-9
        0x70..=0x7B => Some(format!("F{}", vk - 0x6F)),        // F1-F12
        0xBC => Some("Comma".to_string()),
        0xBE => Some("Period".to_string()),
        0x20 => Some("Space".to_string()),
        0x26 => Some("Up".to_string()),
        0x28 => Some("Down".to_string()),
        0x25 => Some("Left".to_string()),
        0x27 => Some("Right".to_string()),
        0x24 => Some("Home".to_string()),
        0x23 => Some("End".to_string()),
        0x21 => Some("PageUp".to_string()),
        0x22 => Some("PageDown".to_string()),
        0x2D => Some("Insert".to_string()),
        0x2E => Some("Delete".to_string()),
        0x09 => Some("Tab".to_string()),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledExtension {
    pub key: String,
    pub wv2_id: Option<String>,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub pinned: bool,
    #[serde(default)]
    pub allow_in_private: bool,
    pub default_popup: Option<String>,
    #[serde(default)]
    pub runtime_popup: Option<String>,
    #[serde(default)]
    pub default_side_panel: Option<String>,
    pub options_page: Option<String>,
    pub icon_path: Option<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub commands: Vec<ExtensionCommand>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub badge_text: String,
    #[serde(default)]
    pub badge_color: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub last_updated_at: u64,
}

fn default_true() -> bool {
    true
}

impl InstalledExtension {
    /// Distinguishes `runtime_popup == Some("")` (explicitly disabled via `action.setPopup({ popup: "" })`)
    /// from `runtime_popup == None` (not overridden, falls back to `default_popup`).
    pub fn effective_popup(&self) -> Option<&str> {
        match self.runtime_popup.as_deref() {
            Some(s) if s.is_empty() => None,
            Some(s) => Some(s),
            None => self.default_popup.as_deref().filter(|s| !s.is_empty()),
        }
    }

    #[allow(dead_code)]
    pub fn popup_url(&self) -> Option<String> {
        self.popup_url_for(None)
    }

    pub fn popup_url_for(&self, custom_popup: Option<&str>) -> Option<String> {
        self.popup_url_for_wv2(None, custom_popup)
    }

    pub fn popup_url_for_wv2(
        &self,
        wv2_id_override: Option<&str>,
        custom_popup: Option<&str>,
    ) -> Option<String> {
        let wv2_id = wv2_id_override.or(self.wv2_id.as_deref())?;
        let popup = match custom_popup {
            Some("") => return None,
            Some(p) => p,
            None => self.effective_popup()?,
        };
        let clean = popup.trim_start_matches('/').trim_start_matches("./");
        if clean.is_empty() {
            None
        } else {
            Some(format!("chrome-extension://{wv2_id}/{clean}"))
        }
    }

    pub fn side_panel_url_for_wv2(
        &self,
        wv2_id_override: Option<&str>,
        custom_path: Option<&str>,
    ) -> Option<String> {
        let wv2_id = wv2_id_override.or(self.wv2_id.as_deref())?;
        let path = match custom_path {
            Some("") => return None,
            Some(p) => p,
            None => self.default_side_panel.as_deref()?,
        };
        let clean = path.trim_start_matches('/').trim_start_matches("./");
        if clean.is_empty() {
            None
        } else {
            Some(format!("chrome-extension://{wv2_id}/{clean}"))
        }
    }

    pub fn options_url(&self) -> Option<String> {
        self.options_url_for_wv2(None)
    }

    pub fn options_url_for_wv2(&self, wv2_id_override: Option<&str>) -> Option<String> {
        let wv2_id = wv2_id_override.or(self.wv2_id.as_deref())?;
        let page = self
            .options_page
            .as_deref()?
            .trim_start_matches('/')
            .trim_start_matches("./");
        if page.is_empty() {
            None
        } else {
            Some(format!("chrome-extension://{wv2_id}/{page}"))
        }
    }

    pub fn display_title(&self) -> &str {
        if !self.title.trim().is_empty() {
            &self.title
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ExtensionRegistryFile {
    extensions: Vec<InstalledExtension>,
    #[serde(default)]
    last_update_check: u64,
}

#[derive(Debug, Clone)]
pub struct StoreUpdateOutcome {
    pub key: String,
    #[allow(dead_code)]
    pub old_version: String,
    pub new_ext: InstalledExtension,
}

pub struct ExtensionManager {
    pub extensions_dir: PathBuf,
    registry_path: PathBuf,
    pub extensions: Vec<InstalledExtension>,
    pub last_update_check: u64,
}

impl ExtensionManager {
    pub fn load(data_dir: &Path) -> Self {
        let extensions_dir = data_dir.join("Extensions");
        let registry_path = data_dir.join("extensions.json");
        let _ = fs::create_dir_all(&extensions_dir);

        let reg = fs::read_to_string(&registry_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<ExtensionRegistryFile>(&raw).ok())
            .unwrap_or_default();
        let mut extensions = reg.extensions;
        let last_update_check = reg.last_update_check;

        // Keep only entries whose staged folder still exists on disk
        extensions.retain(|ext| extensions_dir.join(&ext.key).join("manifest.json").exists());

        // Hydrate manifest-derived metadata (commands, default_side_panel) for older registry entries
        let mut hydrated = false;
        for ext in &mut extensions {
            let dir = extensions_dir.join(&ext.key);
            if hydrate_manifest_extras(&dir, ext) {
                hydrated = true;
            }
        }

        let mgr = Self {
            extensions_dir,
            registry_path,
            extensions,
            last_update_check,
        };
        if hydrated {
            mgr.save();
        }
        mgr
    }

    pub fn save(&self) {
        let payload = ExtensionRegistryFile {
            extensions: self.extensions.clone(),
            last_update_check: self.last_update_check,
        };
        if let Ok(json) = serde_json::to_string_pretty(&payload) {
            let tmp = self.registry_path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &self.registry_path);
            }
        }
    }

    pub fn staged_dir(&self, key: &str) -> PathBuf {
        self.extensions_dir.join(key)
    }

    pub fn find(&self, key: &str) -> Option<&InstalledExtension> {
        self.extensions.iter().find(|e| e.key == key)
    }

    pub fn find_mut(&mut self, key: &str) -> Option<&mut InstalledExtension> {
        self.extensions.iter_mut().find(|e| e.key == key)
    }

    /// Rewrites `chromanion-shim.js`, ensures `exclude_matches` protects `chromanion-ui.localhost`,
    /// and ensures every non-sandboxed HTML page loads the shim before loading extensions.
    pub fn refresh_all_shims(&self, bridge_url: &str, bridge_token: &str) {
        for ext in &self.extensions {
            let dir = self.staged_dir(&ext.key);
            if dir.exists() {
                let _ = write_shim_file(&dir, bridge_url, bridge_token, &ext.key);
                let manifest_path = dir.join("manifest.json");
                let _ = ensure_shell_excluded_in_manifest(&manifest_path);
                let sandbox_pages = read_sandbox_pages(&manifest_path);
                inject_shim_into_all_html(&dir, &sandbox_pages);
            }
        }
    }

    pub fn register_or_update(&mut self, mut ext: InstalledExtension) {
        let now = now_unix_secs();
        ext.last_updated_at = now;
        if let Some(existing) = self.extensions.iter_mut().find(|e| e.key == ext.key) {
            ext.enabled = existing.enabled;
            ext.pinned = existing.pinned;
            ext.allow_in_private = existing.allow_in_private;
            // Preserve per-command user shortcut overrides across updates
            let old_customs: HashMap<String, Option<String>> = existing
                .commands
                .iter()
                .map(|c| (c.name.clone(), c.custom_shortcut.clone()))
                .collect();
            for cmd in &mut ext.commands {
                if let Some(custom) = old_customs.get(&cmd.name) {
                    cmd.custom_shortcut = custom.clone();
                }
            }
            *existing = ext;
        } else {
            self.extensions.push(ext);
        }
        self.save();
    }

    pub fn set_command_shortcut(
        &mut self,
        key: &str,
        command_name: &str,
        raw_shortcut: Option<&str>,
    ) -> Result<String, String> {
        let ext = self
            .find_mut(key)
            .ok_or_else(|| "Extension introuvable.".to_string())?;
        let cmd = ext
            .commands
            .iter_mut()
            .find(|c| c.name == command_name)
            .ok_or_else(|| "Commande introuvable.".to_string())?;

        let applied = match raw_shortcut {
            None => {
                cmd.custom_shortcut = None;
                cmd.default_shortcut.clone()
            }
            Some(s) if s.trim().is_empty() => {
                cmd.custom_shortcut = Some(String::new());
                String::new()
            }
            Some(s) => {
                let normalized = normalize_command_shortcut(s).ok_or_else(|| {
                    "Raccourci invalide (utilisez Ctrl/Alt + touche, ou F1–F12).".to_string()
                })?;
                if normalized == cmd.default_shortcut {
                    cmd.custom_shortcut = None;
                } else {
                    cmd.custom_shortcut = Some(normalized.clone());
                }
                normalized
            }
        };
        self.save();
        Ok(applied)
    }

    /// Checks Chrome Web Store extensions for newer versions via the Omaha update2 XML endpoint
    /// (or `CHROMANION_EXT_UPDATE_URL` in automated tests) and safely stages any available updates.
    pub fn check_and_stage_store_updates(
        &self,
        bridge_url: &str,
        bridge_token: &str,
    ) -> Result<(usize, Vec<StoreUpdateOutcome>), String> {
        let store_exts: Vec<(String, String)> = self
            .extensions
            .iter()
            .filter(|e| e.source == "store" && is_valid_store_id(&e.key))
            .map(|e| (e.key.clone(), e.version.clone()))
            .collect();

        if store_exts.is_empty() {
            return Ok((0, Vec::new()));
        }

        let agent = build_http_agent(25);
        let override_base = std::env::var("CHROMANION_EXT_UPDATE_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let mut checked = 0usize;
        let mut updates = Vec::new();

        for (ext_id, current_version) in store_exts {
            let check_url = match override_base.as_deref() {
                Some(base) => {
                    let sep = if base.contains('?') { '&' } else { '?' };
                    format!("{base}{sep}id={ext_id}&v={current_version}")
                }
                None => format!(
                    "https://clients2.google.com/service/update2/crx?prodversion=135.0.0.0&acceptformat=crx3&x=id%3D{ext_id}%26v%3D{current_version}%26uc"
                ),
            };

            let resp_res = agent
                .get(&check_url)
                .header(
                    "User-Agent",
                    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36",
                )
                .call();

            let mut resp = match resp_res {
                Ok(r) => r,
                Err(_) => continue,
            };
            checked += 1;

            let xml = match resp
                .body_mut()
                .with_config()
                .limit(2 * 1024 * 1024)
                .read_to_string()
            {
                Ok(s) => s,
                Err(_) => continue,
            };

            let parsed = parse_omaha_update_xml(&xml);
            let Some((_, remote_version, codebase)) = parsed
                .into_iter()
                .find(|(aid, _, _)| aid.eq_ignore_ascii_case(&ext_id))
            else {
                continue;
            };

            if codebase.is_empty() || !is_version_newer(&remote_version, &current_version) {
                continue;
            }

            if let Ok(new_ext) = self.download_and_stage_crx_safely(
                &agent,
                &ext_id,
                &codebase,
                bridge_url,
                bridge_token,
            ) {
                updates.push(StoreUpdateOutcome {
                    key: ext_id,
                    old_version: current_version,
                    new_ext,
                });
            }
        }

        Ok((checked, updates))
    }

    fn download_and_stage_crx_safely(
        &self,
        agent: &ureq::Agent,
        ext_id: &str,
        crx_url: &str,
        bridge_url: &str,
        bridge_token: &str,
    ) -> Result<InstalledExtension, String> {
        let mut response = agent
            .get(crx_url)
            .header(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36",
            )
            .call()
            .map_err(|e| format!("Échec du téléchargement de la mise à jour : {e}"))?;

        let crx_bytes = response
            .body_mut()
            .with_config()
            .limit(80 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| format!("Échec lecture paquet de mise à jour : {e}"))?;

        if crx_bytes.is_empty() {
            return Err("Paquet de mise à jour vide.".into());
        }

        let zip_offset = parse_crx_zip_offset(&crx_bytes)?;
        let temp_dir = self.extensions_dir.join(format!("{ext_id}.updating"));
        if temp_dir.exists() {
            let _ = fs::remove_dir_all(&temp_dir);
        }
        fs::create_dir_all(&temp_dir)
            .map_err(|e| format!("Impossible de préparer le dossier de mise à jour : {e}"))?;

        if let Err(err) = extract_zip_safely(&crx_bytes[zip_offset..], &temp_dir) {
            let _ = fs::remove_dir_all(&temp_dir);
            return Err(err);
        }

        let ext = match patch_and_inspect_staged_extension(
            &temp_dir,
            ext_id,
            "store",
            bridge_url,
            bridge_token,
        ) {
            Ok(e) => e,
            Err(err) => {
                let _ = fs::remove_dir_all(&temp_dir);
                return Err(err);
            }
        };

        let dest_dir = self.staged_dir(ext_id);
        let backup_dir = self.extensions_dir.join(format!("{ext_id}.backup"));
        if backup_dir.exists() {
            let _ = fs::remove_dir_all(&backup_dir);
        }

        if dest_dir.exists() {
            if let Err(e) = fs::rename(&dest_dir, &backup_dir) {
                let _ = fs::remove_dir_all(&temp_dir);
                return Err(format!("Impossible de remplacer l'ancienne version : {e}"));
            }
        }
        if let Err(e) = fs::rename(&temp_dir, &dest_dir) {
            // Rollback cleanly
            if backup_dir.exists() {
                let _ = fs::rename(&backup_dir, &dest_dir);
            }
            let _ = fs::remove_dir_all(&temp_dir);
            return Err(format!("Impossible d'installer la nouvelle version : {e}"));
        }
        let _ = fs::remove_dir_all(&backup_dir);
        Ok(ext)
    }

    pub fn set_wv2_id(&mut self, key: &str, wv2_id: String, wv2_name: Option<String>) {
        if let Some(ext) = self.find_mut(key) {
            ext.wv2_id = Some(wv2_id);
            if let Some(n) = wv2_name {
                if !n.trim().is_empty() && (ext.name.starts_with("__MSG_") || ext.name.is_empty()) {
                    ext.name = n;
                }
            }
            self.save();
        }
    }

    pub fn remove_entry(&mut self, key: &str) -> Option<InstalledExtension> {
        let pos = self.extensions.iter().position(|e| e.key == key)?;
        let removed = self.extensions.remove(pos);
        let dir = self.staged_dir(key);
        let _ = fs::remove_dir_all(dir);
        self.save();
        Some(removed)
    }

    pub fn read_icon_bytes(&self, key: &str) -> Option<(&'static str, Vec<u8>)> {
        let ext = self.find(key)?;
        let rel = ext.icon_path.as_deref()?;
        let rel_path = Path::new(rel);
        if rel_path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
        {
            return None;
        }
        let full = self.staged_dir(key).join(rel_path);
        let bytes = fs::read(&full).ok()?;
        let mime = match full
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "svg" => "image/svg+xml",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "ico" => "image/x-icon",
            _ => "image/png",
        };
        Some((mime, bytes))
    }

    /// Stages a local unpacked extension directory into `<data_dir>/Extensions/<key>`,
    /// prepares the runtime compatibility layer, and returns metadata.
    pub fn stage_local_folder(
        &self,
        source_dir: &Path,
        bridge_url: &str,
        bridge_token: &str,
    ) -> Result<InstalledExtension, String> {
        let manifest_src = source_dir.join("manifest.json");
        if !manifest_src.is_file() {
            return Err(format!(
                "Aucun fichier manifest.json trouvé dans « {} »",
                source_dir.display()
            ));
        }
        let folder_name = source_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("extension");
        let key = format!("local-{}", sanitize_key(folder_name));
        let dest_dir = self.staged_dir(&key);
        if dest_dir.exists() {
            let _ = fs::remove_dir_all(&dest_dir);
        }
        copy_dir_recursive_filtered(source_dir, &dest_dir, 0)
            .map_err(|e| format!("Échec de la copie du dossier d'extension : {e}"))?;

        patch_and_inspect_staged_extension(&dest_dir, &key, "local", bridge_url, bridge_token)
    }

    /// Downloads a packaged extension (.crx3) by ID or store listing URL, extracts it safely,
    /// prepares the runtime compatibility layer, and returns metadata.
    pub fn stage_from_chrome_web_store(
        &self,
        id_or_url: &str,
        bridge_url: &str,
        bridge_token: &str,
    ) -> Result<InstalledExtension, String> {
        let ext_id = extract_store_id(id_or_url).ok_or_else(|| {
            "Identifiant ou lien d'extension invalide (32 lettres a-p attendues).".to_string()
        })?;

        let crx_url = format!(
            "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=135.0.0.0&acceptformat=crx3&x=id%3D{ext_id}%26installsource%3Dondemand%26uc"
        );

        let agent = build_http_agent(30);

        let mut response = agent
            .get(&crx_url)
            .header(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36",
            )
            .call()
            .map_err(|e| format!("Échec du téléchargement de l'extension : {e}"))?;

        let crx_bytes = response
            .body_mut()
            .with_config()
            .limit(80 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| format!("Échec de la lecture du paquet d'extension : {e}"))?;

        if crx_bytes.is_empty() {
            return Err("Extension introuvable ou indisponible dans le catalogue.".into());
        }

        let zip_offset = parse_crx_zip_offset(&crx_bytes)?;
        let dest_dir = self.staged_dir(&ext_id);
        if dest_dir.exists() {
            let _ = fs::remove_dir_all(&dest_dir);
        }
        fs::create_dir_all(&dest_dir)
            .map_err(|e| format!("Impossible de créer le dossier d'extension : {e}"))?;

        extract_zip_safely(&crx_bytes[zip_offset..], &dest_dir)?;

        patch_and_inspect_staged_extension(&dest_dir, &ext_id, "store", bridge_url, bridge_token)
    }
}

/// Returns `true` if `url` is a genuine HTTPS Chrome Web Store page
/// (`chromewebstore.google.com` or `chrome.google.com/webstore...`).
pub fn is_chrome_web_store_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
    else {
        return false;
    };
    let (authority, path_and_more) = match rest.find(['/', '?', '#']) {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if authority.contains('@') {
        return false;
    }
    let host = authority.split(':').next().unwrap_or("").to_ascii_lowercase();
    if host == "chromewebstore.google.com" {
        return true;
    }
    if host == "chrome.google.com" {
        let path = path_and_more
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        return path == "/webstore" || path.starts_with("/webstore/");
    }
    false
}

/// Extracts the 32-character store extension ID if `url` is a Chrome Web Store
/// detail listing page (`/detail/.../<id>` or `/webstore/detail/.../<id>`).
pub fn extract_store_listing_id(url: &str) -> Option<String> {
    if !is_chrome_web_store_url(url) {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    if !lower.contains("/detail/") {
        return None;
    }
    extract_store_id(url)
}

/// Extracts a 32-character extension ID (lowercase letters a..=p)
/// from either a raw ID or a store listing URL.
pub fn extract_store_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if is_valid_store_id(trimmed) {
        return Some(trimmed.to_ascii_lowercase());
    }

    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    for segment in without_query.split('/').rev() {
        if is_valid_store_id(segment) {
            return Some(segment.to_ascii_lowercase());
        }
    }
    None
}

fn is_valid_store_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'a'..=b'p' | b'A'..=b'P'))
}

pub fn parse_crx_zip_offset(bytes: &[u8]) -> Result<usize, String> {
    if bytes.len() < 16 {
        return Err("Paquet d'extension trop court ou vide".into());
    }
    if &bytes[0..4] == b"PK\x03\x04" {
        return Ok(0);
    }
    if &bytes[0..4] != b"Cr24" {
        return Err("Format de paquet non reconnu (en-tête Cr24 manquant)".into());
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    match version {
        3 => {
            let header_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            let offset = 12 + header_len;
            if offset >= bytes.len()
                || &bytes[offset..offset.min(bytes.len()).min(offset + 4)] != b"PK\x03\x04"
            {
                if let Some(rel) = bytes[12..].windows(4).position(|w| w == b"PK\x03\x04") {
                    return Ok(12 + rel);
                }
                return Err("Archive ZIP introuvable dans le paquet".into());
            }
            Ok(offset)
        }
        2 => {
            let pubkey_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            let sig_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
            let offset = 16 + pubkey_len + sig_len;
            if offset >= bytes.len() {
                return Err("En-tête de paquet invalide".into());
            }
            Ok(offset)
        }
        other => Err(format!("Version de paquet non prise en charge : {other}")),
    }
}

fn is_disallowed_root_entry(name: &str) -> bool {
    if name.eq_ignore_ascii_case(".git") {
        return true;
    }
    name.starts_with('_')
        && !name.eq_ignore_ascii_case("_locales")
        && !name.eq_ignore_ascii_case("_platform_specific")
}

fn extract_zip_safely(zip_bytes: &[u8], dest_dir: &Path) -> Result<(), String> {
    let cursor = Cursor::new(zip_bytes);
    let mut archive = ZipArchive::new(cursor).map_err(|e| format!("Archive ZIP invalide : {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Erreur de lecture de l'archive : {e}"))?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        if rel_path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
        {
            continue;
        }
        // WebView2 rejects unpacked extensions containing `_metadata` or unknown `_`-prefixed root entries.
        if let Some(Component::Normal(first)) = rel_path.components().next() {
            if is_disallowed_root_entry(&first.to_string_lossy()) {
                continue;
            }
        }
        let out_path = dest_dir.join(&rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("Création dossier échouée : {e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Création parent échouée : {e}"))?;
            }
            let mut out_file = fs::File::create(&out_path)
                .map_err(|e| format!("Création fichier échouée : {e}"))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Extraction fichier échouée : {e}"))?;
        }
    }
    Ok(())
}

fn copy_dir_recursive_filtered(src: &Path, dst: &Path, depth: usize) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_name = entry.file_name();
        if depth == 0 && is_disallowed_root_entry(&file_name.to_string_lossy()) {
            continue;
        }
        let ty = entry.file_type()?;
        let target = dst.join(&file_name);
        if ty.is_dir() {
            copy_dir_recursive_filtered(&entry.path(), &target, depth + 1)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn sanitize_key(raw: &str) -> String {
    let out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "ext".to_string()
    } else {
        trimmed.to_string()
    }
}

fn write_shim_file(
    staged_dir: &Path,
    bridge_url: &str,
    bridge_token: &str,
    ext_key: &str,
) -> std::io::Result<()> {
    let rendered = SHIM_TEMPLATE
        .replace("__CHROMANION_BRIDGE_URL__", bridge_url)
        .replace("__CHROMANION_BRIDGE_TOKEN__", bridge_token)
        .replace("__CHROMANION_EXT_KEY__", ext_key);
    fs::write(staged_dir.join("chromanion-shim.js"), rendered)
}

fn lookup_i18n_key(staged_dir: &Path, msg_key: &str, default_locale: Option<&str>) -> Option<String> {
    let mut locales: Vec<String> = vec!["fr".to_string(), "fr_FR".to_string()];
    if let Some(dl) = default_locale {
        let norm_under = dl.replace('-', "_");
        let norm_dash = dl.replace('_', "-");
        locales.push(dl.to_string());
        if norm_under != dl {
            locales.push(norm_under.clone());
        }
        if norm_dash != dl {
            locales.push(norm_dash);
        }
        if let Some((base, _)) = norm_under.split_once('_') {
            locales.push(base.to_string());
        }
    }
    locales.extend(["en".to_string(), "en_US".to_string(), "en_GB".to_string()]);

    let mut tried = HashSet::new();
    for loc in locales {
        if !tried.insert(loc.to_ascii_lowercase()) {
            continue;
        }
        let path = staged_dir.join("_locales").join(&loc).join("messages.json");
        if let Ok(content) = fs::read_to_string(path) {
            let clean = content.trim_start_matches('\u{feff}');
            if let Ok(map) = serde_json::from_str::<Value>(clean) {
                if let Some(obj) = map.as_object() {
                    for (k, v) in obj {
                        if k.eq_ignore_ascii_case(msg_key) {
                            if let Some(m) = v.get("message").and_then(|m| m.as_str()) {
                                return Some(m.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn resolve_i18n_message(staged_dir: &Path, raw: &str, default_locale: Option<&str>) -> String {
    let trimmed = raw.trim();
    if !trimmed.contains("__MSG_") {
        return trimmed.to_string();
    }
    let mut result = String::with_capacity(trimmed.len());
    let mut rest = trimmed;
    while let Some(start) = rest.find("__MSG_") {
        result.push_str(&rest[..start]);
        let after_prefix = &rest[start + 6..];
        if let Some(end) = after_prefix.find("__") {
            let msg_key = &after_prefix[..end];
            if let Some(resolved) = lookup_i18n_key(staged_dir, msg_key, default_locale) {
                result.push_str(&resolved);
            } else {
                result.push_str(&rest[start..start + 6 + end + 2]);
            }
            rest = &after_prefix[end + 2..];
        } else {
            result.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    result.push_str(rest);
    result
}

fn pick_best_icon(val: Option<&Value>, staged_dir: &Path) -> Option<String> {
    let v = val?;
    let normalize = |s: &str| s.trim_start_matches('/').trim_start_matches("./").to_string();
    let exists_in_stage = |rel: &str| {
        let p = Path::new(rel);
        !p.components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
            && staged_dir.join(p).is_file()
    };

    if let Some(s) = v.as_str() {
        let norm = normalize(s);
        return exists_in_stage(&norm).then_some(norm);
    }
    let obj = v.as_object()?;
    for pref in ["48", "32", "64", "128", "38", "24", "19", "16"] {
        if let Some(s) = obj.get(pref).and_then(|x| x.as_str()) {
            let norm = normalize(s);
            if exists_in_stage(&norm) {
                return Some(norm);
            }
        }
    }
    obj.values().find_map(|x| {
        let s = x.as_str()?;
        let norm = normalize(s);
        exists_in_stage(&norm).then_some(norm)
    })
}

fn read_sandbox_pages(manifest_path: &Path) -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(raw) = fs::read_to_string(manifest_path) else {
        return set;
    };
    let clean = raw.trim_start_matches('\u{feff}');
    let Ok(manifest) = serde_json::from_str::<Value>(clean) else {
        return set;
    };
    if let Some(pages) = manifest
        .get("sandbox")
        .and_then(|s| s.get("pages"))
        .and_then(|p| p.as_array())
    {
        for p in pages {
            if let Some(s) = p.as_str() {
                set.insert(
                    s.trim_start_matches('/')
                        .trim_start_matches("./")
                        .replace('\\', "/")
                        .to_ascii_lowercase(),
                );
            }
        }
    }
    set
}

fn inject_shim_into_all_html(staged_dir: &Path, sandbox_pages: &HashSet<String>) {
    inject_shim_walk(staged_dir, staged_dir, sandbox_pages);
}

fn inject_shim_walk(root: &Path, current: &Path, sandbox_pages: &HashSet<String>) {
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ty) = entry.file_type() else {
            continue;
        };
        if ty.is_dir() {
            inject_shim_walk(root, &path, sandbox_pages);
        } else if ty.is_file() {
            let is_html = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
                .unwrap_or(false);
            if !is_html {
                continue;
            }
            if let Ok(rel) = path.strip_prefix(root) {
                let norm = rel.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
                if sandbox_pages.contains(&norm) {
                    continue;
                }
            }
            inject_shim_into_html(&path);
        }
    }
}

fn inject_shim_into_html(html_path: &Path) {
    let Ok(html) = fs::read_to_string(html_path) else {
        return;
    };
    if html.contains("chromanion-shim.js") {
        return;
    }
    let tag = r#"<script src="/chromanion-shim.js"></script>"#;
    let lower = html.to_ascii_lowercase();
    let patched = if let Some(idx) = lower.find("<head>") {
        let pos = idx + 6;
        format!("{}{tag}{}", &html[..pos], &html[pos..])
    } else if let Some(idx) = lower.find("<head ") {
        if let Some(end) = lower[idx..].find('>') {
            let pos = idx + end + 1;
            format!("{}{tag}{}", &html[..pos], &html[pos..])
        } else {
            format!("{tag}\n{html}")
        }
    } else if let Some(idx) = lower.find("<html") {
        if let Some(end) = lower[idx..].find('>') {
            let pos = idx + end + 1;
            format!("{}{tag}{}", &html[..pos], &html[pos..])
        } else {
            format!("{tag}\n{html}")
        }
    } else if let Some(idx) = lower.find("<!doctype") {
        if let Some(end) = lower[idx..].find('>') {
            let pos = idx + end + 1;
            format!("{}\n{tag}{}", &html[..pos], &html[pos..])
        } else {
            format!("{tag}\n{html}")
        }
    } else {
        format!("{tag}\n{html}")
    };
    let _ = fs::write(html_path, patched);
}

/// Patches a staged extension copy so its Service Worker / background scripts and HTML pages load
/// `chromanion-shim.js` and are permitted to communicate with the local runtime.
fn patch_and_inspect_staged_extension(
    staged_dir: &Path,
    key: &str,
    source: &str,
    bridge_url: &str,
    bridge_token: &str,
) -> Result<InstalledExtension, String> {
    let manifest_path = staged_dir.join("manifest.json");
    let raw_manifest = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Impossible de lire manifest.json : {e}"))?;
    let clean_manifest = raw_manifest.trim_start_matches('\u{feff}');
    let mut manifest: Value = serde_json::from_str(clean_manifest)
        .map_err(|e| format!("manifest.json invalide : {e}"))?;

    let default_locale = manifest
        .get("default_locale")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let raw_name = manifest
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(key);
    let name = resolve_i18n_message(staged_dir, raw_name, default_locale.as_deref());

    let version = manifest
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("0.0.0")
        .to_string();

    let raw_desc = manifest
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let description = resolve_i18n_message(staged_dir, raw_desc, default_locale.as_deref());

    let action_obj = manifest.get("action").or_else(|| manifest.get("browser_action"));
    let default_popup = action_obj
        .and_then(|a| a.get("default_popup"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim_start_matches('/').trim_start_matches("./").to_string())
        .filter(|s| !s.is_empty());

    let action_title = action_obj
        .and_then(|a| a.get("default_title"))
        .and_then(|v| v.as_str())
        .map(|s| resolve_i18n_message(staged_dir, s, default_locale.as_deref()))
        .unwrap_or_else(|| name.clone());

    let icon_path = pick_best_icon(action_obj.and_then(|a| a.get("default_icon")), staged_dir)
        .or_else(|| pick_best_icon(manifest.get("icons"), staged_dir));

    let options_page = manifest
        .get("options_page")
        .and_then(|v| v.as_str())
        .or_else(|| {
            manifest
                .get("options_ui")
                .and_then(|u| u.get("page"))
                .and_then(|v| v.as_str())
        })
        .map(|s| s.trim_start_matches('/').trim_start_matches("./").to_string())
        .filter(|s| !s.is_empty());

    let default_side_panel = parse_side_panel_path(&manifest);
    let commands = parse_manifest_commands(&manifest, staged_dir, default_locale.as_deref());

    let permissions: Vec<String> = manifest
        .get("permissions")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    // 1. Write chromanion-shim.js (must NOT start with '_' — WebView2 reserves leading '_'!)
    write_shim_file(staged_dir, bridge_url, bridge_token, key)
        .map_err(|e| format!("Échec écriture chromanion-shim.js : {e}"))?;

    // 2. Wrap background.service_worker (MV3) or prepend to background.scripts (MV2)
    if let Some(bg) = manifest.get_mut("background").and_then(|b| b.as_object_mut()) {
        if let Some(orig_sw) = bg
            .get("service_worker")
            .and_then(|v| v.as_str())
            .map(|s| s.trim_start_matches('/').trim_start_matches("./").to_string())
            .filter(|s| !s.is_empty())
        {
            let orig_path = Path::new(&orig_sw);
            let file_name = orig_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&orig_sw);
            if file_name != "chromanion-sw.js" {
                let is_module = bg
                    .get("type")
                    .and_then(|v| v.as_str())
                    .map(|t| t.eq_ignore_ascii_case("module"))
                    .unwrap_or(false);

                let wrapper_rel = match orig_path.parent() {
                    Some(parent)
                        if !parent.as_os_str().is_empty() && parent != Path::new(".") =>
                    {
                        format!(
                            "{}/chromanion-sw.js",
                            parent.to_string_lossy().replace('\\', "/")
                        )
                    }
                    _ => "chromanion-sw.js".to_string(),
                };

                let wrapper_code = if is_module {
                    format!("import '/chromanion-shim.js';\nimport './{file_name}';\n")
                } else {
                    format!("importScripts('/chromanion-shim.js', './{file_name}');\n")
                };
                fs::write(staged_dir.join(&wrapper_rel), wrapper_code)
                    .map_err(|e| format!("Échec écriture wrapper service worker : {e}"))?;
                bg.insert("service_worker".into(), json!(wrapper_rel));
            }
        } else if let Some(scripts) = bg.get_mut("scripts").and_then(|s| s.as_array_mut()) {
            let has_shim = scripts
                .iter()
                .any(|v| v.as_str().map(|s| s.ends_with("chromanion-shim.js")).unwrap_or(false));
            if !has_shim {
                scripts.insert(0, json!("chromanion-shim.js"));
            }
        }
    }

    // 3. Ensure loopback permission so Service Worker & Extension Pages can reach 127.0.0.1 runtime
    let mv = manifest
        .get("manifest_version")
        .and_then(|v| v.as_u64())
        .unwrap_or(3);
    if mv >= 3 {
        let hp = manifest
            .as_object_mut()
            .unwrap()
            .entry("host_permissions")
            .or_insert_with(|| json!([]));
        if let Some(arr) = hp.as_array_mut() {
            if !arr.iter().any(|v| v.as_str() == Some("http://127.0.0.1/*")) {
                arr.push(json!("http://127.0.0.1/*"));
            }
        }
        // Relax extension_pages CSP connect-src / default-src only if explicitly restricted
        if let Some(csp) = manifest
            .get_mut("content_security_policy")
            .and_then(|c| c.as_object_mut())
        {
            if let Some(ep) = csp
                .get("extension_pages")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
            {
                let updated = patch_csp_connect_src(&ep);
                csp.insert("extension_pages".into(), json!(updated));
            }
        }
    } else {
        let perms = manifest
            .as_object_mut()
            .unwrap()
            .entry("permissions")
            .or_insert_with(|| json!([]));
        if let Some(arr) = perms.as_array_mut() {
            if !arr.iter().any(|v| v.as_str() == Some("http://127.0.0.1/*")) {
                arr.push(json!("http://127.0.0.1/*"));
            }
        }
        if let Some(ep) = manifest
            .get("content_security_policy")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
        {
            let updated = patch_csp_connect_src(&ep);
            manifest
                .as_object_mut()
                .unwrap()
                .insert("content_security_policy".into(), json!(updated));
        }
    }

    // 3b. Exclude our internal Shell UI origin from every extension content script
    //     so all WebViews can share ONE single lightweight WebView2 WebContext!
    exclude_shell_origin_in_manifest(&mut manifest);

    if let Ok(serialized) = serde_json::to_string_pretty(&manifest) {
        let _ = fs::write(&manifest_path, serialized);
    }

    // 4. Inject shim into ALL non-sandboxed extension HTML pages (popup, options, side panel, dashboards, etc.)
    let sandbox_pages = read_sandbox_pages(&manifest_path);
    inject_shim_into_all_html(staged_dir, &sandbox_pages);

    Ok(InstalledExtension {
        key: key.to_string(),
        wv2_id: None,
        name,
        version,
        description,
        enabled: true,
        pinned: true,
        allow_in_private: false,
        default_popup,
        runtime_popup: None,
        default_side_panel,
        options_page,
        icon_path,
        permissions,
        commands,
        source: source.to_string(),
        badge_text: String::new(),
        badge_color: String::new(),
        title: action_title,
        last_updated_at: now_unix_secs(),
    })
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn build_http_agent(timeout_secs: u64) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .build()
        .new_agent()
}

fn parse_side_panel_path(manifest: &Value) -> Option<String> {
    manifest
        .get("side_panel")
        .and_then(|sp| sp.get("default_path"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim_start_matches('/').trim_start_matches("./").to_string())
        .filter(|s| !s.is_empty())
}

fn parse_manifest_commands(
    manifest: &Value,
    staged_dir: &Path,
    default_locale: Option<&str>,
) -> Vec<ExtensionCommand> {
    let Some(cmds) = manifest.get("commands").and_then(|c| c.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(cmds.len());
    for (name, cfg) in cmds {
        let raw_desc = cfg
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let description = if raw_desc.is_empty() && name == "_execute_action" {
            "Activer l'extension".to_string()
        } else {
            resolve_i18n_message(staged_dir, raw_desc, default_locale)
        };
        let raw_sk = cfg.get("suggested_key").and_then(|sk| {
            sk.as_str().or_else(|| {
                sk.get("windows")
                    .and_then(|v| v.as_str())
                    .or_else(|| sk.get("default").and_then(|v| v.as_str()))
            })
        });
        let default_shortcut = raw_sk
            .and_then(normalize_command_shortcut)
            .unwrap_or_default();
        out.push(ExtensionCommand {
            name: name.clone(),
            description,
            default_shortcut,
            custom_shortcut: None,
        });
    }
    out.sort_by(|a, b| {
        let a_exec = a.name == "_execute_action" || a.name == "_execute_browser_action";
        let b_exec = b.name == "_execute_action" || b.name == "_execute_browser_action";
        b_exec.cmp(&a_exec).then_with(|| a.name.cmp(&b.name))
    });
    out
}

fn hydrate_manifest_extras(staged_dir: &Path, ext: &mut InstalledExtension) -> bool {
    let manifest_path = staged_dir.join("manifest.json");
    let Ok(raw) = fs::read_to_string(&manifest_path) else {
        return false;
    };
    let Ok(manifest) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
        return false;
    };
    let mut changed = false;
    if ext.default_side_panel.is_none() {
        if let Some(sp) = parse_side_panel_path(&manifest) {
            ext.default_side_panel = Some(sp);
            changed = true;
        }
    }
    let default_locale = manifest
        .get("default_locale")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let parsed_cmds = parse_manifest_commands(&manifest, staged_dir, default_locale.as_deref());
    if ext.commands.is_empty() && !parsed_cmds.is_empty() {
        ext.commands = parsed_cmds;
        changed = true;
    }
    changed
}

/// Compares dotted numeric extension versions (`"2026.12.1"` > `"2026.11.2"`).
pub fn is_version_newer(remote: &str, local: &str) -> bool {
    let parse_parts = |s: &str| -> Vec<u64> {
        s.trim()
            .split('.')
            .map(|seg| {
                seg.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u64>()
                    .unwrap_or(0)
            })
            .collect()
    };
    let r = parse_parts(remote);
    let l = parse_parts(local);
    let len = r.len().max(l.len());
    for i in 0..len {
        let rv = *r.get(i).unwrap_or(&0);
        let lv = *l.get(i).unwrap_or(&0);
        if rv != lv {
            return rv > lv;
        }
    }
    false
}

/// Extracts `(appid, version, codebase)` entries from an Omaha `<gupdate>` XML response.
pub fn parse_omaha_update_xml(xml: &str) -> Vec<(String, String, String)> {
    let mut results = Vec::new();
    let mut rest = xml;
    while let Some(app_idx) = rest.find("<app ") {
        let after_app = &rest[app_idx..];
        let app_block_end = after_app
            .find("</app>")
            .map(|i| i + 6)
            .unwrap_or(after_app.len());
        let block = &after_app[..app_block_end];
        if let Some(appid) = extract_xml_attr(block, "appid") {
            if let Some(uc_idx) = block.find("<updatecheck") {
                let uc_slice = &block[uc_idx..];
                let uc_end = uc_slice.find('>').map(|i| i + 1).unwrap_or(uc_slice.len());
                let uc_tag = &uc_slice[..uc_end];
                let status = extract_xml_attr(uc_tag, "status").unwrap_or_default();
                if status.is_empty() || status.eq_ignore_ascii_case("ok") {
                    let version = extract_xml_attr(uc_tag, "version").unwrap_or_default();
                    let codebase = extract_xml_attr(uc_tag, "codebase")
                        .map(|u| decode_xml_entities(&u))
                        .unwrap_or_default();
                    if !version.is_empty() && !codebase.is_empty() {
                        results.push((appid, version, codebase));
                    }
                }
            }
        }
        rest = &after_app[app_block_end..];
    }
    results
}

fn extract_xml_attr(tag: &str, attr_name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{attr_name}={quote}");
        if let Some(idx) = tag.find(&needle) {
            let val_start = idx + needle.len();
            if let Some(end) = tag[val_start..].find(quote) {
                return Some(tag[val_start..val_start + end].to_string());
            }
        }
    }
    None
}

fn decode_xml_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// Evaluates a Chrome extension match pattern (e.g. `<all_urls>`, `https://*.example.com/*`)
/// against a concrete URL.
#[allow(dead_code)]
pub fn match_chrome_url_pattern(pattern: &str, url: &str) -> bool {
    let pat = pattern.trim();
    if pat == "<all_urls>" || pat == "*" {
        return true;
    }
    if url.is_empty() {
        return false;
    }
    let Some((pat_scheme, pat_rest)) = pat.split_once("://") else {
        return wildcard_match(pat, url);
    };
    let Some((url_scheme, url_rest)) = url.split_once("://") else {
        return false;
    };
    if pat_scheme == "*" {
        if !url_scheme.eq_ignore_ascii_case("http") && !url_scheme.eq_ignore_ascii_case("https") {
            return false;
        }
    } else if !pat_scheme.eq_ignore_ascii_case(url_scheme) {
        return false;
    }

    let (pat_host, pat_path) = match pat_rest.find('/') {
        Some(i) => (&pat_rest[..i], &pat_rest[i..]),
        None => (pat_rest, "/*"),
    };
    let (url_auth, url_path) = match url_rest.find('/') {
        Some(i) => (&url_rest[..i], &url_rest[i..]),
        None => (url_rest, "/"),
    };
    let url_host = url_auth
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(url_auth)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let pat_host_lower = pat_host.to_ascii_lowercase();

    let host_ok = if pat_host_lower == "*" {
        true
    } else if let Some(suffix) = pat_host_lower.strip_prefix("*.") {
        url_host == suffix
            || (url_host.len() > suffix.len()
                && url_host.ends_with(suffix)
                && url_host.as_bytes()[url_host.len() - suffix.len() - 1] == b'.')
    } else {
        url_host == pat_host_lower
    };

    host_ok && wildcard_match(pat_path, url_path)
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p = pattern.as_bytes();
    let t = text.as_bytes();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

fn exclude_shell_origin_in_manifest(manifest: &mut Value) -> bool {
    let mut changed = false;
    if let Some(scripts) = manifest
        .get_mut("content_scripts")
        .and_then(|v| v.as_array_mut())
    {
        for cs in scripts {
            if let Some(obj) = cs.as_object_mut() {
                let excludes = obj.entry("exclude_matches").or_insert_with(|| json!([]));
                if let Some(arr) = excludes.as_array_mut() {
                    if !arr
                        .iter()
                        .any(|v| v.as_str() == Some("*://chromanion-ui.localhost/*"))
                    {
                        arr.push(json!("*://chromanion-ui.localhost/*"));
                        changed = true;
                    }
                }
            }
        }
    }
    changed
}

fn ensure_shell_excluded_in_manifest(manifest_path: &Path) -> std::io::Result<()> {
    let raw = fs::read_to_string(manifest_path)?;
    let clean = raw.trim_start_matches('\u{feff}');
    let Ok(mut manifest) = serde_json::from_str::<Value>(clean) else {
        return Ok(());
    };
    if exclude_shell_origin_in_manifest(&mut manifest) {
        if let Ok(serialized) = serde_json::to_string_pretty(&manifest) {
            fs::write(manifest_path, serialized)?;
        }
    }
    Ok(())
}

/// Relaxes an explicit `connect-src` (or fallback `default-src` when `connect-src` is absent)
/// to allow loopback `http://127.0.0.1:*`. Never adds a restrictive `connect-src` if neither exists.
fn patch_csp_connect_src(csp: &str) -> String {
    if csp.contains("http://127.0.0.1:*") {
        return csp.to_string();
    }

    let mut directives: Vec<String> = csp
        .split(';')
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
        .collect();

    let mut has_connect_src = false;
    for dir in &mut directives {
        let mut tokens = dir.split_whitespace();
        if let Some(name) = tokens.next() {
            if name.eq_ignore_ascii_case("connect-src") {
                has_connect_src = true;
                let rest: Vec<&str> = tokens.collect();
                if rest.len() == 1 && rest[0].eq_ignore_ascii_case("'none'") {
                    *dir = format!("{name} http://127.0.0.1:*");
                } else {
                    *dir = format!("{name} http://127.0.0.1:* {}", rest.join(" "));
                }
            }
        }
    }

    if !has_connect_src {
        for dir in &mut directives {
            let mut tokens = dir.split_whitespace();
            if let Some(name) = tokens.next() {
                if name.eq_ignore_ascii_case("default-src") {
                    let rest: Vec<&str> = tokens.collect();
                    if rest.len() == 1 && rest[0].eq_ignore_ascii_case("'none'") {
                        *dir = format!("{name} http://127.0.0.1:*");
                    } else {
                        *dir = format!("{name} http://127.0.0.1:* {}", rest.join(" "));
                    }
                }
            }
        }
    }

    directives.join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_store_id_from_raw_and_urls() {
        let id = "nngceckbapebfimnlniiiahkandclblb";
        assert_eq!(extract_store_id(id).as_deref(), Some(id));
        assert_eq!(
            extract_store_id("https://chromewebstore.google.com/detail/bitwarden-password-manage/nngceckbapebfimnlniiiahkandclblb?hl=fr").as_deref(),
            Some(id)
        );
        assert_eq!(extract_store_id("https://example.com/not-an-id"), None);
    }

    #[test]
    fn validates_chrome_web_store_origins_strictly() {
        assert!(is_chrome_web_store_url("https://chromewebstore.google.com/"));
        assert!(is_chrome_web_store_url(
            "https://chromewebstore.google.com/detail/bitwarden-password-manage/nngceckbapebfimnlniiiahkandclblb?hl=fr"
        ));
        assert!(is_chrome_web_store_url(
            "https://chrome.google.com/webstore/detail/ublock/ddkjiahejlhfcafbddmgiahcphecmpfh"
        ));
        assert!(!is_chrome_web_store_url("http://chromewebstore.google.com/"));
        assert!(!is_chrome_web_store_url("https://chromewebstore.google.com.evil.com/detail/a/nngceckbapebfimnlniiiahkandclblb"));
        assert!(!is_chrome_web_store_url("https://chromewebstore.google.com@evil.com/detail/a/nngceckbapebfimnlniiiahkandclblb"));
        assert!(!is_chrome_web_store_url("https://chrome.google.com/other"));
        assert_eq!(
            extract_store_listing_id(
                "https://chromewebstore.google.com/detail/nngceckbapebfimnlniiiahkandclblb"
            )
            .as_deref(),
            Some("nngceckbapebfimnlniiiahkandclblb")
        );
        assert_eq!(
            extract_store_listing_id("https://chromewebstore.google.com/category/extensions"),
            None
        );
    }

    #[test]
    fn parses_crx3_header_offset() {
        let mut fake = Vec::new();
        fake.extend_from_slice(b"Cr24");
        fake.extend_from_slice(&3u32.to_le_bytes());
        fake.extend_from_slice(&4u32.to_le_bytes());
        fake.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);
        fake.extend_from_slice(b"PK\x03\x04rest");
        assert_eq!(parse_crx_zip_offset(&fake).unwrap(), 16);
    }

    #[test]
    fn patches_csp_without_adding_restrictive_connect_src() {
        // Bitwarden-style CSP (no connect-src, no default-src) must stay untouched!
        let bw = "script-src 'self' 'wasm-unsafe-eval'; object-src 'self'";
        assert_eq!(patch_csp_connect_src(bw), bw);

        // Explicit connect-src gets loopback allowed
        let explicit = "script-src 'self'; connect-src https://api.example.com";
        assert_eq!(
            patch_csp_connect_src(explicit),
            "script-src 'self'; connect-src http://127.0.0.1:* https://api.example.com"
        );

        // connect-src 'none' replaces 'none' instead of leaving invalid 'none'
        assert_eq!(
            patch_csp_connect_src("connect-src 'none'"),
            "connect-src http://127.0.0.1:*"
        );

        // default-src 'self' without connect-src gets loopback added to default-src
        assert_eq!(
            patch_csp_connect_src("default-src 'self'"),
            "default-src http://127.0.0.1:* 'self'"
        );
    }

    #[test]
    fn effective_popup_respects_runtime_empty_disable() {
        let mut ext = InstalledExtension {
            key: "k".into(),
            wv2_id: Some("id".into()),
            name: "Ext".into(),
            version: "1.0".into(),
            description: String::new(),
            enabled: true,
            pinned: true,
            allow_in_private: false,
            default_popup: Some("popup.html".into()),
            runtime_popup: None,
            default_side_panel: None,
            options_page: None,
            icon_path: None,
            permissions: Vec::new(),
            commands: Vec::new(),
            source: "local".into(),
            badge_text: String::new(),
            badge_color: String::new(),
            title: String::new(),
            last_updated_at: 0,
        };
        assert_eq!(ext.effective_popup(), Some("popup.html"));
        ext.runtime_popup = Some(String::new());
        assert_eq!(ext.effective_popup(), None);
        ext.runtime_popup = Some("alt.html".into());
        assert_eq!(ext.effective_popup(), Some("alt.html"));
    }

    #[test]
    fn stages_local_extension_filters_metadata_and_injects_all_html() {
        let tmp = std::env::temp_dir().join("chromanion_ext_stage_test_v2");
        let _ = fs::remove_dir_all(&tmp);
        let src = tmp.join("sample_ext");
        fs::create_dir_all(src.join("_metadata")).unwrap();
        fs::create_dir_all(src.join("pages")).unwrap();
        fs::write(src.join("_metadata").join("verified_contents.json"), "{}").unwrap();
        fs::write(
            src.join("manifest.json"),
            r#"{
                "manifest_version": 3,
                "name": "Test Ext",
                "version": "1.0",
                "background": {"service_worker": "./worker.js"},
                "action": {"default_popup": "popup.html"},
                "sandbox": {"pages": ["pages/sandbox.html"]},
                "content_scripts": [{"matches": ["<all_urls>"], "js": ["cs.js"]}]
            }"#,
        )
        .unwrap();
        fs::write(src.join("worker.js"), "console.log('hi');").unwrap();
        fs::write(src.join("cs.js"), "console.log('cs');").unwrap();
        fs::write(
            src.join("popup.html"),
            "<!doctype html><head><title>P</title></head><body>Hi</body>",
        )
        .unwrap();
        fs::write(
            src.join("pages").join("dashboard.html"),
            "<!doctype html><html><body>Dash</body></html>",
        )
        .unwrap();
        fs::write(
            src.join("pages").join("sandbox.html"),
            "<!doctype html><html><body>Sandbox</body></html>",
        )
        .unwrap();

        let mgr = ExtensionManager::load(&tmp.join("data"));
        let ext = mgr
            .stage_local_folder(&src, "http://127.0.0.1:9999", "tok123")
            .unwrap();

        assert_eq!(ext.name, "Test Ext");
        let staged = mgr.staged_dir(&ext.key);
        assert!(!staged.join("_metadata").exists(), "_metadata must be excluded");
        let sw = fs::read_to_string(staged.join("chromanion-sw.js")).unwrap();
        assert!(sw.contains("importScripts('/chromanion-shim.js', './worker.js')"));
        let popup = fs::read_to_string(staged.join("popup.html")).unwrap();
        assert!(popup.contains("chromanion-shim.js"));
        let dash = fs::read_to_string(staged.join("pages").join("dashboard.html")).unwrap();
        assert!(dash.contains("chromanion-shim.js"));
        let sandbox = fs::read_to_string(staged.join("pages").join("sandbox.html")).unwrap();
        assert!(!sandbox.contains("chromanion-shim.js"), "sandbox pages must not be patched");

        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(staged.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["background"]["service_worker"], "chromanion-sw.js");
        assert!(manifest["host_permissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "http://127.0.0.1/*"));
        assert!(manifest["content_scripts"][0]["exclude_matches"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "*://chromanion-ui.localhost/*"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_shortcuts_commands_side_panel_and_preserves_prefs_on_update() {
        assert_eq!(
            normalize_command_shortcut("command+shift+l").as_deref(),
            Some("Ctrl+Shift+L")
        );
        assert_eq!(
            normalize_command_shortcut("alt+shift+p").as_deref(),
            Some("Alt+Shift+P")
        );
        assert_eq!(normalize_command_shortcut("F9").as_deref(), Some("F9"));
        assert_eq!(normalize_command_shortcut("A"), None); // bare letter without modifier rejected
        assert_eq!(normalize_command_shortcut("Ctrl+Shift"), None); // modifier-only rejected

        let tmp = std::env::temp_dir().join("chromanion_ext_bridge_v3_test");
        let _ = fs::remove_dir_all(&tmp);
        let src = tmp.join("panel_ext");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("manifest.json"),
            r#"{
                "manifest_version": 3,
                "name": "Panel & Cmds",
                "version": "1.0.0",
                "side_panel": { "default_path": "panel.html" },
                "commands": {
                    "_execute_action": { "suggested_key": { "default": "Ctrl+Shift+Y" } },
                    "quick_note": { "suggested_key": { "windows": "Alt+Shift+N" }, "description": "Open note" }
                }
            }"#,
        )
        .unwrap();
        fs::write(src.join("panel.html"), "<html><body>Panel</body></html>").unwrap();

        let mut mgr = ExtensionManager::load(&tmp.join("data"));
        let ext = mgr
            .stage_local_folder(&src, "http://127.0.0.1:9999", "tok")
            .unwrap();
        assert_eq!(ext.default_side_panel.as_deref(), Some("panel.html"));
        assert_eq!(ext.commands.len(), 2);
        assert!(ext.pinned);
        assert!(!ext.allow_in_private);

        mgr.register_or_update(ext.clone());
        {
            let e = mgr.find_mut(&ext.key).unwrap();
            e.pinned = false;
            e.allow_in_private = true;
        }
        let applied = mgr
            .set_command_shortcut(&ext.key, "quick_note", Some("ctrl+shift+k"))
            .unwrap();
        assert_eq!(applied, "Ctrl+Shift+K");

        // Simulating an extension update must preserve pinned, allow_in_private, and custom shortcuts!
        let mut updated = ext.clone();
        updated.version = "1.1.0".to_string();
        mgr.register_or_update(updated);

        let after = mgr.find(&ext.key).unwrap();
        assert_eq!(after.version, "1.1.0");
        assert!(!after.pinned);
        assert!(after.allow_in_private);
        let qn = after.commands.iter().find(|c| c.name == "quick_note").unwrap();
        assert_eq!(qn.effective_shortcut(), "Ctrl+Shift+K");
        assert!(qn.is_custom());

        // Reset restores manifest default
        mgr.set_command_shortcut(&ext.key, "quick_note", None)
            .unwrap();
        let qn2 = mgr
            .find(&ext.key)
            .unwrap()
            .commands
            .iter()
            .find(|c| c.name == "quick_note")
            .unwrap();
        assert_eq!(qn2.effective_shortcut(), "Alt+Shift+N");
        assert!(!qn2.is_custom());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_omaha_update_xml_and_compares_versions() {
        assert!(is_version_newer("2026.12.0", "2026.11.2"));
        assert!(is_version_newer("1.2.10", "1.2.9"));
        assert!(is_version_newer("2.0", "1.9.9"));
        assert!(!is_version_newer("1.2.0", "1.2.0"));
        assert!(!is_version_newer("1.1.9", "1.2.0"));

        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <gupdate xmlns="http://www.google.com/update2/response" protocol="2.0">
          <app appid="nngceckbapebfimnlniiiahkandclblb" status="ok">
            <updatecheck codebase="https://clients2.googleusercontent.com/crx/blobs/test.crx?a=1&amp;b=2" version="2026.12.1" status="ok"/>
          </app>
          <app appid="ddkjiahejlhfcafbddmgiahcphecmpfh" status="ok">
            <updatecheck status="noupdate"/>
          </app>
        </gupdate>"#;

        let parsed = parse_omaha_update_xml(xml);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "nngceckbapebfimnlniiiahkandclblb");
        assert_eq!(parsed[0].1, "2026.12.1");
        assert_eq!(
            parsed[0].2,
            "https://clients2.googleusercontent.com/crx/blobs/test.crx?a=1&b=2"
        );
    }
}
