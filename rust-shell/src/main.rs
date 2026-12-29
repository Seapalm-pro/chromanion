#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod context_menu;
mod devtools;
mod downloads;
mod extensions;
mod favicons;
mod find_in_page;
mod importer;
mod ipc;
mod media;
mod os_integration;
mod passwords;
mod places;
mod resources;
mod runtime;
mod screenshot;
mod search_suggest;
mod shortcuts;
mod site_info;
mod state;
mod tab_drag_ghost;
mod theme;
mod updater;
mod webview_settings;

fn main() -> wry::Result<()> {
    runtime::run()
}
