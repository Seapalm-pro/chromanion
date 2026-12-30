//! `FromUi` handlers for settings, appearance, New Tab customization, adblock, privacy, and OS integration.

use crate::runtime::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn handle_ui_settings_privacy(
        &mut self,
        win_id: u64,
        cmd: FromUi,
    ) -> bool {
        match cmd {
            FromUi::SetLayout { layout } => {
                self.session.settings.layout = layout;
                self.resize_all_windows();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::SetWorkspaceDisplay { display } => {
                self.session.settings.workspace_display = display;
                self.resize_all_windows();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::ToggleSidebarCollapsed => {
                self.session.settings.sidebar_collapsed = !self.session.settings.sidebar_collapsed;
                for inst in self.windows.values_mut() {
                    inst.sidebar_hover_expanded = false;
                }
                self.resize_all_windows();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::SetTheme { theme } => {
                self.session.settings.theme = theme;
                self.apply_theme_all();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::SetStartup { startup } => {
                self.session.settings.startup = startup;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetMemorySaver {
                enabled,
                timeout_secs,
                max_loaded_tabs,
                protect_pinned,
                protect_audible,
            } => {
                self.session.settings.memory_saver_enabled = enabled;
                self.session.settings.memory_saver_timeout_secs = timeout_secs;
                self.session.settings.max_loaded_tabs = max_loaded_tabs;
                self.session.settings.protect_pinned_tabs = protect_pinned;
                self.session.settings.protect_audible_tabs = protect_audible;
                self.save_session();
                self.run_memory_saver_sweep();
                self.push_ui_state_all();
            }
            FromUi::SetSearchEngine { template } => {
                let clean = template.trim().to_string();
                if clean.contains("{}")
                    && (clean.starts_with("https://") || clean.starts_with("http://"))
                {
                    self.session.settings.search_engine_url = clean;
                    self.suggest_cache.clear();
                    self.settings_status = Some("Moteur de recherche enregistré.".to_string());
                    self.save_session();
                    self.push_ui_state_all();
                } else {
                    self.settings_status = Some(
                        "URL de recherche invalide : utilisez http(s)://… avec {} pour la requête."
                            .to_string(),
                    );
                    self.push_ui_state(win_id);
                }
            }
            FromUi::SetUiDensity { density } => {
                self.session.settings.ui_density = density;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetAccentMode { mode } => {
                if let Some(clean) = normalize_accent_mode(&mode) {
                    self.session.settings.accent_mode = clean;
                    self.save_session();
                    self.push_ui_state_all();
                }
            }
            FromUi::SetDefaultZoom { percent } => {
                self.session.settings.default_zoom_percent = percent.clamp(50, 200);
                self.apply_webview_settings_all();
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetNewTabPrefs {
                show_search,
                show_shortcuts,
                show_recent,
                show_status,
            } => {
                self.session.settings.newtab_show_search = show_search;
                self.session.settings.newtab_show_shortcuts = show_shortcuts;
                self.session.settings.newtab_show_recent = show_recent;
                self.session.settings.newtab_show_status = show_status;
                self.newtab_status = None;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetNewTabCustomization {
                show_search,
                show_shortcuts,
                show_recent,
                show_status,
                wallpaper_mode,
                wallpaper_preset,
                wallpaper_gallery,
                wallpaper_color,
                wallpaper_dim,
                wallpaper_blur,
                tiles_source,
                tile_style,
                tile_columns,
                header_mode,
                clock_24h,
                greeting,
                layout_align,
            } => {
                if let Some(v) = show_search {
                    self.session.settings.newtab_show_search = v;
                }
                if let Some(v) = show_shortcuts {
                    self.session.settings.newtab_show_shortcuts = v;
                }
                if let Some(v) = show_recent {
                    self.session.settings.newtab_show_recent = v;
                }
                if let Some(v) = show_status {
                    self.session.settings.newtab_show_status = v;
                }
                if let Some(mode) = wallpaper_mode {
                    if mode == NewTabWallpaperMode::CustomImage
                        && !has_custom_wallpaper_file(&self.data_dir)
                    {
                        // Keep current mode if no image has been uploaded yet.
                    } else {
                        self.session.settings.newtab_wallpaper_mode = mode;
                    }
                }
                if let Some(preset) = wallpaper_preset {
                    self.session.settings.newtab_wallpaper_preset =
                        normalize_newtab_wallpaper_preset(&preset);
                }
                if let Some(gallery) = wallpaper_gallery {
                    self.session.settings.newtab_wallpaper_gallery =
                        normalize_newtab_wallpaper_gallery(&gallery);
                }
                if let Some(color) = wallpaper_color {
                    if let Some(clean) = normalize_newtab_wallpaper_color(&color) {
                        self.session.settings.newtab_wallpaper_color = clean;
                    }
                }
                if let Some(dim) = wallpaper_dim {
                    self.session.settings.newtab_wallpaper_dim = dim.min(80);
                }
                if let Some(blur) = wallpaper_blur {
                    self.session.settings.newtab_wallpaper_blur = blur.min(24);
                }
                if let Some(src) = tiles_source {
                    if src == NewTabTilesSource::Custom
                        && self.session.settings.newtab_tiles.is_empty()
                    {
                        let bm_pairs: Vec<(String, String)> = self
                            .places
                            .bookmarks
                            .iter()
                            .take(8)
                            .map(|b| (b.title.clone(), b.url.clone()))
                            .collect();
                        self.session.settings.ensure_custom_tiles_seeded(&bm_pairs);
                        let urls: Vec<String> = self
                            .session
                            .settings
                            .newtab_tiles
                            .iter()
                            .map(|t| t.url.clone())
                            .collect();
                        self.spawn_fetch_site_favicons(urls, false, false);
                    }
                    self.session.settings.newtab_tiles_source = src;
                }
                if let Some(style) = tile_style {
                    self.session.settings.newtab_tile_style = style;
                }
                if let Some(cols) = tile_columns {
                    self.session.settings.newtab_tile_columns = cols.clamp(3, 6);
                }
                if let Some(hm) = header_mode {
                    self.session.settings.newtab_header_mode = hm;
                }
                if let Some(c24) = clock_24h {
                    self.session.settings.newtab_clock_24h = c24;
                }
                if let Some(gr) = greeting {
                    self.session.settings.newtab_greeting = normalize_newtab_greeting(&gr);
                }
                if let Some(align) = layout_align {
                    self.session.settings.newtab_layout_align = align;
                }
                self.newtab_status = None;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetNewTabWallpaperImage { data_base64 } => {
                let raw = data_base64
                    .split_once(',')
                    .map(|(_, b64)| b64)
                    .unwrap_or(&data_base64)
                    .trim();
                match BASE64_STANDARD.decode(raw) {
                    Ok(bytes) => match save_custom_wallpaper_file(&self.data_dir, &bytes) {
                        Ok(()) => {
                            self.newtab_wallpaper_version =
                                self.newtab_wallpaper_version.saturating_add(1).max(1);
                            self.session.settings.newtab_wallpaper_mode =
                                NewTabWallpaperMode::CustomImage;
                            self.newtab_status =
                                Some("Image de fond enregistrée.".to_string());
                            self.save_session();
                        }
                        Err(err) => {
                            self.newtab_status = Some(err);
                        }
                    },
                    Err(_) => {
                        self.newtab_status =
                            Some("Fichier image invalide ou corrompu.".to_string());
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::RemoveNewTabWallpaperImage => {
                remove_custom_wallpaper_file(&self.data_dir);
                self.newtab_wallpaper_version = 0;
                if self.session.settings.newtab_wallpaper_mode == NewTabWallpaperMode::CustomImage {
                    self.session.settings.newtab_wallpaper_mode = NewTabWallpaperMode::None;
                }
                self.newtab_status = Some("Image de fond supprimée.".to_string());
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::AddNewTabTile {
                title,
                url,
                icon,
                color,
            } => {
                if self.session.settings.newtab_tiles_source == NewTabTilesSource::Auto
                    && self.session.settings.newtab_tiles.is_empty()
                {
                    let bm_pairs: Vec<(String, String)> = self
                        .places
                        .bookmarks
                        .iter()
                        .take(8)
                        .map(|b| (b.title.clone(), b.url.clone()))
                        .collect();
                    self.session.settings.ensure_custom_tiles_seeded(&bm_pairs);
                }
                if let Some(new_id) = self
                    .session
                    .settings
                    .add_newtab_tile(title, url, icon, color)
                {
                    self.newtab_status = None;
                    self.save_session();
                    let mut urls = Vec::new();
                    if let Some(t) = self
                        .session
                        .settings
                        .newtab_tiles
                        .iter()
                        .find(|t| t.id == new_id)
                    {
                        urls.push(t.url.clone());
                    }
                    // Also fetch missing icons for newly seeded tiles if any
                    for t in &self.session.settings.newtab_tiles {
                        if !urls.contains(&t.url) {
                            urls.push(t.url.clone());
                        }
                    }
                    self.spawn_fetch_site_favicons(urls, false, false);
                } else {
                    self.newtab_status = Some(
                        "Impossible d'ajouter la tuile (URL invalide ou limite atteinte)."
                            .to_string(),
                    );
                }
                self.push_ui_state_all();
            }
            FromUi::UpdateNewTabTile {
                id,
                title,
                url,
                icon,
                color,
            } => {
                if self
                    .session
                    .settings
                    .update_newtab_tile(id, title, url, icon, color)
                {
                    self.newtab_status = None;
                    self.save_session();
                    if let Some(t) = self
                        .session
                        .settings
                        .newtab_tiles
                        .iter()
                        .find(|t| t.id == id)
                    {
                        self.spawn_fetch_site_favicons(vec![t.url.clone()], false, false);
                    }
                } else {
                    self.newtab_status = Some("URL de tuile invalide.".to_string());
                }
                self.push_ui_state_all();
            }
            FromUi::RemoveNewTabTile { id } => {
                if self.session.settings.remove_newtab_tile(id) {
                    self.newtab_status = None;
                    self.save_session();
                    self.push_ui_state_all();
                }
            }
            FromUi::ReorderNewTabTile { id, target_index } => {
                if self.session.settings.reorder_newtab_tile(id, target_index) {
                    self.newtab_status = None;
                    self.save_session();
                    self.push_ui_state_all();
                }
            }
            FromUi::ImportBookmarksToNewTabTiles => {
                let bm_pairs: Vec<(String, String)> = self
                    .places
                    .bookmarks
                    .iter()
                    .map(|b| (b.title.clone(), b.url.clone()))
                    .collect();
                let count = self
                    .session
                    .settings
                    .import_bookmarks_to_newtab_tiles(&bm_pairs);
                self.newtab_status = Some(if count > 0 {
                    format!("{count} favori(s) ajouté(s) aux tuiles.")
                } else {
                    "Aucun nouveau favori à importer.".to_string()
                });
                self.save_session();
                let urls: Vec<String> = self
                    .session
                    .settings
                    .newtab_tiles
                    .iter()
                    .map(|t| t.url.clone())
                    .collect();
                self.spawn_fetch_site_favicons(urls, false, false);
                self.push_ui_state_all();
            }
            FromUi::RefreshNewTabTileFavicons { url, force } => {
                let urls: Vec<String> = if let Some(single) = url {
                    vec![single]
                } else {
                    let s = &self.session.settings;
                    let use_custom = s.newtab_tiles_source == NewTabTilesSource::Custom
                        || (s.newtab_tiles_source == NewTabTilesSource::Auto
                            && !s.newtab_tiles.is_empty());
                    if use_custom {
                        s.newtab_tiles.iter().map(|t| t.url.clone()).collect()
                    } else if !self.places.bookmarks.is_empty() {
                        self.places
                            .bookmarks
                            .iter()
                            .take(12)
                            .map(|b| b.url.clone())
                            .collect()
                    } else {
                        state::default_newtab_starter_tiles()
                            .into_iter()
                            .map(|t| t.url)
                            .collect()
                    }
                };
                if force {
                    self.newtab_status = Some("Récupération des favicons en cours…".to_string());
                    self.push_ui_state_all();
                }
                self.spawn_fetch_site_favicons(urls, force, force);
            }
            FromUi::ResetNewTabTiles => {
                self.session.settings.reset_newtab_tiles();
                self.newtab_status = Some("Tuiles par défaut restaurées.".to_string());
                self.save_session();
                let urls: Vec<String> = self
                    .session
                    .settings
                    .newtab_tiles
                    .iter()
                    .map(|t| t.url.clone())
                    .collect();
                self.spawn_fetch_site_favicons(urls, false, false);
                self.push_ui_state_all();
            }
            FromUi::ResetNewTabCustomization => {
                self.session.settings.reset_newtab_customization();
                remove_custom_wallpaper_file(&self.data_dir);
                self.newtab_wallpaper_version = 0;
                self.newtab_status = Some("Page Nouvel onglet réinitialisée.".to_string());
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetStartupUrls { urls } => {
                self.session.settings.startup_urls = normalize_startup_urls(urls);
                self.settings_status = Some(format!(
                    "{} page(s) de démarrage enregistrée(s).",
                    self.session.settings.startup_urls.len()
                ));
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetNewTabPosition { position } => {
                self.session.settings.new_tab_position = position;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::AddMemoryExcludedDomain { domain } => {
                if let Some(clean) = normalize_domain_pattern(&domain) {
                    if !self
                        .session
                        .settings
                        .memory_saver_excluded_domains
                        .contains(&clean)
                    {
                        self.session
                            .settings
                            .memory_saver_excluded_domains
                            .push(clean.clone());
                        self.session.settings.memory_saver_excluded_domains.sort();
                        self.save_session();
                    }
                    self.settings_status =
                        Some(format!("Domaine « {clean} » protégé contre la mise en veille."));
                    self.push_ui_state_all();
                } else {
                    self.settings_status = Some(
                        "Nom de domaine invalide (ex. mail.google.com ou slack.com).".to_string(),
                    );
                    self.push_ui_state(win_id);
                }
            }
            FromUi::RemoveMemoryExcludedDomain { domain } => {
                let target = domain.trim().to_ascii_lowercase();
                let before = self.session.settings.memory_saver_excluded_domains.len();
                self.session
                    .settings
                    .memory_saver_excluded_domains
                    .retain(|d| d != &target);
                if self.session.settings.memory_saver_excluded_domains.len() != before {
                    self.save_session();
                    self.push_ui_state_all();
                }
            }
            FromUi::SetAdblockSettings {
                enabled,
                easylist,
                easyprivacy,
                ublock_filters,
                liste_fr,
                auto_update,
            } => {
                self.session.settings.adblock_enabled = enabled;
                self.session.settings.adblock_easylist = easylist;
                self.session.settings.adblock_easyprivacy = easyprivacy;
                self.session.settings.adblock_ublock_filters = ublock_filters;
                self.session.settings.adblock_liste_fr = liste_fr;
                self.session.settings.adblock_auto_update = auto_update;
                self.adblock_status = None;
                self.sync_adblock_from_settings(true);
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::ToggleAdblockForDomain {
                domain,
                reload_active,
            } => {
                if let Some(norm) = normalize_domain_pattern(&domain)
                    .or_else(|| normalize_site_domain(&domain))
                {
                    let was_whitelisted = self.adblock.is_url_whitelisted(&norm);
                    if was_whitelisted {
                        self.session.settings.adblock_whitelisted_domains.retain(|p| {
                            !(norm == *p
                                || (norm.len() > p.len()
                                    && norm.ends_with(p.as_str())
                                    && norm.as_bytes()[norm.len() - p.len() - 1] == b'.'))
                        });
                    } else if !self
                        .session
                        .settings
                        .adblock_whitelisted_domains
                        .contains(&norm)
                    {
                        self.session
                            .settings
                            .adblock_whitelisted_domains
                            .push(norm.clone());
                    }
                    self.sync_adblock_from_settings(false);
                    self.save_session();
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.site_info_status = Some(if was_whitelisted {
                            format!("Bloqueur réactivé sur {norm}.")
                        } else {
                            format!("{norm} ajouté à la liste blanche.")
                        });
                    }
                    if reload_active {
                        if let Some(aid) =
                            self.session.window(win_id).and_then(|w| w.active_tab_id())
                        {
                            self.adblock.reset_tab_stats(aid, None);
                            if let Some(wv) = self
                                .windows
                                .get(&win_id)
                                .and_then(|inst| inst.tab_webviews.get(&aid))
                            {
                                let _ = wv.evaluate_script("location.reload();");
                            }
                        }
                    }
                    self.push_ui_state_all();
                }
            }
            FromUi::AddAdblockWhitelistDomain { domain } => {
                if let Some(norm) = normalize_domain_pattern(&domain)
                    .or_else(|| normalize_site_domain(&domain))
                {
                    if !self
                        .session
                        .settings
                        .adblock_whitelisted_domains
                        .contains(&norm)
                    {
                        self.session
                            .settings
                            .adblock_whitelisted_domains
                            .push(norm.clone());
                        self.sync_adblock_from_settings(false);
                        self.save_session();
                        self.adblock_status =
                            Some(format!("{norm} ajouté à la liste blanche du bloqueur."));
                    }
                    self.push_ui_state_all();
                }
            }
            FromUi::RemoveAdblockWhitelistDomain { domain } => {
                let target = normalize_domain_pattern(&domain)
                    .or_else(|| normalize_site_domain(&domain))
                    .unwrap_or_else(|| domain.trim().to_ascii_lowercase());
                let before = self.session.settings.adblock_whitelisted_domains.len();
                self.session
                    .settings
                    .adblock_whitelisted_domains
                    .retain(|d| d != &target);
                if self.session.settings.adblock_whitelisted_domains.len() != before {
                    self.sync_adblock_from_settings(false);
                    self.save_session();
                    self.adblock_status =
                        Some(format!("{target} retiré de la liste blanche."));
                    self.push_ui_state_all();
                }
            }
            FromUi::UpdateAdblockLists => {
                self.start_adblock_list_update(true);
            }
            FromUi::SetPrivacySettings {
                tracking_prevention,
                smartscreen_enabled,
                record_history,
                enable_native_autofill,
                enable_native_password_save,
                show_link_status_bar,
                enable_devtools,
                enable_pinch_zoom,
                https_only_mode,
                block_popups,
                enable_javascript,
                enable_swipe_navigation,
                clear_on_exit_history,
                clear_on_exit_cookies,
                clear_on_exit_cache,
            } => {
                self.session.settings.tracking_prevention = tracking_prevention;
                self.session.settings.smartscreen_enabled = smartscreen_enabled;
                self.session.settings.record_history = record_history;
                self.session.settings.enable_native_autofill = enable_native_autofill;
                self.session.settings.enable_native_password_save = enable_native_password_save;
                self.session.settings.show_link_status_bar = show_link_status_bar;
                self.session.settings.enable_devtools = enable_devtools;
                if !enable_devtools {
                    self.close_all_devtools();
                }
                self.session.settings.enable_pinch_zoom = enable_pinch_zoom;
                self.session.settings.https_only_mode = https_only_mode;
                self.session.settings.block_popups = block_popups;
                self.session.settings.enable_javascript = enable_javascript;
                self.session.settings.enable_swipe_navigation = enable_swipe_navigation;
                self.session.settings.clear_on_exit_history = clear_on_exit_history;
                self.session.settings.clear_on_exit_cookies = clear_on_exit_cookies;
                self.session.settings.clear_on_exit_cache = clear_on_exit_cache;
                self.apply_webview_settings_all();
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetToolbarPrefs {
                show_home_button,
                home_url,
                show_full_url,
                web_color_scheme,
            } => {
                self.session.settings.show_home_button = show_home_button;
                self.session.settings.home_url = normalize_home_url(&home_url);
                self.session.settings.show_full_url = show_full_url;
                self.session.settings.web_color_scheme = web_color_scheme;
                self.apply_webview_settings_all();
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetTabBehaviorPrefs {
                new_tab_position,
                close_tab_focus,
                double_click_close_tab,
                confirm_close_multiple_tabs,
                auto_open_downloads,
            } => {
                self.session.settings.new_tab_position = new_tab_position;
                self.session.settings.close_tab_focus = close_tab_focus;
                self.session.settings.double_click_close_tab = double_click_close_tab;
                self.session.settings.confirm_close_multiple_tabs = confirm_close_multiple_tabs;
                self.session.settings.auto_open_downloads = auto_open_downloads;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetAutocompletePrefs {
                bookmarks,
                history,
                open_tabs,
                search_suggestions,
            } => {
                self.session.settings.autocomplete_bookmarks = bookmarks;
                self.session.settings.autocomplete_history = history;
                self.session.settings.autocomplete_open_tabs = open_tabs;
                self.session.settings.autocomplete_search_suggestions = search_suggestions;
                if !search_suggestions {
                    self.suggest_cache.clear();
                }
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::AddSearchKeyword {
                keyword,
                name,
                url_template,
                suggest_url,
            } => {
                if let Some(entry) = normalize_search_keyword(
                    &keyword,
                    &name,
                    &url_template,
                    suggest_url.as_deref(),
                ) {
                    let list = &mut self.session.settings.search_keywords;
                    if let Some(existing) = list.iter_mut().find(|k| k.keyword == entry.keyword) {
                        *existing = entry.clone();
                        self.settings_status =
                            Some(format!("Raccourci {} mis à jour.", entry.keyword));
                    } else if list.len() < MAX_SEARCH_KEYWORDS {
                        let kw_label = entry.keyword.clone();
                        list.push(entry);
                        self.settings_status = Some(format!("Raccourci {kw_label} ajouté."));
                    } else {
                        self.settings_status = Some(format!(
                            "Limite atteinte ({MAX_SEARCH_KEYWORDS} raccourcis maximum)."
                        ));
                    }
                    self.suggest_cache.clear();
                    self.save_session();
                    self.push_ui_state_all();
                } else {
                    self.settings_status = Some(
                        "Raccourci invalide : mot-clé alphanumérique (ex. @npm) et URL http(s)://… avec {} ou %s."
                            .to_string(),
                    );
                    self.push_ui_state(win_id);
                }
            }
            FromUi::RemoveSearchKeyword { keyword } => {
                let norm = normalize_keyword_token(&keyword).unwrap_or(keyword);
                let before = self.session.settings.search_keywords.len();
                self.session
                    .settings
                    .search_keywords
                    .retain(|k| !k.keyword.eq_ignore_ascii_case(&norm));
                if self.session.settings.search_keywords.len() != before {
                    self.suggest_cache.clear();
                    self.settings_status = Some(format!("Raccourci {norm} supprimé."));
                    self.save_session();
                    self.push_ui_state_all();
                }
            }
            FromUi::ResetSearchKeywords => {
                self.session.settings.search_keywords = default_search_keywords();
                self.suggest_cache.clear();
                self.settings_status =
                    Some("Raccourcis de recherche par site réinitialisés.".to_string());
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::ExportBookmarksHtml => {
                let html = self.places.export_bookmarks_html();
                let dir = effective_downloads_dir(&self.session.settings.download_dir);
                let target = downloads::resolve_unique_download_path(&dir, "chromanion-favoris.html");
                match std::fs::write(&target, html) {
                    Ok(()) => {
                        let _ = reveal_in_folder(&target.to_string_lossy());
                        self.settings_status = Some(format!(
                            "{} favori(s) exporté(s) vers {}",
                            self.places.bookmarks.len(),
                            target.display()
                        ));
                    }
                    Err(e) => {
                        self.settings_status =
                            Some(format!("Échec de l'export des favoris : {e}"));
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::ImportBookmarksHtml { html } => {
                let count = self.places.import_bookmarks_html(&html);
                if count > 0 {
                    self.save_bookmarks();
                    self.settings_status =
                        Some(format!("{count} favori(s) importé(s) depuis le fichier HTML."));
                } else {
                    self.settings_status = Some(
                        "Aucun favori valide trouvé dans ce fichier HTML (format Netscape requis)."
                            .to_string(),
                    );
                }
                self.push_ui_state_all();
            }
            FromUi::ScanBrowserProfiles => {
                self.scan_browser_profiles_async(win_id);
            }
            FromUi::ImportFromBrowser {
                profile_id,
                custom_browser,
                custom_path,
                options,
            } => {
                let target_profile = if let Some(path_str) = custom_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let browser = custom_browser.unwrap_or(BrowserKind::Chrome);
                    match inspect_custom_profile(browser, std::path::Path::new(path_str)) {
                        Ok(p) => Some(p),
                        Err(err) => {
                            self.settings_status = Some(err);
                            self.push_ui_state(win_id);
                            None
                        }
                    }
                } else {
                    self.detected_profiles
                        .iter()
                        .find(|p| p.id == profile_id)
                        .cloned()
                        .or_else(|| {
                            let fresh = discover_browser_profiles();
                            let hit = fresh.iter().find(|p| p.id == profile_id).cloned();
                            self.detected_profiles = fresh;
                            hit
                        })
                };

                if let Some(profile) = target_profile {
                    self.start_browser_import(win_id, profile, options);
                } else if custom_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .is_none()
                {
                    self.settings_status = Some(
                        "Profil source introuvable. Cliquez sur Actualiser pour relancer la détection."
                            .to_string(),
                    );
                    self.push_ui_state(win_id);
                }
            }
            FromUi::ExportSettingsJson => {
                let dir = effective_downloads_dir(&self.session.settings.download_dir);
                let target =
                    downloads::resolve_unique_download_path(&dir, "chromanion-parametres.json");
                match serde_json::to_string_pretty(&self.session.settings)
                    .map_err(|e| e.to_string())
                    .and_then(|json| std::fs::write(&target, json).map_err(|e| e.to_string()))
                {
                    Ok(()) => {
                        let _ = reveal_in_folder(&target.to_string_lossy());
                        self.settings_status = Some(format!(
                            "Paramètres exportés vers {}",
                            target.display()
                        ));
                    }
                    Err(e) => {
                        self.settings_status =
                            Some(format!("Échec de l'export des paramètres : {e}"));
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::ImportSettingsJson { json } => {
                match serde_json::from_str::<BrowserSettings>(&json) {
                    Ok(mut imported) => {
                        imported.normalize();
                        self.session.settings = imported;
                        self.rebuild_browser_shortcuts();
                        self.sync_adblock_from_settings(true);
                        self.sync_download_dir_shared();
                        self.apply_theme_all();
                        self.apply_webview_settings_all();
                        self.resize_all_windows();
                        self.save_session();
                        self.settings_status = Some(
                            "Paramètres importés et appliqués avec succès.".to_string(),
                        );
                    }
                    Err(e) => {
                        self.settings_status =
                            Some(format!("Fichier de paramètres JSON invalide : {e}"));
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::OpenDefaultAppsSettings => {
                match open_default_apps_settings() {
                    Ok(status) => {
                        self.os_registration = status;
                        self.settings_status = Some(
                            "Chromanion enregistré dans Windows (http, https, .html, .pdf) — Paramètres « Applications par défaut » ouverts."
                                .to_string(),
                        );
                    }
                    Err(e) => self.settings_status = Some(e),
                }
                self.push_ui_state_all();
            }
            FromUi::RegisterOsAssociations => {
                match register_current_exe_in_hkcu() {
                    Ok(_) => {
                        self.os_registration = query_os_registration_status();
                        self.settings_status = Some(
                            "Associations Windows enregistrées (http, https, .html, .pdf)."
                                .to_string(),
                        );
                    }
                    Err(e) => self.settings_status = Some(e),
                }
                self.push_ui_state_all();
            }
            FromUi::UnregisterOsAssociations => {
                match unregister_from_hkcu() {
                    Ok(()) => {
                        self.os_registration = query_os_registration_status();
                        self.settings_status = Some(
                            "Enregistrement utilisateur Windows supprimé.".to_string(),
                        );
                    }
                    Err(e) => self.settings_status = Some(e),
                }
                self.push_ui_state_all();
            }
            FromUi::ClearBrowsingData {
                range,
                clear_history,
                clear_downloads,
                clear_favicons,
                clear_cookies,
                clear_cache,
                clear_site_storage,
                clear_autofill,
            } => {
                let mut local_done: Vec<&'static str> = Vec::new();
                if clear_history {
                    self.places.clear_history(range);
                    self.save_history();
                    local_done.push("historique");
                }
                if clear_downloads {
                    for id in self.downloads.clear_finished() {
                        forget_native_download(id);
                    }
                    self.save_downloads();
                    local_done.push("téléchargements");
                }
                if clear_favicons {
                    if let Ok(mut favs) = self.favicons.write() {
                        favs.clear_all();
                    }
                    for win in &mut self.session.windows {
                        for ws in &mut win.workspaces {
                            for tab in &mut ws.tabs {
                                tab.favicon_key = None;
                                tab.favicon_url = None;
                            }
                        }
                    }
                    self.save_session();
                    local_done.push("favicons");
                }

                let want_wv2 = clear_cookies || clear_cache || clear_site_storage || clear_autofill;
                if want_wv2 {
                    if let Some(shell_wv) = self.any_normal_shell_webview() {
                        let proxy = self.proxy.clone();
                        let mut parts: Vec<&'static str> = local_done.clone();
                        if clear_cookies {
                            parts.push("cookies");
                        }
                        if clear_cache {
                            parts.push("cache");
                        }
                        if clear_site_storage {
                            parts.push("stockage des sites");
                        }
                        if clear_autofill {
                            parts.push("saisie automatique");
                        }
                        let joined = parts.join(", ");
                        match clear_webview2_browsing_data(
                            shell_wv,
                            clear_cookies,
                            clear_cache,
                            clear_site_storage,
                            clear_autofill,
                            range,
                            move |res| {
                                let summary = match res {
                                    Ok(()) => format!("Données effacées : {joined}."),
                                    Err(err) => err,
                                };
                                let _ = proxy
                                    .send_event(UserEvent::BrowsingDataCleared { summary });
                            },
                        ) {
                            Ok(true) => {
                                self.settings_status =
                                    Some("Effacement des données en cours…".to_string());
                            }
                            Ok(false) => {
                                self.settings_status = if local_done.is_empty() {
                                    Some("Aucune catégorie sélectionnée.".to_string())
                                } else {
                                    Some(format!("Données effacées : {}.", local_done.join(", ")))
                                };
                            }
                            Err(err) => {
                                self.settings_status = Some(err);
                            }
                        }
                    } else {
                        self.settings_status = if local_done.is_empty() {
                            Some("Disponible uniquement dans une fenêtre normale.".to_string())
                        } else {
                            Some(format!("Données locales effacées : {}.", local_done.join(", ")))
                        };
                    }
                } else if !local_done.is_empty() {
                    self.settings_status =
                        Some(format!("Données effacées : {}.", local_done.join(", ")));
                } else {
                    self.settings_status = Some("Aucune catégorie sélectionnée.".to_string());
                }
                self.push_ui_state_all();
            }
            FromUi::OpenDataDir => {
                match open_folder_in_os(&self.data_dir) {
                    Ok(()) => self.settings_status = None,
                    Err(e) => self.settings_status = Some(e),
                }
                self.push_ui_state(win_id);
            }
            FromUi::ResetSettings => {
                self.session.settings = BrowserSettings::default();
                self.rebuild_browser_shortcuts();
                remove_custom_wallpaper_file(&self.data_dir);
                self.newtab_wallpaper_version = 0;
                self.newtab_status = None;
                self.adblock_status = None;
                self.sync_adblock_from_settings(true);
                self.sync_download_dir_shared();
                self.apply_theme_all();
                self.apply_webview_settings_all();
                self.resize_all_windows();
                self.save_session();
                self.settings_status =
                    Some("Tous les paramètres ont été réinitialisés par défaut.".to_string());
                self.push_ui_state_all();
            }
            FromUi::OpenSettings { section } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                self.settings_status = None;
                let url = match section.as_deref() {
                    Some(s) if !s.trim().is_empty() => {
                        format!("{}#{}", state::SETTINGS_URL, s.trim())
                    }
                    _ => state::SETTINGS_URL.to_string(),
                };
                let mutation = self.session.open_or_focus_internal_page(win_id, &url);
                self.resources = measure_browser_ram();
                self.apply_mutation(win_id, mutation);
            }
            FromUi::OpenClearBrowsingData => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                self.settings_status = None;
                let url = format!("{}#privacy", state::SETTINGS_URL);
                let mutation = self.session.open_or_focus_internal_page(win_id, &url);
                self.request_browser_ram_async();
                self.apply_mutation(win_id, mutation);
                self.flush_ui_state_if_pending(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionJumpSetting && window.__chromanionJumpSetting('privacy', 'clear_browsing_data');",
                    );
                }
            }
            FromUi::SetDownloadDir { path } => {
                let clean = path.trim().trim_matches('"').to_string();
                self.session.settings.download_dir = clean;
                self.sync_download_dir_shared();
                self.save_session();
                self.download_status = Some(format!(
                    "Dossier de téléchargement : {}",
                    effective_downloads_dir(&self.session.settings.download_dir).display()
                ));
                self.push_ui_state_all();
            }
            FromUi::SetDownloadAskSaveAs { ask } => {
                self.session.settings.download_ask_save_as = ask;
                self.sync_download_dir_shared();
                self.save_session();
                self.download_status = None;
                self.push_ui_state_all();
            }
            FromUi::SetBrowserShortcut { action, shortcut } => {
                match set_custom_browser_shortcut(
                    &mut self.session.settings.custom_shortcuts,
                    &action,
                    &shortcut,
                ) {
                    Ok(outcome) => {
                        self.rebuild_browser_shortcuts();
                        self.save_session();
                        self.settings_status = if outcome.applied_shortcut.is_empty() {
                            Some(format!(
                                "Raccourci désactivé pour « {} ».",
                                outcome.label
                            ))
                        } else if let Some(prev) = outcome.reassigned_from_label {
                            Some(format!(
                                "« {} » attribué à « {} » (retiré de « {} »).",
                                outcome.applied_display, outcome.label, prev
                            ))
                        } else {
                            Some(format!(
                                "« {} » attribué à « {} ».",
                                outcome.applied_display, outcome.label
                            ))
                        };
                    }
                    Err(err) => {
                        self.settings_status = Some(err);
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::ResetBrowserShortcut { action } => {
                match reset_custom_browser_shortcut(
                    &mut self.session.settings.custom_shortcuts,
                    &action,
                ) {
                    Ok(outcome) => {
                        self.rebuild_browser_shortcuts();
                        self.save_session();
                        self.settings_status = if let Some(prev) = outcome.reassigned_from_label {
                            Some(format!(
                                "Raccourci par défaut restauré pour « {} » ({}, retiré de « {} »).",
                                outcome.label,
                                if outcome.applied_display.is_empty() {
                                    "non défini"
                                } else {
                                    &outcome.applied_display
                                },
                                prev
                            ))
                        } else {
                            Some(format!(
                                "Raccourci par défaut restauré pour « {} ».",
                                outcome.label
                            ))
                        };
                    }
                    Err(err) => {
                        self.settings_status = Some(err);
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::ResetAllBrowserShortcuts => {
                let count = self.session.settings.custom_shortcuts.len();
                self.session.settings.custom_shortcuts.clear();
                self.rebuild_browser_shortcuts();
                self.save_session();
                self.settings_status = Some(if count > 0 {
                    format!(
                        "{count} raccourci{} personnalisé{} réinitialisé{} par défaut.",
                        if count > 1 { "s" } else { "" },
                        if count > 1 { "s" } else { "" },
                        if count > 1 { "s" } else { "" }
                    )
                } else {
                    "Tous les raccourcis sont déjà aux valeurs par défaut.".to_string()
                });
                self.push_ui_state_all();
            }
            FromUi::CheckAppUpdates => {
                self.start_app_update_check(true);
            }
            FromUi::DownloadAppUpdate => {
                self.start_app_update_download();
            }
            FromUi::InstallAppUpdate => {
                if self.trigger_app_update_install() {
                    return true;
                }
            }
            FromUi::SetAppUpdatePrefs {
                auto_check,
                auto_download,
            } => {
                self.session.settings.auto_check_updates = auto_check;
                self.session.settings.auto_download_updates = auto_download;
                self.save_session();
                self.push_ui_state_all();
                if auto_check {
                    self.maybe_schedule_auto_app_update();
                }
            }
            FromUi::OpenAbout => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                let mutation = self
                    .session
                    .open_or_focus_internal_page(win_id, state::ABOUT_URL);
                self.resources = measure_browser_ram();
                self.apply_mutation(win_id, mutation);
                self.maybe_check_updates_for_about_page(win_id);
            }
            FromUi::OpenReleaseNotes => {
                let url = self
                    .updater
                    .available_release
                    .as_ref()
                    .map(|r| r.release_url.clone())
                    .unwrap_or_else(releases_page_url);
                if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) {
                    let (_, m) = self.session.open_tab(win_id, ws_id, url, false);
                    self.apply_mutation(win_id, m);
                    self.push_ui_state_all();
                    self.save_session();
                }
            }
            _ => unreachable!("routed exclusively by ipc_handlers::handle_ui_command"),
        }
        false
    }
}
