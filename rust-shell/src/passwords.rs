//! Local DPAPI-encrypted Password Manager & Autofill store for Chromanion,
//! plus read/import integration with WebView2's native `Login Data` database
//! and Chrome/Edge/Bitwarden-compatible CSV import/export.

use base64::Engine as _;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const WEBKIT_EPOCH_OFFSET_US: i64 = 11_644_473_600_000_000;
const MAX_VAULT_ENTRIES: usize = 5_000;
const MAX_AUTOFILL_PROFILES: usize = 100;
const MAX_NEVER_SAVE_DOMAINS: usize = 500;

static WV2_SNAPSHOT_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasswordStrength {
    Weak,
    Fair,
    Strong,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasswordEntry {
    pub id: u64,
    pub origin: String,
    pub url: String,
    pub title: String,
    pub username: String,
    /// Encrypted secret (`"dpapi:<b64>"` on Windows, `"plain:<b64>"` fallback on non-Windows).
    pub password_enc: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub created_at_ms: u64,
    #[serde(default)]
    pub updated_at_ms: u64,
    #[serde(default)]
    pub last_used_ms: Option<u64>,
    #[serde(default = "default_source")]
    pub source: String,
}

fn default_source() -> String {
    "chromanion".to_string()
}

/// Safe non-secret summary sent to the UI (`UiSnapshot`).
/// Never includes plaintext or encrypted password bytes.
#[derive(Debug, Clone, Serialize)]
pub struct UiPasswordSummary {
    pub id: u64,
    pub origin: String,
    pub domain: String,
    pub url: String,
    pub title: String,
    pub username: String,
    pub notes: String,
    pub password_len: usize,
    pub strength: PasswordStrength,
    pub is_reused: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub last_used_ms: Option<u64>,
    pub source: String,
}

/// Safe non-secret match sent for the active tab's quick-autofill omnibox button.
#[derive(Debug, Clone, Serialize)]
pub struct UiPasswordMatch {
    pub id: u64,
    pub title: String,
    pub domain: String,
    pub username: String,
    pub source: String,
}

/// Safe non-secret summary for a credential detected in WebView2's native `Login Data`.
#[derive(Debug, Clone, Serialize)]
pub struct UiWebView2PasswordSummary {
    pub key: String,
    pub origin: String,
    pub domain: String,
    pub url: String,
    pub username: String,
    pub created_at_ms: u64,
    pub last_used_ms: Option<u64>,
    pub readable: bool,
    pub already_in_vault: bool,
}

/// Internal record read from WebView2's `Login Data` (never serialized to UI).
#[derive(Debug, Clone)]
pub struct WebView2LoginRecord {
    pub key: String,
    pub origin: String,
    pub domain: String,
    pub url: String,
    pub username: String,
    pub password: Option<String>,
    pub created_at_ms: u64,
    pub last_used_ms: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct WebView2ScanResult {
    pub logins: Vec<WebView2LoginRecord>,
    pub never_save_domains: Vec<String>,
    #[allow(dead_code)]
    pub db_found: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutofillProfile {
    pub id: u64,
    pub label: String,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub organization: String,
    #[serde(default)]
    pub street: String,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub postal_code: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub created_at_ms: u64,
    #[serde(default)]
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PasswordsFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default = "default_next_id")]
    next_password_id: u64,
    #[serde(default = "default_next_id")]
    next_profile_id: u64,
    #[serde(default)]
    entries: Vec<PasswordEntry>,
    #[serde(default)]
    autofill_profiles: Vec<AutofillProfile>,
    #[serde(default)]
    never_save_domains: Vec<String>,
}

fn default_version() -> u32 {
    1
}

fn default_next_id() -> u64 {
    1
}

impl Default for PasswordsFile {
    fn default() -> Self {
        Self {
            version: 1,
            next_password_id: 1,
            next_profile_id: 1,
            entries: Vec::new(),
            autofill_profiles: Vec::new(),
            never_save_domains: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CsvImportStats {
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Copy)]
struct SecretMetrics {
    hash: [u8; 32],
    len: usize,
    strength: PasswordStrength,
}

#[derive(Debug, Clone, Default)]
pub struct PasswordStore {
    next_password_id: u64,
    next_profile_id: u64,
    /// Keyed by ciphertext so an edited password never hits a stale entry; avoids one DPAPI
    /// call per saved password on every UI push.
    metrics_cache: RefCell<HashMap<String, SecretMetrics>>,
    pub entries: Vec<PasswordEntry>,
    pub autofill_profiles: Vec<AutofillProfile>,
    pub never_save_domains: Vec<String>,
}

impl PasswordStore {
    pub fn load_or_default(path: &Path) -> Self {
        let file = fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<PasswordsFile>(&raw).ok())
            .unwrap_or_default();

        let mut store = Self {
            next_password_id: file.next_password_id.max(1),
            next_profile_id: file.next_profile_id.max(1),
            metrics_cache: RefCell::default(),
            entries: file.entries,
            autofill_profiles: file.autofill_profiles,
            never_save_domains: file.never_save_domains,
        };
        store.normalize();
        store
    }

    fn normalize(&mut self) {
        let mut max_pw = self.next_password_id.max(1);
        for e in &mut self.entries {
            max_pw = max_pw.max(e.id + 1);
            if e.source.trim().is_empty() {
                e.source = default_source();
            }
            if e.title.trim().is_empty() {
                e.title = extract_domain(&e.origin);
            }
        }
        self.next_password_id = max_pw;

        let mut max_prof = self.next_profile_id.max(1);
        for p in &mut self.autofill_profiles {
            max_prof = max_prof.max(p.id + 1);
            if p.label.trim().is_empty() {
                p.label = if !p.full_name.trim().is_empty() {
                    p.full_name.trim().to_string()
                } else if !p.email.trim().is_empty() {
                    p.email.trim().to_string()
                } else {
                    "Profil".to_string()
                };
            }
        }
        self.next_profile_id = max_prof;

        let mut seen = HashSet::new();
        let mut cleaned_domains = Vec::new();
        for d in &self.never_save_domains {
            if let Some(norm) = normalize_never_save_domain(d) {
                if seen.insert(norm.clone()) {
                    cleaned_domains.push(norm);
                }
            }
        }
        cleaned_domains.sort();
        cleaned_domains.truncate(MAX_NEVER_SAVE_DOMAINS);
        self.never_save_domains = cleaned_domains;
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let file = PasswordsFile {
            version: 1,
            next_password_id: self.next_password_id,
            next_profile_id: self.next_profile_id,
            entries: self.entries.clone(),
            autofill_profiles: self.autofill_profiles.clone(),
            never_save_domains: self.never_save_domains.clone(),
        };
        atomic_write_json(path, &file)
    }

    fn alloc_password_id(&mut self) -> u64 {
        let id = self.next_password_id.max(1);
        self.next_password_id = id + 1;
        id
    }

    fn alloc_profile_id(&mut self) -> u64 {
        let id = self.next_profile_id.max(1);
        self.next_profile_id = id + 1;
        id
    }

    pub fn add_or_update_entry(
        &mut self,
        raw_url: &str,
        title: &str,
        username: &str,
        password: &str,
        notes: &str,
        source: &str,
    ) -> Result<(u64, bool), String> {
        let (url, origin, domain) = normalize_credential_url(raw_url)
            .ok_or_else(|| "URL ou nom de domaine invalide.".to_string())?;
        let user_clean = username.trim().to_string();
        if password.is_empty() {
            return Err("Le mot de passe ne peut pas être vide.".to_string());
        }
        let title_clean = if title.trim().is_empty() {
            domain.clone()
        } else {
            title.trim().chars().take(120).collect()
        };
        let notes_clean: String = notes.trim().chars().take(2000).collect();
        let password_enc = encrypt_secret(password)?;
        let now = now_ms();

        // Update existing entry if same (origin, username)
        if let Some(existing) = self.entries.iter_mut().find(|e| {
            e.origin.eq_ignore_ascii_case(&origin)
                && e.username.eq_ignore_ascii_case(&user_clean)
        }) {
            existing.url = url;
            existing.title = title_clean;
            existing.username = user_clean;
            existing.password_enc = password_enc;
            if !notes_clean.is_empty() || source == "chromanion" {
                existing.notes = notes_clean;
            }
            existing.updated_at_ms = now;
            if !source.trim().is_empty() {
                existing.source = source.trim().to_string();
            }
            return Ok((existing.id, true));
        }

        if self.entries.len() >= MAX_VAULT_ENTRIES {
            return Err("Le coffre de mots de passe a atteint sa limite maximale.".to_string());
        }

        let id = self.alloc_password_id();
        self.entries.push(PasswordEntry {
            id,
            origin,
            url,
            title: title_clean,
            username: user_clean,
            password_enc,
            notes: notes_clean,
            created_at_ms: now,
            updated_at_ms: now,
            last_used_ms: None,
            source: if source.trim().is_empty() {
                default_source()
            } else {
                source.trim().to_string()
            },
        });
        Ok((id, false))
    }

    pub fn update_entry(
        &mut self,
        id: u64,
        raw_url: &str,
        title: &str,
        username: &str,
        new_password: Option<&str>,
        notes: &str,
    ) -> Result<bool, String> {
        let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) else {
            return Ok(false);
        };
        let (url, origin, domain) = normalize_credential_url(raw_url)
            .ok_or_else(|| "URL ou nom de domaine invalide.".to_string())?;
        entry.url = url;
        entry.origin = origin;
        entry.title = if title.trim().is_empty() {
            domain
        } else {
            title.trim().chars().take(120).collect()
        };
        entry.username = username.trim().to_string();
        entry.notes = notes.trim().chars().take(2000).collect();
        if let Some(pw) = new_password {
            if !pw.is_empty() {
                entry.password_enc = encrypt_secret(pw)?;
            }
        }
        entry.updated_at_ms = now_ms();
        Ok(true)
    }

    pub fn delete_entry(&mut self, id: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before
    }

    pub fn reveal_entry_password(&self, id: u64) -> Result<String, String> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| "Identifiant introuvable.".to_string())?;
        decrypt_secret(&entry.password_enc)
    }

    pub fn mark_entry_used(&mut self, id: u64) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.last_used_ms = Some(now_ms());
            true
        } else {
            false
        }
    }

    pub fn find_exact_entry(&self, origin: &str, username: &str) -> Option<&PasswordEntry> {
        self.entries.iter().find(|e| {
            e.origin.eq_ignore_ascii_case(origin) && e.username.eq_ignore_ascii_case(username)
        })
    }

    /// Checks whether a newly submitted `(url, username, password)` is already stored
    /// identically, or whether it should trigger a save/update prompt.
    pub fn classify_submission(
        &self,
        raw_url: &str,
        username: &str,
        password: &str,
    ) -> SubmissionStatus {
        let Some((_, origin, domain)) = normalize_credential_url(raw_url) else {
            return SubmissionStatus::Ignore;
        };
        if password.is_empty() || self.is_domain_never_saved(&domain) {
            return SubmissionStatus::Ignore;
        }
        let user_clean = username.trim();
        if let Some(existing) = self.find_exact_entry(&origin, user_clean) {
            if let Ok(existing_pw) = decrypt_secret(&existing.password_enc) {
                if existing_pw == password {
                    return SubmissionStatus::AlreadyMatches(existing.id);
                }
            }
            return SubmissionStatus::OfferUpdate {
                existing_id: existing.id,
                origin,
                domain,
            };
        }
        SubmissionStatus::OfferSave { origin, domain }
    }

    pub fn matching_entries_for_url(&self, raw_url: &str) -> Vec<UiPasswordMatch> {
        let Some((_, target_origin, target_domain)) = normalize_credential_url(raw_url) else {
            return Vec::new();
        };
        let mut out: Vec<(u8, UiPasswordMatch)> = Vec::new();
        for e in &self.entries {
            let e_domain = extract_domain(&e.origin);
            let rank = if e.origin.eq_ignore_ascii_case(&target_origin) {
                0
            } else if e_domain.eq_ignore_ascii_case(&target_domain) {
                1
            } else if domains_match_related(&target_domain, &e_domain) {
                2
            } else {
                continue;
            };
            out.push((
                rank,
                UiPasswordMatch {
                    id: e.id,
                    title: e.title.clone(),
                    domain: e_domain,
                    username: e.username.clone(),
                    source: e.source.clone(),
                },
            ));
        }
        out.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.username.to_lowercase().cmp(&b.1.username.to_lowercase()))
        });
        out.into_iter().map(|(_, m)| m).collect()
    }

    /// Decryption failures are not cached, so they are retried on the next call.
    fn secret_metrics(&self, password_enc: &str) -> Option<SecretMetrics> {
        if let Some(m) = self.metrics_cache.borrow().get(password_enc) {
            return Some(*m);
        }
        let pw = decrypt_secret(password_enc).ok()?;
        let m = SecretMetrics {
            hash: sha256_bytes(pw.as_bytes()),
            len: pw.chars().count(),
            strength: evaluate_password_strength(&pw),
        };
        self.metrics_cache
            .borrow_mut()
            .insert(password_enc.to_string(), m);
        Some(m)
    }

    /// Produces safe UI summaries with strength and reuse metrics,
    /// keeping plaintext passwords strictly inside Rust memory.
    pub fn ui_summaries(&self) -> Vec<UiPasswordSummary> {
        let mut metrics: Vec<Option<SecretMetrics>> = Vec::with_capacity(self.entries.len());
        let mut hash_counts: HashMap<[u8; 32], usize> = HashMap::new();

        for e in &self.entries {
            let m = self.secret_metrics(&e.password_enc);
            if let Some(m) = m.filter(|m| m.len > 0) {
                *hash_counts.entry(m.hash).or_insert(0) += 1;
            }
            metrics.push(m);
        }
        let mut cache = self.metrics_cache.borrow_mut();
        if cache.len() > self.entries.len() {
            let live: HashSet<&str> = self.entries.iter().map(|e| e.password_enc.as_str()).collect();
            cache.retain(|enc, _| live.contains(enc.as_str()));
        }
        drop(cache);

        let mut list: Vec<UiPasswordSummary> = self
            .entries
            .iter()
            .enumerate()
            .map(|(idx, e)| {
                let (password_len, strength) = metrics[idx]
                    .map(|m| (m.len, m.strength))
                    .unwrap_or((0, PasswordStrength::Fair));
                let is_reused = metrics[idx]
                    .and_then(|m| hash_counts.get(&m.hash).copied())
                    .map(|c| c > 1)
                    .unwrap_or(false);
                UiPasswordSummary {
                    id: e.id,
                    origin: e.origin.clone(),
                    domain: extract_domain(&e.origin),
                    url: e.url.clone(),
                    title: e.title.clone(),
                    username: e.username.clone(),
                    notes: e.notes.clone(),
                    password_len,
                    strength,
                    is_reused,
                    created_at_ms: e.created_at_ms,
                    updated_at_ms: e.updated_at_ms,
                    last_used_ms: e.last_used_ms,
                    source: e.source.clone(),
                }
            })
            .collect();

        list.sort_by(|a, b| {
            a.domain
                .to_lowercase()
                .cmp(&b.domain.to_lowercase())
                .then_with(|| a.username.to_lowercase().cmp(&b.username.to_lowercase()))
        });
        list
    }

    pub fn has_origin_username(&self, origin: &str, username: &str) -> bool {
        self.entries.iter().any(|e| {
            e.origin.eq_ignore_ascii_case(origin) && e.username.eq_ignore_ascii_case(username)
        })
    }

    // ---- Never-save domains ----

    pub fn is_domain_never_saved(&self, domain: &str) -> bool {
        let Some(norm) = normalize_never_save_domain(domain) else {
            return false;
        };
        self.never_save_domains.iter().any(|d| {
            norm == *d
                || (norm.len() > d.len()
                    && norm.ends_with(d)
                    && norm.as_bytes()[norm.len() - d.len() - 1] == b'.')
        })
    }

    pub fn add_never_save_domain(&mut self, raw: &str) -> Option<String> {
        let norm = normalize_never_save_domain(raw)?;
        if self.never_save_domains.iter().any(|d| d == &norm) {
            return Some(norm);
        }
        if self.never_save_domains.len() >= MAX_NEVER_SAVE_DOMAINS {
            return None;
        }
        self.never_save_domains.push(norm.clone());
        self.never_save_domains.sort();
        Some(norm)
    }

    pub fn remove_never_save_domain(&mut self, raw: &str) -> bool {
        let key = normalize_never_save_domain(raw).unwrap_or_else(|| raw.trim().to_ascii_lowercase());
        let before = self.never_save_domains.len();
        self.never_save_domains
            .retain(|d| !d.eq_ignore_ascii_case(&key));
        self.never_save_domains.len() != before
    }

    // ---- Autofill profiles ----

    #[allow(clippy::too_many_arguments)]
    pub fn add_autofill_profile(
        &mut self,
        label: String,
        full_name: String,
        email: String,
        phone: String,
        organization: String,
        street: String,
        city: String,
        postal_code: String,
        country: String,
    ) -> Result<u64, String> {
        if self.autofill_profiles.len() >= MAX_AUTOFILL_PROFILES {
            return Err("Limite maximale de profils de saisie automatique atteinte.".to_string());
        }
        let label_clean = clean_profile_label(&label, &full_name, &email);
        if full_name.trim().is_empty()
            && email.trim().is_empty()
            && phone.trim().is_empty()
            && street.trim().is_empty()
        {
            return Err("Renseignez au moins un champ (nom, e-mail, téléphone ou adresse).".to_string());
        }
        let now = now_ms();
        let id = self.alloc_profile_id();
        self.autofill_profiles.push(AutofillProfile {
            id,
            label: label_clean,
            full_name: full_name.trim().chars().take(120).collect(),
            email: email.trim().chars().take(160).collect(),
            phone: phone.trim().chars().take(60).collect(),
            organization: organization.trim().chars().take(120).collect(),
            street: street.trim().chars().take(240).collect(),
            city: city.trim().chars().take(100).collect(),
            postal_code: postal_code.trim().chars().take(32).collect(),
            country: country.trim().chars().take(80).collect(),
            created_at_ms: now,
            updated_at_ms: now,
        });
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_autofill_profile(
        &mut self,
        id: u64,
        label: String,
        full_name: String,
        email: String,
        phone: String,
        organization: String,
        street: String,
        city: String,
        postal_code: String,
        country: String,
    ) -> Result<bool, String> {
        let Some(p) = self.autofill_profiles.iter_mut().find(|p| p.id == id) else {
            return Ok(false);
        };
        if full_name.trim().is_empty()
            && email.trim().is_empty()
            && phone.trim().is_empty()
            && street.trim().is_empty()
        {
            return Err("Renseignez au moins un champ (nom, e-mail, téléphone ou adresse).".to_string());
        }
        p.label = clean_profile_label(&label, &full_name, &email);
        p.full_name = full_name.trim().chars().take(120).collect();
        p.email = email.trim().chars().take(160).collect();
        p.phone = phone.trim().chars().take(60).collect();
        p.organization = organization.trim().chars().take(120).collect();
        p.street = street.trim().chars().take(240).collect();
        p.city = city.trim().chars().take(100).collect();
        p.postal_code = postal_code.trim().chars().take(32).collect();
        p.country = country.trim().chars().take(80).collect();
        p.updated_at_ms = now_ms();
        Ok(true)
    }

    pub fn delete_autofill_profile(&mut self, id: u64) -> bool {
        let before = self.autofill_profiles.len();
        self.autofill_profiles.retain(|p| p.id != id);
        self.autofill_profiles.len() != before
    }

    // ---- CSV export & import ----

    /// Exports vault credentials (and optionally WebView2 native logins) into standard
    /// Chrome / Edge / Bitwarden compatible CSV (`name,url,username,password,note`).
    pub fn export_csv(&self, extra_webview2: &[WebView2LoginRecord]) -> Result<(String, usize), String> {
        let mut out = String::from("name,url,username,password,note\r\n");
        let mut seen: HashSet<(String, String)> = HashSet::new();
        let mut count = 0usize;

        for e in &self.entries {
            let Ok(pw) = decrypt_secret(&e.password_enc) else {
                continue;
            };
            seen.insert((e.origin.to_ascii_lowercase(), e.username.to_ascii_lowercase()));
            push_csv_row(&mut out, &[&e.title, &e.url, &e.username, &pw, &e.notes]);
            count += 1;
        }

        for w in extra_webview2 {
            let Some(pw) = w.password.as_deref().filter(|p| !p.is_empty()) else {
                continue;
            };
            let key = (w.origin.to_ascii_lowercase(), w.username.to_ascii_lowercase());
            if !seen.insert(key) {
                continue;
            }
            push_csv_row(&mut out, &[&w.domain, &w.url, &w.username, pw, ""]);
            count += 1;
        }

        Ok((out, count))
    }

    /// Imports credentials from standard Chrome, Edge, Bitwarden, Firefox or 1Password CSV.
    pub fn import_csv(&mut self, raw_csv: &str) -> Result<CsvImportStats, String> {
        let cleaned = raw_csv.strip_prefix('\u{feff}').unwrap_or(raw_csv);
        let rows = parse_csv_rows(cleaned);
        if rows.len() < 2 {
            return Err("Fichier CSV vide ou sans ligne de données.".to_string());
        }

        let headers: Vec<String> = rows[0]
            .iter()
            .map(|h| h.trim().to_ascii_lowercase())
            .collect();

        let col_url = find_csv_col(&headers, &["url", "login_uri", "website", "origin", "hostname"]);
        let col_user = find_csv_col(&headers, &["username", "login_username", "user", "login", "email"]);
        let col_pass = find_csv_col(&headers, &["password", "login_password", "pass"]);
        let col_name = find_csv_col(&headers, &["name", "title", "site"]);
        let col_note = find_csv_col(&headers, &["note", "notes", "extra", "comment"]);
        let col_type = find_csv_col(&headers, &["type"]);

        let (Some(i_url), Some(i_pass)) = (col_url, col_pass) else {
            return Err(
                "Colonnes CSV non reconnues (attendu : url, username, password — format Chrome/Edge/Bitwarden)."
                    .to_string(),
            );
        };

        let mut stats = CsvImportStats::default();
        for row in rows.iter().skip(1) {
            if row.iter().all(|c| c.trim().is_empty()) {
                continue;
            }
            // In Bitwarden CSV exports, skip non-login item types (e.g. "note", "card", "identity")
            if let Some(ti) = col_type {
                if let Some(t) = row.get(ti).map(|s| s.trim().to_ascii_lowercase()) {
                    if !t.is_empty() && t != "login" {
                        stats.skipped += 1;
                        continue;
                    }
                }
            }

            let raw_url = row.get(i_url).map(|s| s.as_str()).unwrap_or("");
            let password = row.get(i_pass).map(|s| s.as_str()).unwrap_or("");
            let username = col_user
                .and_then(|i| row.get(i))
                .map(|s| s.as_str())
                .unwrap_or("");
            let title = col_name
                .and_then(|i| row.get(i))
                .map(|s| s.as_str())
                .unwrap_or("");
            let note = col_note
                .and_then(|i| row.get(i))
                .map(|s| s.as_str())
                .unwrap_or("");

            // Bitwarden may put multiple URIs separated by newline; take the first valid one
            let first_url = raw_url
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("");

            if first_url.is_empty() || password.is_empty() {
                stats.skipped += 1;
                continue;
            }

            match self.add_or_update_entry(first_url, title, username, password, note, "imported") {
                Ok((_, true)) => stats.updated += 1,
                Ok((_, false)) => stats.added += 1,
                Err(_) => stats.skipped += 1,
            }
        }

        Ok(stats)
    }

    pub fn import_webview2_records(
        &mut self,
        records: &[WebView2LoginRecord],
        only_key: Option<&str>,
    ) -> CsvImportStats {
        let mut stats = CsvImportStats::default();
        for rec in records {
            if let Some(k) = only_key {
                if rec.key != k {
                    continue;
                }
            }
            let Some(pw) = rec.password.as_deref().filter(|p| !p.is_empty()) else {
                stats.skipped += 1;
                continue;
            };
            match self.add_or_update_entry(
                &rec.url,
                &rec.domain,
                &rec.username,
                pw,
                "",
                "webview2",
            ) {
                Ok((_, true)) => stats.updated += 1,
                Ok((_, false)) => stats.added += 1,
                Err(_) => stats.skipped += 1,
            }
        }
        stats
    }

    pub fn merge_imported_passwords(
        &mut self,
        items: &[crate::importer::ImportedPassword],
        never_domains: &[String],
        source_label: &str,
    ) -> CsvImportStats {
        let mut stats = CsvImportStats::default();
        let src = if source_label.trim().is_empty() {
            "imported".to_string()
        } else {
            format!("import:{}", source_label.trim())
        };
        for item in items {
            if item.password.is_empty() {
                stats.skipped += 1;
                continue;
            }
            match self.add_or_update_entry(
                &item.url,
                &item.title,
                &item.username,
                &item.password,
                &item.notes,
                &src,
            ) {
                Ok((id, updated)) => {
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                        if item.created_at_ms > 0 && !updated {
                            entry.created_at_ms = item.created_at_ms;
                        }
                        if item.last_used_ms.is_some() && entry.last_used_ms.is_none() {
                            entry.last_used_ms = item.last_used_ms;
                        }
                    }
                    if updated {
                        stats.updated += 1;
                    } else {
                        stats.added += 1;
                    }
                }
                Err(_) => stats.skipped += 1,
            }
        }
        for dom in never_domains {
            let _ = self.add_never_save_domain(dom);
        }
        stats
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmissionStatus {
    Ignore,
    AlreadyMatches(u64),
    OfferSave {
        origin: String,
        domain: String,
    },
    OfferUpdate {
        existing_id: u64,
        origin: String,
        domain: String,
    },
}

// =============================================================================
// WEBVIEW2 NATIVE LOGIN DATA SCANNER
// =============================================================================

/// Scans WebView2's own `Login Data` SQLite database inside `data_dir/User Data`
/// using a non-blocking temporary file snapshot and Windows DPAPI + AES-256-GCM decryption.
pub fn scan_webview2_logins(data_dir: &Path) -> WebView2ScanResult {
    let user_data = data_dir.join("User Data");
    let candidates = [
        (
            user_data.join("EBWebView").join("Default").join("Login Data"),
            user_data.join("EBWebView").join("Local State"),
        ),
        (
            user_data.join("Default").join("Login Data"),
            user_data.join("Local State"),
        ),
    ];

    for (db_path, local_state_path) in candidates {
        if db_path.is_file() {
            return read_chromium_login_data(&db_path, &local_state_path);
        }
    }
    WebView2ScanResult::default()
}

pub fn summarize_webview2_logins(
    records: &[WebView2LoginRecord],
    vault: &PasswordStore,
) -> Vec<UiWebView2PasswordSummary> {
    records
        .iter()
        .map(|r| UiWebView2PasswordSummary {
            key: r.key.clone(),
            origin: r.origin.clone(),
            domain: r.domain.clone(),
            url: r.url.clone(),
            username: r.username.clone(),
            created_at_ms: r.created_at_ms,
            last_used_ms: r.last_used_ms,
            readable: r.password.is_some(),
            already_in_vault: vault.has_origin_username(&r.origin, &r.username),
        })
        .collect()
}

fn read_chromium_login_data(db_path: &Path, local_state_path: &Path) -> WebView2ScanResult {
    let mut out = WebView2ScanResult {
        db_found: true,
        ..Default::default()
    };

    let Ok(snap) = TempSqliteSnapshot::copy_from(db_path) else {
        return out;
    };
    let Ok(conn) = Connection::open_with_flags(&snap.path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return out;
    };

    let aes_key = load_local_state_aes_key(local_state_path).ok();

    let query = "SELECT origin_url, action_url, username_value, password_value, date_created, date_last_used, blacklisted_by_user FROM logins ORDER BY date_last_used DESC, date_created DESC";
    let Ok(mut stmt) = conn.prepare(query) else {
        return out;
    };

    let rows = match stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0).unwrap_or_default(),
            row.get::<_, String>(1).unwrap_or_default(),
            row.get::<_, String>(2).unwrap_or_default(),
            row.get::<_, Vec<u8>>(3).unwrap_or_default(),
            row.get::<_, i64>(4).unwrap_or(0),
            row.get::<_, i64>(5).unwrap_or(0),
            row.get::<_, i64>(6).unwrap_or(0),
        ))
    }) {
        Ok(r) => r,
        Err(_) => return out,
    };

    let mut seen_keys = HashSet::new();
    let mut never_seen = HashSet::new();

    for item in rows.flatten() {
        let (origin_url, action_url, username, encrypted_blob, date_created, date_last_used, blacklisted) =
            item;
        let raw_url = if !origin_url.trim().is_empty() {
            origin_url.trim()
        } else {
            action_url.trim()
        };
        let Some((url, origin, domain)) = normalize_credential_url(raw_url) else {
            continue;
        };

        if blacklisted != 0 {
            if never_seen.insert(domain.clone()) {
                out.never_save_domains.push(domain);
            }
            continue;
        }

        let user_clean = username.trim().to_string();
        let dedup_key = format!("{}|{}", origin.to_ascii_lowercase(), user_clean.to_ascii_lowercase());
        if !seen_keys.insert(dedup_key.clone()) {
            continue;
        }

        let decrypted = decrypt_chromium_password(&encrypted_blob, aes_key.as_deref());
        let created_at_ms = webkit_us_to_unix_ms(date_created);
        let last_used_ms = if date_last_used > 0 {
            Some(webkit_us_to_unix_ms(date_last_used))
        } else {
            None
        };

        out.logins.push(WebView2LoginRecord {
            key: dedup_key,
            origin,
            domain,
            url,
            username: user_clean,
            password: decrypted,
            created_at_ms,
            last_used_ms,
        });
    }

    out.never_save_domains.sort();
    out
}

fn load_local_state_aes_key(local_state_path: &Path) -> Result<Vec<u8>, String> {
    let raw = fs::read_to_string(local_state_path)
        .map_err(|e| format!("Local State illisible ({e})"))?;
    let json: Value =
        serde_json::from_str(&raw).map_err(|e| format!("Local State JSON invalide ({e})"))?;
    let b64 = json
        .get("os_crypt")
        .and_then(|o| o.get("encrypted_key"))
        .and_then(Value::as_str)
        .ok_or_else(|| "os_crypt.encrypted_key absent".to_string())?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("base64 encrypted_key invalide ({e})"))?;
    let dpapi_blob = decoded
        .strip_prefix(b"DPAPI")
        .ok_or_else(|| "préfixe DPAPI manquant".to_string())?;
    crypto::dpapi_unprotect(dpapi_blob)
}

fn decrypt_chromium_password(blob: &[u8], aes_key: Option<&[u8]>) -> Option<String> {
    if blob.is_empty() {
        return None;
    }
    if (blob.starts_with(b"v10") || blob.starts_with(b"v11")) && blob.len() >= 3 + 12 + 16 {
        let key = aes_key?;
        let nonce = &blob[3..15];
        let payload = &blob[15..];
        let ct_len = payload.len().checked_sub(16)?;
        let ciphertext = &payload[..ct_len];
        let tag = &payload[ct_len..];
        let plain = crypto::aes_gcm_decrypt(key, nonce, ciphertext, tag).ok()?;
        let text = String::from_utf8(plain).ok()?;
        if text.is_empty() {
            return None;
        }
        return Some(text);
    }
    if blob.starts_with(b"v20") {
        // App-Bound encrypted credential cannot be decrypted outside the owning Chromium process.
        return None;
    }
    let plain = crypto::dpapi_unprotect(blob).ok()?;
    let text = String::from_utf8(plain).ok()?;
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

struct TempSqliteSnapshot {
    path: PathBuf,
}

impl TempSqliteSnapshot {
    fn copy_from(src: &Path) -> std::io::Result<Self> {
        let n = WV2_SNAPSHOT_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = std::env::temp_dir().join(format!(
            "chromanion-wv2-logins-{}-{n}.sqlite",
            std::process::id()
        ));
        fs::copy(src, &tmp)?;
        // Copy optional WAL/SHM siblings if present so recent uncommitted rows are visible
        let wal = PathBuf::from(format!("{}-wal", src.display()));
        if wal.is_file() {
            let _ = fs::copy(&wal, PathBuf::from(format!("{}-wal", tmp.display())));
        }
        let shm = PathBuf::from(format!("{}-shm", src.display()));
        if shm.is_file() {
            let _ = fs::copy(&shm, PathBuf::from(format!("{}-shm", tmp.display())));
        }
        Ok(Self { path: tmp })
    }
}

impl Drop for TempSqliteSnapshot {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(format!("{}-wal", self.path.display()));
        let _ = fs::remove_file(format!("{}-shm", self.path.display()));
    }
}

// =============================================================================
// PASSWORD STRENGTH, GENERATION, URL & CSV HELPERS
// =============================================================================

pub fn evaluate_password_strength(password: &str) -> PasswordStrength {
    let len = password.chars().count();
    if len < 8 {
        return PasswordStrength::Weak;
    }
    let lower_pw = password.to_ascii_lowercase();
    const COMMON: &[&str] = &[
        "password",
        "12345678",
        "123456789",
        "1234567890",
        "qwerty123",
        "azerty123",
        "admin123",
        "letmein1",
        "welcome1",
        "iloveyou",
        "motdepasse",
        "changeme",
    ];
    if COMMON.contains(&lower_pw.as_str()) {
        return PasswordStrength::Weak;
    }

    let has_lower = password.chars().any(|c| c.is_ascii_lowercase());
    let has_upper = password.chars().any(|c| c.is_ascii_uppercase());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    let has_symbol = password.chars().any(|c| !c.is_ascii_alphanumeric());
    let classes = (has_lower as u8) + (has_upper as u8) + (has_digit as u8) + (has_symbol as u8);

    if (len >= 12 && classes >= 3) || (len >= 16 && classes >= 2) {
        PasswordStrength::Strong
    } else if len >= 10 && classes >= 2 {
        PasswordStrength::Fair
    } else if len >= 8 && classes >= 3 {
        PasswordStrength::Fair
    } else {
        PasswordStrength::Weak
    }
}

/// Generates a cryptographically strong random password using Windows CNG CSPRNG.
pub fn generate_password(
    length: usize,
    uppercase: bool,
    lowercase: bool,
    digits: bool,
    symbols: bool,
) -> String {
    let len = length.clamp(8, 64);
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const DIGITS: &[u8] = b"23456789";
    const SYMBOLS: &[u8] = b"!@#$%^&*()-_=+[]{}";

    let mut sets: Vec<&[u8]> = Vec::new();
    if uppercase {
        sets.push(UPPER);
    }
    if lowercase {
        sets.push(LOWER);
    }
    if digits {
        sets.push(DIGITS);
    }
    if symbols {
        sets.push(SYMBOLS);
    }
    if sets.is_empty() {
        sets.push(LOWER);
        sets.push(UPPER);
        sets.push(DIGITS);
    }

    let mut pool: Vec<u8> = Vec::new();
    for s in &sets {
        pool.extend_from_slice(s);
    }

    let mut rand_bytes = vec![0u8; len * 4 + 32];
    crypto::fill_random_bytes(&mut rand_bytes);
    let mut cursor = 0usize;
    let mut next_u32 = || -> u32 {
        if cursor + 4 > rand_bytes.len() {
            crypto::fill_random_bytes(&mut rand_bytes);
            cursor = 0;
        }
        let v = u32::from_le_bytes([
            rand_bytes[cursor],
            rand_bytes[cursor + 1],
            rand_bytes[cursor + 2],
            rand_bytes[cursor + 3],
        ]);
        cursor += 4;
        v
    };

    let mut chars: Vec<u8> = Vec::with_capacity(len);
    for set in &sets {
        if chars.len() < len {
            let idx = (next_u32() as usize) % set.len();
            chars.push(set[idx]);
        }
    }
    while chars.len() < len {
        let idx = (next_u32() as usize) % pool.len();
        chars.push(pool[idx]);
    }

    // Fisher-Yates shuffle
    for i in (1..chars.len()).rev() {
        let j = (next_u32() as usize) % (i + 1);
        chars.swap(i, j);
    }

    String::from_utf8(chars).unwrap_or_default()
}

/// Normalizes a site URL or bare domain into `(full_url, origin, host_domain)`.
pub fn normalize_credential_url(raw: &str) -> Option<(String, String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
        || lower.starts_with("chromanion://")
        || lower.starts_with("about:")
        || lower.starts_with("chrome-extension://")
    {
        return None;
    }

    let full_url = if lower.starts_with("https://") || lower.starts_with("http://") {
        trimmed.to_string()
    } else if !trimmed.chars().any(char::is_whitespace) && (trimmed.contains('.') || lower.starts_with("localhost")) {
        if lower.starts_with("localhost") || lower.starts_with("127.0.0.1") {
            format!("http://{trimmed}")
        } else {
            format!("https://{trimmed}")
        }
    } else {
        return None;
    };

    let (scheme, rest) = if let Some(r) = full_url.strip_prefix("https://").or_else(|| {
        if full_url.to_ascii_lowercase().starts_with("https://") {
            Some(&full_url[8..])
        } else {
            None
        }
    }) {
        ("https", r)
    } else if let Some(r) = full_url.strip_prefix("http://").or_else(|| {
        if full_url.to_ascii_lowercase().starts_with("http://") {
            Some(&full_url[7..])
        } else {
            None
        }
    }) {
        ("http", r)
    } else {
        return None;
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if host_port.is_empty() {
        return None;
    }
    let host_port_lower = host_port.to_ascii_lowercase();
    let host = if host_port_lower.starts_with('[') {
        host_port_lower
            .find(']')
            .map(|i| &host_port_lower[..=i])
            .unwrap_or(&host_port_lower)
            .to_string()
    } else {
        host_port_lower
            .split(':')
            .next()
            .unwrap_or(&host_port_lower)
            .to_string()
    };

    let host_clean = host.trim_matches('.').to_string();
    if host_clean.is_empty() {
        return None;
    }

    // Omit default ports (:443 for https, :80 for http) from origin
    let normalized_authority = match (scheme, host_port_lower.rsplit_once(':')) {
        ("https", Some((h, "443"))) if !h.starts_with('[') || h.ends_with(']') => h.to_string(),
        ("http", Some((h, "80"))) if !h.starts_with('[') || h.ends_with(']') => h.to_string(),
        _ => host_port_lower,
    };

    let origin = format!("{scheme}://{normalized_authority}");
    Some((full_url, origin, host_clean))
}

pub fn extract_domain(url_or_origin: &str) -> String {
    normalize_credential_url(url_or_origin)
        .map(|(_, _, d)| d)
        .unwrap_or_else(|| url_or_origin.trim().to_ascii_lowercase())
}

pub fn normalize_never_save_domain(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
    {
        s = rest.to_string();
    }
    if let Some(idx) = s.find(['/', '?', '#']) {
        s.truncate(idx);
    }
    if let Some(at) = s.rfind('@') {
        s = s[at + 1..].to_string();
    }
    if !s.starts_with('[') {
        if let Some((host, port)) = s.rsplit_once(':') {
            if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) {
                s = host.to_string();
            }
        }
    }
    let cleaned = s.trim_matches('.').to_string();
    if cleaned.is_empty() || cleaned.len() > 253 {
        return None;
    }
    if cleaned != "localhost" && !cleaned.contains('.') {
        return None;
    }
    Some(cleaned)
}

/// Safe subdomain relationship check (e.g. `login.github.com` <-> `github.com`).
fn domains_match_related(a: &str, b: &str) -> bool {
    let a = a.trim_matches('.').to_ascii_lowercase();
    let b = b.trim_matches('.').to_ascii_lowercase();
    if a == b {
        return true;
    }
    let Some(base_a) = registrable_base(&a) else {
        return false;
    };
    let Some(base_b) = registrable_base(&b) else {
        return false;
    };
    base_a == base_b
}

fn registrable_base(host: &str) -> Option<String> {
    if host == "localhost"
        || host.starts_with('[')
        || host.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        return Some(host.to_string());
    }
    let parts: Vec<&str> = host.split('.').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    // Handle common two-part public suffixes like .co.uk, .com.au, .co.jp, .gouv.fr
    let last2 = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
    let is_two_part_tld = matches!(
        last2.as_str(),
        "co.uk"
            | "org.uk"
            | "ac.uk"
            | "gov.uk"
            | "com.au"
            | "net.au"
            | "org.au"
            | "co.jp"
            | "ne.jp"
            | "or.jp"
            | "com.br"
            | "co.nz"
            | "co.in"
            | "gouv.fr"
            | "asso.fr"
    );
    if is_two_part_tld && parts.len() >= 3 {
        Some(format!(
            "{}.{}.{}",
            parts[parts.len() - 3],
            parts[parts.len() - 2],
            parts[parts.len() - 1]
        ))
    } else {
        Some(last2)
    }
}

fn clean_profile_label(label: &str, full_name: &str, email: &str) -> String {
    let trimmed = label.trim();
    if !trimmed.is_empty() {
        return trimmed.chars().take(80).collect();
    }
    if !full_name.trim().is_empty() {
        return full_name.trim().chars().take(80).collect();
    }
    if !email.trim().is_empty() {
        return email.trim().chars().take(80).collect();
    }
    "Profil personnel".to_string()
}

fn push_csv_row(out: &mut String, fields: &[&str]) {
    for (idx, field) in fields.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let needs_quote = field.contains(',')
            || field.contains('"')
            || field.contains('\n')
            || field.contains('\r');
        if needs_quote {
            out.push('"');
            for ch in field.chars() {
                if ch == '"' {
                    out.push('"');
                }
                out.push(ch);
            }
            out.push('"');
        } else {
            out.push_str(field);
        }
    }
    out.push_str("\r\n");
}

fn find_csv_col(headers: &[String], candidates: &[&str]) -> Option<usize> {
    for cand in candidates {
        if let Some(pos) = headers.iter().position(|h| h == cand) {
            return Some(pos);
        }
    }
    None
}

/// RFC 4180 compliant CSV parser (handles quoted commas, escaped `""`, CRLF/LF, multiline cells).
pub fn parse_csv_rows(input: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if field.is_empty() => {
                    in_quotes = true;
                }
                ',' => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                other => field.push(other),
            }
        }
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }

    rows
}

/// Detects whether an installed & enabled Chrome extension is a well-known external
/// password manager (Bitwarden, 1Password, KeePassXC, Proton Pass, Dashlane, LastPass, NordPass).
pub fn detect_external_password_manager_name<'a, I>(extensions: I) -> Option<String>
where
    I: IntoIterator<Item = (&'a str, &'a str, bool)>,
{
    const KNOWN_IDS: &[(&str, &str)] = &[
        ("nngceckbapebfimnlniiiahkandclblb", "Bitwarden"),
        ("aeblfdkhhhdcdjpifhhbdiojplfjncoa", "1Password"),
        ("oboonakemofpalcgghocfoadofidjkkk", "KeePassXC"),
        ("ghmbeldphafepmbegfdlkpapadhbakde", "Proton Pass"),
        ("fdjamakpfbbddfjaooikfcpapjohcfmg", "Dashlane"),
        ("hdokiejnpimakedhajhdlcegeplioahd", "LastPass"),
        ("fooolghllnmhmmndgjiamiiodkpenpbb", "NordPass"),
        ("pnlccmojcmeohlpggmfnbbiapkmbliob", "RoboForm"),
    ];
    for (key, name, enabled) in extensions {
        if !enabled {
            continue;
        }
        let kl = key.to_ascii_lowercase();
        for (known_id, label) in KNOWN_IDS {
            if kl == *known_id {
                return Some((*label).to_string());
            }
        }
        let nl = name.to_ascii_lowercase();
        if nl.contains("bitwarden") {
            return Some("Bitwarden".to_string());
        }
        if nl.contains("1password") {
            return Some("1Password".to_string());
        }
        if nl.contains("proton pass") {
            return Some("Proton Pass".to_string());
        }
        if nl.contains("keepass") {
            return Some("KeePass".to_string());
        }
        if nl.contains("dashlane") {
            return Some("Dashlane".to_string());
        }
        if nl.contains("lastpass") {
            return Some("LastPass".to_string());
        }
    }
    None
}

fn webkit_us_to_unix_ms(webkit_us: i64) -> u64 {
    if webkit_us <= WEBKIT_EPOCH_OFFSET_US {
        return 0;
    }
    ((webkit_us - WEBKIT_EPOCH_OFFSET_US) / 1000) as u64
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    if let Err(_) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path)?;
    }
    Ok(())
}

// =============================================================================
// WINDOWS DPAPI + CNG AES-256-GCM + SHA-256 + CSPRNG
// =============================================================================

pub fn encrypt_secret(plaintext: &str) -> Result<String, String> {
    if plaintext.is_empty() {
        return Ok(String::new());
    }
    #[cfg(target_os = "windows")]
    {
        let blob = crypto::dpapi_protect(plaintext.as_bytes())?;
        Ok(format!(
            "dpapi:{}",
            base64::engine::general_purpose::STANDARD.encode(blob)
        ))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(format!(
            "plain:{}",
            base64::engine::general_purpose::STANDARD.encode(plaintext.as_bytes())
        ))
    }
}

pub fn decrypt_secret(encoded: &str) -> Result<String, String> {
    if encoded.is_empty() {
        return Ok(String::new());
    }
    if let Some(b64) = encoded.strip_prefix("dpapi:") {
        let raw = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|e| format!("Décodage base64 impossible : {e}"))?;
        let plain = crypto::dpapi_unprotect(&raw)?;
        return String::from_utf8(plain).map_err(|e| format!("UTF-8 invalide : {e}"));
    }
    if let Some(b64) = encoded.strip_prefix("plain:") {
        let raw = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|e| format!("Décodage base64 impossible : {e}"))?;
        return String::from_utf8(raw).map_err(|e| format!("UTF-8 invalide : {e}"));
    }
    Err("Format de secret inconnu.".to_string())
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    crypto::sha256(data).unwrap_or_else(|_| {
        // Fallback FNV-like fold only if OS hash API somehow fails
        let mut out = [0u8; 32];
        let mut h: u64 = 0xcbf29ce484222325;
        for &b in data {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        out[..8].copy_from_slice(&h.to_le_bytes());
        out
    })
}

#[cfg(target_os = "windows")]
mod crypto {
    use std::ffi::c_void;
    use std::ptr;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        BCryptCloseAlgorithmProvider, BCryptDecrypt, BCryptDestroyKey, BCryptGenRandom,
        BCryptGenerateSymmetricKey, BCryptHash, BCryptOpenAlgorithmProvider, BCryptSetProperty,
        CryptProtectData, CryptUnprotectData, BCRYPT_AES_ALGORITHM, BCRYPT_ALG_HANDLE,
        BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
        BCRYPT_CHAINING_MODE, BCRYPT_CHAIN_MODE_GCM, BCRYPT_KEY_HANDLE, BCRYPT_SHA256_ALGORITHM,
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    pub fn dpapi_protect(data: &[u8]) -> Result<Vec<u8>, String> {
        if data.is_empty() {
            return Ok(Vec::new());
        }
        unsafe {
            let input = CRYPT_INTEGER_BLOB {
                cbData: data.len() as u32,
                pbData: data.as_ptr() as *mut u8,
            };
            let mut output = CRYPT_INTEGER_BLOB {
                cbData: 0,
                pbData: ptr::null_mut(),
            };
            let ok = CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            );
            if ok == 0 {
                return Err("CryptProtectData (DPAPI) a échoué".to_string());
            }
            let slice = if output.pbData.is_null() || output.cbData == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
            };
            if !output.pbData.is_null() {
                LocalFree(output.pbData as *mut c_void);
            }
            Ok(slice)
        }
    }

    pub fn dpapi_unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        if data.is_empty() {
            return Ok(Vec::new());
        }
        unsafe {
            let input = CRYPT_INTEGER_BLOB {
                cbData: data.len() as u32,
                pbData: data.as_ptr() as *mut u8,
            };
            let mut output = CRYPT_INTEGER_BLOB {
                cbData: 0,
                pbData: ptr::null_mut(),
            };
            let ok = CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            );
            if ok == 0 {
                return Err("CryptUnprotectData (DPAPI) a échoué".to_string());
            }
            let slice = if output.pbData.is_null() || output.cbData == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
            };
            if !output.pbData.is_null() {
                LocalFree(output.pbData as *mut c_void);
            }
            Ok(slice)
        }
    }

    pub fn aes_gcm_decrypt(
        key: &[u8],
        nonce: &[u8],
        ciphertext: &[u8],
        tag: &[u8],
    ) -> Result<Vec<u8>, String> {
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status =
                BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_AES_ALGORITHM, ptr::null(), 0);
            if status != 0 {
                return Err(format!("BCryptOpenAlgorithmProvider(AES) failed: {status:#x}"));
            }
            let gcm_mode_bytes = 16 * 2;
            let status = BCryptSetProperty(
                alg,
                BCRYPT_CHAINING_MODE,
                BCRYPT_CHAIN_MODE_GCM as *const u8,
                gcm_mode_bytes,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptSetProperty(GCM) failed: {status:#x}"));
            }

            let mut hkey: BCRYPT_KEY_HANDLE = ptr::null_mut();
            let status = BCryptGenerateSymmetricKey(
                alg,
                &mut hkey,
                ptr::null_mut(),
                0,
                key.as_ptr(),
                key.len() as u32,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptGenerateSymmetricKey failed: {status:#x}"));
            }

            let mut auth_info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
                cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
                dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
                pbNonce: nonce.as_ptr() as *mut u8,
                cbNonce: nonce.len() as u32,
                pbTag: tag.as_ptr() as *mut u8,
                cbTag: tag.len() as u32,
                ..Default::default()
            };

            let mut plaintext = vec![0u8; ciphertext.len()];
            let mut written: u32 = 0;
            let status = BCryptDecrypt(
                hkey,
                ciphertext.as_ptr(),
                ciphertext.len() as u32,
                (&mut auth_info as *mut BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO) as *const c_void,
                ptr::null_mut(),
                0,
                plaintext.as_mut_ptr(),
                plaintext.len() as u32,
                &mut written,
                0,
            );

            BCryptDestroyKey(hkey);
            BCryptCloseAlgorithmProvider(alg, 0);

            if status != 0 {
                return Err(format!("BCryptDecrypt(GCM) failed: {status:#x}"));
            }
            plaintext.truncate(written as usize);
            Ok(plaintext)
        }
    }

    pub fn sha256(data: &[u8]) -> Result<[u8; 32], String> {
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status =
                BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, ptr::null(), 0);
            if status != 0 {
                return Err(format!("BCryptOpenAlgorithmProvider(SHA256) failed: {status:#x}"));
            }
            let mut hash = [0u8; 32];
            let status = BCryptHash(
                alg,
                ptr::null_mut(),
                0,
                data.as_ptr() as *mut u8,
                data.len() as u32,
                hash.as_mut_ptr(),
                hash.len() as u32,
            );
            BCryptCloseAlgorithmProvider(alg, 0);
            if status != 0 {
                return Err(format!("BCryptHash(SHA256) failed: {status:#x}"));
            }
            Ok(hash)
        }
    }

    pub fn fill_random_bytes(buf: &mut [u8]) {
        unsafe {
            let _ = BCryptGenRandom(
                ptr::null_mut(),
                buf.as_mut_ptr(),
                buf.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod crypto {
    pub fn dpapi_unprotect(_data: &[u8]) -> Result<Vec<u8>, String> {
        Err("DPAPI disponible uniquement sur Windows".to_string())
    }

    pub fn aes_gcm_decrypt(
        _key: &[u8],
        _nonce: &[u8],
        _ciphertext: &[u8],
        _tag: &[u8],
    ) -> Result<Vec<u8>, String> {
        Err("CNG AES-GCM disponible uniquement sur Windows".to_string())
    }

    pub fn sha256(_data: &[u8]) -> Result<[u8; 32], String> {
        Err("CNG SHA256 disponible uniquement sur Windows".to_string())
    }

    pub fn fill_random_bytes(buf: &mut [u8]) {
        let mut seed = super::now_ms().wrapping_mul(6364136223846793005).wrapping_add(1);
        for b in buf.iter_mut() {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *b = (seed >> 32) as u8;
        }
    }
}

// =============================================================================
// UNIT TESTS
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_encrypt_decrypt_roundtrip_hides_plaintext() {
        let secret = "S3cr3t!Chroma#2026";
        let enc = encrypt_secret(secret).expect("encrypt");
        assert!(!enc.contains(secret));
        #[cfg(target_os = "windows")]
        assert!(enc.starts_with("dpapi:"));
        let dec = decrypt_secret(&enc).expect("decrypt");
        assert_eq!(dec, secret);
    }

    #[test]
    fn ui_summaries_cache_follows_password_edits_and_deletions() {
        let mut store = PasswordStore::default();
        let mut add = |store: &mut PasswordStore, url: &str, pw: &str| {
            store.add_or_update_entry(url, "", "alex", pw, "", "manual").unwrap().0
        };
        let a = add(&mut store, "https://a.example.com", "same-pass");
        let b = add(&mut store, "https://b.example.com", "same-pass");
        assert!(store.ui_summaries().iter().all(|s| s.is_reused && s.password_len == 9));
        assert_eq!(store.metrics_cache.borrow().len(), 2);

        assert_eq!(add(&mut store, "https://b.example.com", "0ther!Passw0rd#2026"), b);
        let list = store.ui_summaries();
        assert!(list.iter().all(|s| !s.is_reused));
        assert_eq!(list.iter().find(|s| s.id == b).unwrap().password_len, 19);
        assert_eq!(store.metrics_cache.borrow().len(), 2);

        store.entries.retain(|e| e.id != a);
        assert_eq!(store.ui_summaries().len(), 1);
        assert_eq!(store.metrics_cache.borrow().len(), 1);
    }

    #[test]
    fn vault_crud_persistence_and_reuse_detection() {
        let tmp = std::env::temp_dir().join(format!(
            "chromanion-pw-test-{}.json",
            std::process::id()
        ));
        let _ = fs::remove_file(&tmp);

        let mut store = PasswordStore::default();
        let (id1, updated1) = store
            .add_or_update_entry(
                "https://github.com/login",
                "GitHub",
                "alex@example.com",
                "SharedPass123!",
                "Compte principal",
                "chromanion",
            )
            .expect("add 1");
        assert!(!updated1);

        let (id2, updated2) = store
            .add_or_update_entry(
                "gitlab.com",
                "",
                "alex@example.com",
                "SharedPass123!",
                "",
                "chromanion",
            )
            .expect("add 2");
        assert!(!updated2);
        assert_ne!(id1, id2);

        let (id3, _) = store
            .add_or_update_entry(
                "https://weak.example.org",
                "Weak Site",
                "bob",
                "123456",
                "",
                "chromanion",
            )
            .expect("add 3");

        store.add_never_save_domain("https://bank.example.com/login");
        assert!(store.is_domain_never_saved("bank.example.com"));
        assert!(store.is_domain_never_saved("sub.bank.example.com"));

        store.save(&tmp).expect("save vault");
        let raw_on_disk = fs::read_to_string(&tmp).expect("read vault file");
        assert!(!raw_on_disk.contains("SharedPass123!"));
        assert!(!raw_on_disk.contains("123456"));

        let reloaded = PasswordStore::load_or_default(&tmp);
        assert_eq!(reloaded.entries.len(), 3);
        assert_eq!(
            reloaded.reveal_entry_password(id1).expect("reveal"),
            "SharedPass123!"
        );

        let summaries = reloaded.ui_summaries();
        let gh = summaries.iter().find(|s| s.id == id1).unwrap();
        assert!(gh.is_reused);
        assert_eq!(gh.strength, PasswordStrength::Strong);
        assert_eq!(gh.password_len, "SharedPass123!".len());

        let weak = summaries.iter().find(|s| s.id == id3).unwrap();
        assert!(!weak.is_reused);
        assert_eq!(weak.strength, PasswordStrength::Weak);

        // Matching credentials for subdomain
        let matches = reloaded.matching_entries_for_url("https://gist.github.com/settings");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].id, id1);

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn csv_export_and_import_roundtrip_chrome_and_bitwarden_formats() {
        let mut store = PasswordStore::default();
        store
            .add_or_update_entry(
                "https://example.com/auth",
                "Example, \"Main\"",
                "alice@example.com",
                "P@ss,w0rd\"2026!",
                "Ligne 1\nLigne 2",
                "chromanion",
            )
            .expect("add");

        let (csv, count) = store.export_csv(&[]).expect("export csv");
        assert_eq!(count, 1);
        assert!(csv.starts_with("name,url,username,password,note\r\n"));

        let mut target = PasswordStore::default();
        let stats = target.import_csv(&csv).expect("import exported csv");
        assert_eq!(stats.added, 1);
        assert_eq!(stats.skipped, 0);
        assert_eq!(target.entries[0].title, "Example, \"Main\"");
        assert_eq!(target.entries[0].notes, "Ligne 1\nLigne 2");
        assert_eq!(
            target.reveal_entry_password(target.entries[0].id).unwrap(),
            "P@ss,w0rd\"2026!"
        );

        // Bitwarden CSV format (with a secure note row that should be skipped)
        let bw_csv = "\u{feff}folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\r\n\
            ,0,note,Ma Note,Secret,,,,,\r\n\
            ,0,login,Rust Forum,Mon compte,,0,https://users.rust-lang.org/login,ferris,Cr4b#Strong99!,\r\n";
        let bw_stats = target.import_csv(bw_csv).expect("import bitwarden csv");
        assert_eq!(bw_stats.added, 1);
        assert_eq!(bw_stats.skipped, 1);
        assert_eq!(target.entries.len(), 2);
    }

    #[test]
    fn password_generator_respects_length_and_charsets() {
        let pw = generate_password(20, true, true, true, true);
        assert_eq!(pw.len(), 20);
        assert!(pw.chars().any(|c| c.is_ascii_uppercase()));
        assert!(pw.chars().any(|c| c.is_ascii_lowercase()));
        assert!(pw.chars().any(|c| c.is_ascii_digit()));
        assert!(pw.chars().any(|c| !c.is_ascii_alphanumeric()));
        assert_eq!(evaluate_password_strength(&pw), PasswordStrength::Strong);
    }

    #[test]
    fn autofill_profile_crud_works() {
        let mut store = PasswordStore::default();
        let id = store
            .add_autofill_profile(
                "Perso".to_string(),
                "Alex Martin".to_string(),
                "alex@example.com".to_string(),
                "+33 6 12 34 56 78".to_string(),
                "".to_string(),
                "10 rue de la Paix".to_string(),
                "Paris".to_string(),
                "75002".to_string(),
                "France".to_string(),
            )
            .expect("add profile");
        assert_eq!(store.autofill_profiles.len(), 1);
        assert!(store
            .update_autofill_profile(
                id,
                "Bureau".to_string(),
                "Alex Martin".to_string(),
                "alex@work.example".to_string(),
                "".to_string(),
                "Chromanion".to_string(),
                "".to_string(),
                "Lyon".to_string(),
                "69001".to_string(),
                "France".to_string(),
            )
            .expect("update"));
        assert_eq!(store.autofill_profiles[0].label, "Bureau");
        assert!(store.delete_autofill_profile(id));
        assert!(store.autofill_profiles.is_empty());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn reads_synthetic_webview2_login_data_sqlite_with_dpapi() {
        let dir = std::env::temp_dir().join(format!(
            "chromanion-wv2-login-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let default_dir = dir.join("User Data").join("EBWebView").join("Default");
        fs::create_dir_all(&default_dir).expect("mkdir");
        let db_path = default_dir.join("Login Data");

        let conn = Connection::open(&db_path).expect("create sqlite");
        conn.execute_batch(
            "CREATE TABLE logins (
                origin_url TEXT NOT NULL,
                action_url TEXT,
                username_value TEXT,
                password_value BLOB,
                date_created INTEGER NOT NULL,
                date_last_used INTEGER NOT NULL,
                blacklisted_by_user INTEGER NOT NULL
            );",
        )
        .expect("schema");

        let dpapi_pw = crypto::dpapi_protect(b"NativeWv2Pass!99").expect("dpapi protect");
        conn.execute(
            "INSERT INTO logins VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                "https://accounts.example.org/signin",
                "https://accounts.example.org/auth",
                "native-user@example.org",
                dpapi_pw,
                WEBKIT_EPOCH_OFFSET_US + 1_700_000_000_000_000i64,
                WEBKIT_EPOCH_OFFSET_US + 1_700_000_100_000_000i64,
                0i64
            ],
        )
        .expect("insert login");
        conn.execute(
            "INSERT INTO logins VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                "https://never.example.org/",
                "",
                "",
                Vec::<u8>::new(),
                0i64,
                0i64,
                1i64
            ],
        )
        .expect("insert blacklisted");
        drop(conn);

        let scan = scan_webview2_logins(&dir);
        assert!(scan.db_found);
        assert_eq!(scan.logins.len(), 1);
        assert_eq!(scan.logins[0].username, "native-user@example.org");
        assert_eq!(scan.logins[0].password.as_deref(), Some("NativeWv2Pass!99"));
        assert_eq!(scan.never_save_domains, vec!["never.example.org"]);

        let mut vault = PasswordStore::default();
        let stats = vault.import_webview2_records(&scan.logins, None);
        assert_eq!(stats.added, 1);
        assert_eq!(
            vault.reveal_entry_password(vault.entries[0].id).unwrap(),
            "NativeWv2Pass!99"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
