//! `FromUi` handlers for bookmarks, history, autocomplete, downloads, passwords, and autofill.

use crate::runtime::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn handle_ui_places_downloads_passwords(
        &mut self,
        win_id: u64,
        cmd: FromUi,
    ) -> bool {
        match cmd {
            FromUi::OpenBookmarks => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                let mutation = self.session.open_or_focus_internal_page(win_id, BOOKMARKS_URL);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::OpenHistory => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                let mutation = self.session.open_or_focus_internal_page(win_id, HISTORY_URL);
                self.apply_mutation(win_id, mutation);
                self.push_history_query(win_id, "", 500);
            }
            FromUi::SetShowBookmarksBar { show } => {
                self.session.settings.show_bookmarks_bar = show;
                self.resize_all_windows();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::AddBookmark { url, title, folder } => {
                if self.places.add_or_update_bookmark(url, title, folder).is_some() {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::UpdateBookmark {
                id,
                title,
                url,
                folder,
            } => {
                if self.places.update_bookmark(id, title, url, folder) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RemoveBookmark { id } => {
                if self.places.remove_bookmark(id) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RemoveBookmarkByUrl { url } => {
                if self.places.remove_bookmark_by_url(&url) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::CreateBookmarkFolder { name } => {
                if self.places.create_bookmark_folder(name).is_some() {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RenameBookmarkFolder { old_name, new_name } => {
                if self.places.rename_bookmark_folder(&old_name, new_name) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::DeleteBookmarkFolder {
                name,
                delete_bookmarks,
            } => {
                if self.places.delete_bookmark_folder(&name, delete_bookmarks) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::MoveBookmark {
                id,
                folder,
                target_id,
                place_after,
            } => {
                if self.places.move_bookmark(id, folder, target_id, place_after) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::MoveBookmarksToFolder { ids, folder } => {
                if self.places.move_bookmarks_to_folder(&ids, folder) > 0 {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RemoveBookmarks { ids } => {
                if self.places.remove_bookmarks(&ids) > 0 {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RestoreBookmarks { bookmarks } => {
                if self.places.restore_bookmarks(bookmarks) > 0 {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::OpenBookmarksBatch { urls, background } => {
                let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) else {
                    return false;
                };
                let mut first = true;
                let mut opened = false;
                for raw in urls.into_iter().take(40) {
                    let clean = raw.trim().to_string();
                    if clean.is_empty() {
                        continue;
                    }
                    let target_url =
                        upgrade_url_https_if_needed(&clean, self.session.settings.https_only_mode);
                    let bg = if background { true } else { !first };
                    first = false;
                    let (_tab_id, mutation) = self.session.open_tab(win_id, ws_id, target_url, bg);
                    self.apply_mutation(win_id, mutation);
                    opened = true;
                }
                if opened {
                    self.save_session();
                }
            }
            FromUi::QueryAutocomplete { query } => {
                self.push_autocomplete(win_id, &query);
            }
            FromUi::QueryHistory { query, limit } => {
                self.push_history_query(win_id, &query, limit.unwrap_or(500).clamp(1, 2000));
            }
            FromUi::DeleteHistoryEntry { id } => {
                if self.places.delete_history_entry(id) {
                    self.save_history();
                    self.push_ui_state_all();
                }
            }
            FromUi::ClearHistory { range } => {
                self.places.clear_history(range);
                self.save_history();
                self.push_ui_state_all();
                self.push_history_query(win_id, "", 500);
            }
            FromUi::OpenDownloads => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                self.download_status = None;
                let mutation = self
                    .session
                    .open_or_focus_internal_page(win_id, state::DOWNLOADS_URL);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::PauseDownload { download_id } => {
                if !pause_native_download(download_id) {
                    self.download_status =
                        Some("Impossible de mettre ce téléchargement en pause.".to_string());
                    self.push_ui_state(win_id);
                }
            }
            FromUi::ResumeDownload { download_id } => {
                if !resume_native_download(download_id) {
                    // Fallback: if the native operation is no longer resumable, relaunch cleanly!
                    self.retry_download(win_id, download_id);
                }
            }
            FromUi::RetryDownload { download_id } => {
                self.retry_download(win_id, download_id);
            }
            FromUi::CancelDownload { download_id } => {
                if !cancel_native_download(download_id) {
                    forget_native_download(download_id);
                    if self.downloads.mark_finished(
                        download_id,
                        downloads::DownloadStatus::Canceled,
                        None,
                        0,
                        None,
                        Some("Annulé".to_string()),
                        false,
                    ) {
                        self.save_downloads();
                        self.push_ui_state_all();
                    }
                }
            }
            FromUi::OpenDownloadFile { download_id } => {
                if let Some(item) = self.downloads.find(download_id) {
                    match open_file_in_os(&item.file_path) {
                        Ok(()) => self.download_status = None,
                        Err(e) => self.download_status = Some(e),
                    }
                    self.push_ui_state(win_id);
                }
            }
            FromUi::RevealDownloadInFolder { download_id } => {
                if let Some(item) = self.downloads.find(download_id) {
                    match reveal_in_folder(&item.file_path) {
                        Ok(()) => self.download_status = None,
                        Err(e) => self.download_status = Some(e),
                    }
                    self.push_ui_state(win_id);
                }
            }
            FromUi::RemoveDownload { download_id } => {
                forget_native_download(download_id);
                if self.downloads.remove_item(download_id) {
                    self.save_downloads();
                    self.push_ui_state_all();
                }
            }
            FromUi::ClearFinishedDownloads => {
                let removed = self.downloads.clear_finished();
                if !removed.is_empty() {
                    for id in removed {
                        forget_native_download(id);
                    }
                    self.save_downloads();
                    self.push_ui_state_all();
                }
            }
            FromUi::OpenDownloadsFolder => {
                let dir = effective_downloads_dir(&self.session.settings.download_dir);
                match open_folder_in_os(&dir) {
                    Ok(()) => self.download_status = None,
                    Err(e) => self.download_status = Some(e),
                }
                self.push_ui_state(win_id);
            }
            // Password Manager & Autofill UI (chromanion://passwords)
            FromUi::OpenPasswords { section } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                self.password_status = None;
                self.refresh_webview2_logins();
                let url = match section.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(sec) => format!("{PASSWORDS_URL}#{sec}"),
                    None => PASSWORDS_URL.to_string(),
                };
                let mutation = self.session.open_or_focus_internal_page(win_id, &url);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::AddPassword {
                url,
                title,
                username,
                password,
                notes,
            } => {
                match self
                    .passwords
                    .add_or_update_entry(&url, &title, &username, &password, &notes, "chromanion")
                {
                    Ok((_, updated)) => {
                        self.save_passwords();
                        self.password_status = Some(if updated {
                            "Identifiant mis à jour et chiffré via Windows DPAPI.".to_string()
                        } else {
                            "Identifiant enregistré et chiffré via Windows DPAPI.".to_string()
                        });
                    }
                    Err(err) => {
                        self.password_status = Some(err);
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::UpdatePassword {
                id,
                url,
                title,
                username,
                password,
                notes,
            } => {
                match self.passwords.update_entry(
                    id,
                    &url,
                    &title,
                    &username,
                    password.as_deref(),
                    &notes,
                ) {
                    Ok(true) => {
                        self.save_passwords();
                        self.password_status = Some("Identifiant mis à jour.".to_string());
                    }
                    Ok(false) => {
                        self.password_status = Some("Identifiant introuvable.".to_string());
                    }
                    Err(err) => {
                        self.password_status = Some(err);
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::DeletePassword { id } => {
                if self.passwords.delete_entry(id) {
                    self.save_passwords();
                    self.password_status = Some("Identifiant supprimé du coffre.".to_string());
                    self.push_ui_state_all();
                }
            }
            FromUi::RevealPassword { id, action } => {
                let res = self.passwords.reveal_entry_password(id);
                let act = if action.trim().is_empty() {
                    "reveal"
                } else {
                    action.as_str()
                };
                self.push_password_secret(win_id, "vault", &id.to_string(), act, res);
            }
            FromUi::RevealWebView2Password { key, action } => {
                if self.webview2_logins.is_empty() {
                    self.refresh_webview2_logins();
                }
                let res = self
                    .webview2_logins
                    .iter()
                    .find(|r| r.key == key)
                    .and_then(|r| r.password.clone())
                    .ok_or_else(|| {
                        "Mot de passe WebView2 protégé ou illisible hors du processus moteur."
                            .to_string()
                    });
                let act = if action.trim().is_empty() {
                    "reveal"
                } else {
                    action.as_str()
                };
                self.push_password_secret(win_id, "webview2", &key, act, res);
            }
            FromUi::RefreshWebView2Passwords => {
                self.refresh_webview2_logins();
                let count = self.webview2_logins.len();
                self.password_status = Some(if count == 0 {
                    "Aucun mot de passe détecté dans la base native WebView2.".to_string()
                } else {
                    format!("{count} identifiant(s) détecté(s) dans WebView2.")
                });
                self.push_ui_state_all();
            }
            FromUi::ImportWebView2Passwords { key } => {
                self.refresh_webview2_logins();
                let stats = self
                    .passwords
                    .import_webview2_records(&self.webview2_logins, key.as_deref());
                if stats.added > 0 || stats.updated > 0 {
                    self.save_passwords();
                }
                self.password_status = Some(format!(
                    "Import WebView2 terminé : {} ajouté(s), {} mis à jour, {} ignoré(s).",
                    stats.added, stats.updated, stats.skipped
                ));
                self.push_ui_state_all();
            }
            FromUi::ExportPasswordsCsv { include_webview2 } => {
                if include_webview2 {
                    self.refresh_webview2_logins();
                }
                let extra: &[WebView2LoginRecord] = if include_webview2 {
                    &self.webview2_logins
                } else {
                    &[]
                };
                match self.passwords.export_csv(extra) {
                    Ok((_, 0)) => {
                        self.password_status =
                            Some("Aucun identifiant à exporter.".to_string());
                    }
                    Ok((csv, count)) => {
                        let dir = effective_downloads_dir(&self.session.settings.download_dir);
                        let target = downloads::resolve_unique_download_path(
                            &dir,
                            "chromanion-mots-de-passe.csv",
                        );
                        match std::fs::write(&target, csv) {
                            Ok(()) => {
                                let _ = reveal_in_folder(&target.to_string_lossy());
                                self.password_status = Some(format!(
                                    "{count} identifiant(s) exporté(s) en CSV vers {} (compatible Chrome, Edge et Bitwarden).",
                                    target.display()
                                ));
                            }
                            Err(e) => {
                                self.password_status =
                                    Some(format!("Échec de l'export CSV : {e}"));
                            }
                        }
                    }
                    Err(e) => {
                        self.password_status = Some(e);
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::ImportPasswordsCsv { csv } => {
                match self.passwords.import_csv(&csv) {
                    Ok(stats) => {
                        if stats.added > 0 || stats.updated > 0 {
                            self.save_passwords();
                        }
                        self.password_status = Some(format!(
                            "Import CSV terminé : {} ajouté(s), {} mis à jour, {} ignoré(s).",
                            stats.added, stats.updated, stats.skipped
                        ));
                    }
                    Err(err) => {
                        self.password_status = Some(err);
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::GeneratePassword {
                length,
                uppercase,
                lowercase,
                digits,
                symbols,
            } => {
                let pw = generate_password(
                    length.unwrap_or(18),
                    uppercase.unwrap_or(true),
                    lowercase.unwrap_or(true),
                    digits.unwrap_or(true),
                    symbols.unwrap_or(true),
                );
                self.push_generated_password(win_id, &pw);
            }
            FromUi::AddAutofillProfile {
                label,
                full_name,
                email,
                phone,
                organization,
                street,
                city,
                postal_code,
                country,
            } => {
                match self.passwords.add_autofill_profile(
                    label,
                    full_name,
                    email,
                    phone,
                    organization,
                    street,
                    city,
                    postal_code,
                    country,
                ) {
                    Ok(_) => {
                        self.save_passwords();
                        self.password_status =
                            Some("Profil de saisie automatique ajouté.".to_string());
                    }
                    Err(err) => self.password_status = Some(err),
                }
                self.push_ui_state_all();
            }
            FromUi::UpdateAutofillProfile {
                id,
                label,
                full_name,
                email,
                phone,
                organization,
                street,
                city,
                postal_code,
                country,
            } => {
                match self.passwords.update_autofill_profile(
                    id,
                    label,
                    full_name,
                    email,
                    phone,
                    organization,
                    street,
                    city,
                    postal_code,
                    country,
                ) {
                    Ok(true) => {
                        self.save_passwords();
                        self.password_status =
                            Some("Profil de saisie automatique mis à jour.".to_string());
                    }
                    Ok(false) => {
                        self.password_status = Some("Profil introuvable.".to_string());
                    }
                    Err(err) => self.password_status = Some(err),
                }
                self.push_ui_state_all();
            }
            FromUi::DeleteAutofillProfile { id } => {
                if self.passwords.delete_autofill_profile(id) {
                    self.save_passwords();
                    self.password_status =
                        Some("Profil de saisie automatique supprimé.".to_string());
                    self.push_ui_state_all();
                }
            }
            FromUi::AddNeverSaveDomain { domain } => {
                if let Some(clean) = self.passwords.add_never_save_domain(&domain) {
                    self.save_passwords();
                    self.password_status = Some(format!(
                        "« {clean} » ajouté aux sites exclus de l'enregistrement."
                    ));
                } else {
                    self.password_status = Some("Domaine invalide.".to_string());
                }
                self.push_ui_state_all();
            }
            FromUi::RemoveNeverSaveDomain { domain } => {
                if self.passwords.remove_never_save_domain(&domain) {
                    self.save_passwords();
                    self.password_status =
                        Some("Domaine retiré des sites exclus.".to_string());
                    self.push_ui_state_all();
                }
            }
            FromUi::AutofillActiveTab { password_id } => {
                self.autofill_credentials_in_active_tab(win_id, password_id);
            }
            FromUi::AutofillProfileActiveTab { profile_id } => {
                self.autofill_profile_in_active_tab(win_id, profile_id);
            }
            FromUi::SavePendingPassword { username } => {
                let pending = self
                    .windows
                    .get_mut(&win_id)
                    .and_then(|inst| inst.pending_password_save.take());
                if let Some(p) = pending {
                    let final_user = username
                        .map(|u| u.trim().to_string())
                        .filter(|u| !u.is_empty())
                        .unwrap_or(p.username);
                    match self.passwords.add_or_update_entry(
                        &p.url,
                        &p.title,
                        &final_user,
                        &p.password,
                        "",
                        "chromanion",
                    ) {
                        Ok(_) => {
                            self.save_passwords();
                        }
                        Err(err) => {
                            self.password_status = Some(err);
                        }
                    }
                    self.push_ui_state_all();
                }
            }
            FromUi::DismissPendingPassword { never_for_domain } => {
                let pending = self
                    .windows
                    .get_mut(&win_id)
                    .and_then(|inst| inst.pending_password_save.take());
                if never_for_domain {
                    if let Some(p) = pending {
                        if self.passwords.add_never_save_domain(&p.domain).is_some() {
                            self.save_passwords();
                        }
                    }
                }
                self.push_ui_state_all();
            }
            _ => unreachable!("routed exclusively by ipc_handlers::handle_ui_command"),
        }
        false
    }
}
