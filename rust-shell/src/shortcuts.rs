//! Customizable native browser keyboard shortcuts & shared chord normalization.
//!
//! Single source of truth for:
//! - `ShortcutChord` parsing, canonicalization, Win32 VK conversion, and French display labels
//! - All customizable Chromanion native browser actions (`BROWSER_SHORTCUTS`)
//! - Conflict-safe resolution into the runtime `BrowserShortcutMap` used by WebView2
//!   `AcceleratorKeyPressed` handlers across shell, tabs, find bar, screenshot, and DevTools.

use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock};

pub type BrowserShortcutMap = Arc<RwLock<HashMap<ShortcutChord, &'static str>>>;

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

    pub fn display_string(&self) -> String {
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
        parts.push(display_key_token(&self.key));
        parts.join("+")
    }
}

pub fn display_key_token(key: &str) -> &str {
    match key {
        "Plus" => "+",
        "Minus" => "-",
        "Comma" => ",",
        "Period" => ".",
        "Space" => "Espace",
        "Up" => "↑",
        "Down" => "↓",
        "Left" => "←",
        "Right" => "→",
        "Home" => "Origine",
        "End" => "Fin",
        "PageUp" => "PgUp",
        "PageDown" => "PgDn",
        "Insert" => "Inser",
        "Delete" => "Suppr",
        "Backspace" => "Retour",
        "Escape" => "Esc",
        "Slash" => "/",
        "Semicolon" => ";",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        "Backquote" => "`",
        other => other,
    }
}

pub fn format_shortcut_display(canonical: &str) -> String {
    if canonical.trim().is_empty() {
        return String::new();
    }
    match parse_shortcut_chord(canonical) {
        Some(chord) => chord.display_string(),
        None => canonical.trim().to_string(),
    }
}

/// Validates a parsed `ShortcutChord` for safe browser/extension binding.
/// Rejects bare non-function keys (which would break typing), bare `Escape`,
/// and `Ctrl+Alt` without `Shift` (reserved for `AltGr` on AZERTY / European layouts).
pub fn validate_shortcut_chord(chord: &ShortcutChord) -> Result<(), &'static str> {
    if chord.ctrl && chord.alt && !chord.shift {
        return Err("Ctrl+Alt sans Shift est réservé à AltGr sur les claviers européens.");
    }
    let is_fn_key = is_function_key(&chord.key);
    if chord.key == "Escape" {
        if !chord.shift && !chord.ctrl && !chord.alt {
            return Err("Échap seul est réservé pour fermer les menus et boîtes de dialogue.");
        }
        return Ok(());
    }
    if !is_fn_key && !chord.ctrl && !chord.alt {
        return Err("Ajoutez Ctrl ou Alt (ou utilisez une touche F1–F12).");
    }
    Ok(())
}

fn is_function_key(key: &str) -> bool {
    key.starts_with('F')
        && key.len() >= 2
        && key[1..]
            .parse::<u8>()
            .map(|n| (1..=12).contains(&n))
            .unwrap_or(false)
}

/// Parses a shortcut chord (e.g. `"Ctrl+Shift+L"`, `"Alt+Left"`, `"Ctrl+Plus"`, `"Shift+Escape"`,
/// `"F12"`, `"Command+Shift+Y"`) into a normalized `ShortcutChord`.
/// Rejects incomplete, modifier-only, bare non-Fn, bare Escape, or AltGr-only chords.
pub fn parse_shortcut_chord(raw: &str) -> Option<ShortcutChord> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Handle trailing `+` like `"Ctrl++"` or `"Ctrl+Shift++"` cleanly before splitting on `+`.
    let (prefix_str, trailing_plus) = if trimmed.ends_with("++") {
        (&trimmed[..trimmed.len() - 1], true)
    } else {
        (trimmed, false)
    };

    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut key: Option<String> = if trailing_plus {
        Some("Plus".to_string())
    } else {
        None
    };

    for token in prefix_str
        .split('+')
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
    {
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
    let chord = ShortcutChord {
        ctrl,
        shift,
        alt,
        key,
    };
    validate_shortcut_chord(&chord).ok()?;
    Some(chord)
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
        "PLUS" | "+" | "EQUAL" | "=" | "ADD" => Some("Plus".to_string()),
        "MINUS" | "-" | "SUBTRACT" => Some("Minus".to_string()),
        "COMMA" | "," => Some("Comma".to_string()),
        "PERIOD" | "." => Some("Period".to_string()),
        "SLASH" | "/" => Some("Slash".to_string()),
        "SEMICOLON" | ";" => Some("Semicolon".to_string()),
        "BRACKETLEFT" | "[" => Some("BracketLeft".to_string()),
        "BRACKETRIGHT" | "]" => Some("BracketRight".to_string()),
        "BACKQUOTE" | "`" => Some("Backquote".to_string()),
        "SPACE" | " " | "ESPACE" => Some("Space".to_string()),
        "UP" | "ARROWUP" | "↑" => Some("Up".to_string()),
        "DOWN" | "ARROWDOWN" | "↓" => Some("Down".to_string()),
        "LEFT" | "ARROWLEFT" | "←" => Some("Left".to_string()),
        "RIGHT" | "ARROWRIGHT" | "→" => Some("Right".to_string()),
        "HOME" | "ORIGINE" => Some("Home".to_string()),
        "END" | "FIN" => Some("End".to_string()),
        "PAGEUP" | "PRIOR" | "PGUP" => Some("PageUp".to_string()),
        "PAGEDOWN" | "NEXT" | "PGDN" => Some("PageDown".to_string()),
        "INSERT" | "INSER" => Some("Insert".to_string()),
        "DELETE" | "DEL" | "SUPPR" => Some("Delete".to_string()),
        "BACKSPACE" | "RETOUR" => Some("Backspace".to_string()),
        "TAB" => Some("Tab".to_string()),
        "ESCAPE" | "ESC" | "ECHAP" | "ÉCHAP" => Some("Escape".to_string()),
        "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12" => {
            Some(upper)
        }
        _ => None,
    }
}

/// Converts a Windows Virtual-Key code to a normalized shortcut key token.
pub fn vk_to_shortcut_key(vk: u16) -> Option<String> {
    match vk {
        0x41..=0x5A => Some(((vk as u8) as char).to_string()), // A-Z
        0x30..=0x39 => Some(((vk as u8) as char).to_string()), // 0-9
        0x60..=0x69 => Some(((b'0' + (vk - 0x60) as u8) as char).to_string()), // Numpad 0-9
        0x70..=0x7B => Some(format!("F{}", vk - 0x6F)),        // F1-F12
        0xBB | 0x6B => Some("Plus".to_string()),               // VK_OEM_PLUS / VK_ADD
        0xBD | 0x6D => Some("Minus".to_string()),              // VK_OEM_MINUS / VK_SUBTRACT
        0xBC => Some("Comma".to_string()),                     // VK_OEM_COMMA
        0xBE => Some("Period".to_string()),                    // VK_OEM_PERIOD
        0xBF => Some("Slash".to_string()),                     // VK_OEM_2
        0xBA => Some("Semicolon".to_string()),                 // VK_OEM_1
        0xDB => Some("BracketLeft".to_string()),               // VK_OEM_4
        0xDD => Some("BracketRight".to_string()),              // VK_OEM_6
        0xC0 => Some("Backquote".to_string()),                 // VK_OEM_3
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
        0x08 => Some("Backspace".to_string()),
        0x09 => Some("Tab".to_string()),
        0x1B => Some("Escape".to_string()),
        _ => None,
    }
}

/// Returns `true` if `vk` is a bare modifier key (Ctrl, Shift, Alt, Win).
pub fn is_modifier_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5
    )
}

#[derive(Debug, Clone, Copy)]
pub struct BrowserShortcutSpec {
    pub action: &'static str,
    pub category: &'static str,
    pub category_label: &'static str,
    pub label: &'static str,
    /// Canonical default primary chord (or `""` when unbound by default).
    pub default_shortcut: &'static str,
    /// Secondary default aliases active while the action is not customized.
    pub default_aliases: &'static [&'static str],
}

pub const BROWSER_SHORTCUTS: &[BrowserShortcutSpec] = &[
    // --- Onglets & Espaces ---
    BrowserShortcutSpec {
        action: "command_palette",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Palette de commandes unifiée",
        default_shortcut: "Ctrl+K",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "command_palette_commands",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Palette de commandes (mode actions)",
        default_shortcut: "Ctrl+Shift+P",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "tab_search",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Rechercher un onglet ouvert",
        default_shortcut: "Ctrl+Shift+A",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "new_tab",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Nouvel onglet",
        default_shortcut: "Ctrl+T",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "close_tab",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Fermer l'onglet actif",
        default_shortcut: "Ctrl+W",
        default_aliases: &["Ctrl+F4"],
    },
    BrowserShortcutSpec {
        action: "reopen_closed_tab",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Rouvrir le dernier onglet fermé",
        default_shortcut: "Ctrl+Shift+T",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "duplicate_tab",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Dupliquer l'onglet actif",
        default_shortcut: "",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "toggle_pin_tab",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Épingler / désépingler l'onglet actif",
        default_shortcut: "",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "toggle_mute_tab",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Couper / rétablir le son de l'onglet",
        default_shortcut: "Ctrl+M",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "toggle_pip",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Picture-in-Picture (vidéo flottante)",
        default_shortcut: "Alt+P",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "toggle_media_hub",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Ouvrir / fermer le Contrôle média",
        default_shortcut: "Alt+Shift+M",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "toggle_pip",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Picture-in-Picture (incruster / quitter la vidéo)",
        default_shortcut: "Alt+P",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "toggle_media_hub",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Ouvrir le contrôleur média global (Médias en cours)",
        default_shortcut: "Alt+Shift+M",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "unload_other_tabs",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Mettre en veille les autres onglets",
        default_shortcut: "",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "next_tab",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Onglet suivant",
        default_shortcut: "Ctrl+Tab",
        default_aliases: &["Ctrl+PageDown"],
    },
    BrowserShortcutSpec {
        action: "prev_tab",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Onglet précédent",
        default_shortcut: "Ctrl+Shift+Tab",
        default_aliases: &["Ctrl+PageUp"],
    },
    BrowserShortcutSpec {
        action: "move_tab_prev",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Déplacer l'onglet vers la gauche",
        default_shortcut: "Ctrl+Shift+PageUp",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "move_tab_next",
        category: "tabs",
        category_label: "Onglets & Espaces",
        label: "Déplacer l'onglet vers la droite",
        default_shortcut: "Ctrl+Shift+PageDown",
        default_aliases: &[],
    },
    // --- Fenêtres & Affichage ---
    BrowserShortcutSpec {
        action: "toggle_split_view",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Activer / quitter la vue scindée",
        default_shortcut: "Ctrl+Shift+S",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "swap_split_panes",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Permuter les panneaux (vue scindée)",
        default_shortcut: "Ctrl+Shift+E",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "new_window",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Nouvelle fenêtre",
        default_shortcut: "Ctrl+N",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "new_private_window",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Fenêtre privée (InPrivate)",
        default_shortcut: "Ctrl+Shift+N",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "close_window",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Fermer la fenêtre",
        default_shortcut: "Ctrl+Shift+W",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "toggle_fullscreen",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Basculer en plein écran",
        default_shortcut: "F11",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "zoom_in",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Zoom avant",
        default_shortcut: "Ctrl+Plus",
        default_aliases: &["Ctrl+Shift+Plus"],
    },
    BrowserShortcutSpec {
        action: "zoom_out",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Zoom arrière",
        default_shortcut: "Ctrl+Minus",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "zoom_reset",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Réinitialiser le zoom",
        default_shortcut: "Ctrl+0",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "toggle_sidebar",
        category: "windows",
        category_label: "Fenêtres & Affichage",
        label: "Replier / déplier la barre latérale",
        default_shortcut: "Ctrl+B",
        default_aliases: &[],
    },
    // --- Barre d'adresse & Navigation ---
    BrowserShortcutSpec {
        action: "focus_omnibox",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Focus barre d'adresse",
        default_shortcut: "Ctrl+L",
        default_aliases: &["Alt+D", "F6"],
    },
    BrowserShortcutSpec {
        action: "focus_omnibox_search",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Rechercher dans la barre d'adresse",
        default_shortcut: "Ctrl+E",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "reload",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Actualiser la page",
        default_shortcut: "Ctrl+R",
        default_aliases: &["F5"],
    },
    BrowserShortcutSpec {
        action: "hard_reload",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Actualisation forcée (sans cache)",
        default_shortcut: "Ctrl+Shift+R",
        default_aliases: &["Ctrl+F5", "Shift+F5"],
    },
    BrowserShortcutSpec {
        action: "back",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Page précédente",
        default_shortcut: "Alt+Left",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "forward",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Page suivante",
        default_shortcut: "Alt+Right",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "go_home",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Page d'accueil",
        default_shortcut: "Alt+Home",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "find_in_page",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Rechercher dans la page",
        default_shortcut: "Ctrl+F",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "find_next",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Occurrence suivante",
        default_shortcut: "F3",
        default_aliases: &["Ctrl+G"],
    },
    BrowserShortcutSpec {
        action: "find_previous",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Occurrence précédente",
        default_shortcut: "Shift+F3",
        default_aliases: &["Ctrl+Shift+G"],
    },
    BrowserShortcutSpec {
        action: "open_screenshot",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Capture d'écran (zone, visible, page complète)",
        default_shortcut: "Ctrl+Shift+X",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "print_page",
        category: "navigation",
        category_label: "Barre d'adresse & Navigation",
        label: "Imprimer la page",
        default_shortcut: "Ctrl+P",
        default_aliases: &[],
    },
    // --- Outils & Développeur ---
    BrowserShortcutSpec {
        action: "open_devtools",
        category: "devtools",
        category_label: "Outils & Développeur",
        label: "Inspecteur intégré (DevTools)",
        default_shortcut: "F12",
        default_aliases: &["Ctrl+Shift+I"],
    },
    BrowserShortcutSpec {
        action: "open_devtools_console",
        category: "devtools",
        category_label: "Outils & Développeur",
        label: "Console développeur",
        default_shortcut: "Ctrl+Shift+J",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "open_devtools_picker",
        category: "devtools",
        category_label: "Outils & Développeur",
        label: "Sélecteur d'élément dans la page",
        default_shortcut: "Ctrl+Shift+C",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "view_source",
        category: "devtools",
        category_label: "Outils & Développeur",
        label: "Afficher le code source",
        default_shortcut: "Ctrl+U",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "open_task_manager",
        category: "devtools",
        category_label: "Outils & Développeur",
        label: "Gestionnaire de tâches",
        default_shortcut: "Shift+Escape",
        default_aliases: &[],
    },
    // --- Favoris, Historique & Confidentialité ---
    BrowserShortcutSpec {
        action: "bookmark_current",
        category: "library",
        category_label: "Favoris, Historique & Confidentialité",
        label: "Ajouter / modifier un favori",
        default_shortcut: "Ctrl+D",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "open_bookmarks",
        category: "library",
        category_label: "Favoris, Historique & Confidentialité",
        label: "Ouvrir les favoris",
        default_shortcut: "Ctrl+Shift+O",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "toggle_bookmarks_bar",
        category: "library",
        category_label: "Favoris, Historique & Confidentialité",
        label: "Afficher / masquer la barre de favoris",
        default_shortcut: "Ctrl+Shift+B",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "open_history",
        category: "library",
        category_label: "Favoris, Historique & Confidentialité",
        label: "Ouvrir l'historique",
        default_shortcut: "Ctrl+H",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "open_downloads",
        category: "library",
        category_label: "Favoris, Historique & Confidentialité",
        label: "Ouvrir les téléchargements",
        default_shortcut: "Ctrl+J",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "open_passwords",
        category: "library",
        category_label: "Favoris, Historique & Confidentialité",
        label: "Ouvrir les mots de passe",
        default_shortcut: "",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "open_clear_browsing_data",
        category: "library",
        category_label: "Favoris, Historique & Confidentialité",
        label: "Effacer les données de navigation",
        default_shortcut: "Ctrl+Shift+Delete",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "open_settings",
        category: "library",
        category_label: "Favoris, Historique & Confidentialité",
        label: "Ouvrir les paramètres",
        default_shortcut: "Ctrl+Comma",
        default_aliases: &[],
    },
    // --- Extensions ---
    BrowserShortcutSpec {
        action: "ext_open_popup",
        category: "extensions",
        category_label: "Extensions",
        label: "Ouvrir la popup d'extension",
        default_shortcut: "Ctrl+Shift+Y",
        default_aliases: &[],
    },
    BrowserShortcutSpec {
        action: "ext_autofill_login",
        category: "extensions",
        category_label: "Extensions",
        label: "Remplissage auto (Bitwarden / extension)",
        default_shortcut: "Ctrl+Shift+L",
        default_aliases: &[],
    },
];

/// Fixed tab-index shortcuts (`Ctrl+1..8`, `Ctrl+9`) added at lowest priority so any
/// custom browser shortcut assigned to `Ctrl+1..9` cleanly overrides them.
const FIXED_TAB_INDEX_SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+1", "tab_1"),
    ("Ctrl+2", "tab_2"),
    ("Ctrl+3", "tab_3"),
    ("Ctrl+4", "tab_4"),
    ("Ctrl+5", "tab_5"),
    ("Ctrl+6", "tab_6"),
    ("Ctrl+7", "tab_7"),
    ("Ctrl+8", "tab_8"),
    ("Ctrl+9", "tab_last"),
];

pub fn find_browser_shortcut_spec(action: &str) -> Option<&'static BrowserShortcutSpec> {
    BROWSER_SHORTCUTS.iter().find(|s| s.action == action)
}

/// Returns the effective primary shortcut for `spec` given user overrides.
pub fn effective_primary_shortcut<'a>(
    spec: &'static BrowserShortcutSpec,
    custom_shortcuts: &'a BTreeMap<String, String>,
) -> &'a str {
    match custom_shortcuts.get(spec.action) {
        Some(custom) => custom.as_str(),
        None => spec.default_shortcut,
    }
}

/// Cleans and normalizes `custom_shortcuts` loaded from `session.json` or an imported JSON file:
/// - Drops unknown action IDs
/// - Drops entries that match the action's default shortcut verbatim
/// - Normalizes non-empty chords via `parse_shortcut_chord` (dropping invalid ones)
/// - Deduplicates conflicting custom chords (first action in `BROWSER_SHORTCUTS` order wins)
pub fn normalize_custom_shortcuts(custom_shortcuts: &mut BTreeMap<String, String>) {
    let mut cleaned = BTreeMap::new();
    let mut seen_chords: HashMap<ShortcutChord, &'static str> = HashMap::new();

    for spec in BROWSER_SHORTCUTS {
        let Some(raw) = custom_shortcuts.get(spec.action) else {
            continue;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            if !spec.default_shortcut.is_empty() {
                cleaned.insert(spec.action.to_string(), String::new());
            }
            continue;
        }
        let Some(chord) = parse_shortcut_chord(trimmed) else {
            continue;
        };
        let canonical = chord.canonical_string();
        if canonical == spec.default_shortcut {
            // Identical to default -> store cleanly as default (no override needed)
            continue;
        }
        if seen_chords.contains_key(&chord) {
            continue;
        }
        seen_chords.insert(chord, spec.action);
        cleaned.insert(spec.action.to_string(), canonical);
    }

    *custom_shortcuts = cleaned;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutUpdateOutcome {
    pub action: &'static str,
    pub label: &'static str,
    pub applied_shortcut: String,
    pub applied_display: String,
    /// If another native action previously owned this chord as its primary shortcut and was unbound.
    pub reassigned_from_label: Option<&'static str>,
}

/// Updates or unbinds a native browser shortcut in `custom_shortcuts`.
/// - `raw_shortcut == ""` explicitly unbinds the action (or removes the override if its default is `""`).
/// - If the chord equals the action's own default, removes the custom override.
/// - If another native action currently owns this chord as its effective primary shortcut,
///   automatically unbinds that other action so bindings never conflict silently.
pub fn set_custom_browser_shortcut(
    custom_shortcuts: &mut BTreeMap<String, String>,
    action: &str,
    raw_shortcut: &str,
) -> Result<ShortcutUpdateOutcome, String> {
    let Some(spec) = find_browser_shortcut_spec(action) else {
        return Err(format!("Action de raccourci inconnue : {action}"));
    };

    let trimmed = raw_shortcut.trim();
    if trimmed.is_empty() {
        if spec.default_shortcut.is_empty() {
            custom_shortcuts.remove(spec.action);
        } else {
            custom_shortcuts.insert(spec.action.to_string(), String::new());
        }
        return Ok(ShortcutUpdateOutcome {
            action: spec.action,
            label: spec.label,
            applied_shortcut: String::new(),
            applied_display: String::new(),
            reassigned_from_label: None,
        });
    }

    let chord = parse_shortcut_chord(trimmed).ok_or_else(|| {
        "Raccourci invalide : utilisez Ctrl ou Alt + une touche, ou une touche F1–F12 (Ctrl+Alt seul est réservé à AltGr).".to_string()
    })?;
    let canonical = chord.canonical_string();

    // Detect & cleanly resolve primary conflict with another native browser action.
    let mut reassigned_from_label = None;
    for other in BROWSER_SHORTCUTS {
        if other.action == spec.action {
            continue;
        }
        let other_eff = effective_primary_shortcut(other, custom_shortcuts);
        if other_eff == canonical {
            reassigned_from_label = Some(other.label);
            if other.default_shortcut.is_empty() {
                custom_shortcuts.remove(other.action);
            } else {
                custom_shortcuts.insert(other.action.to_string(), String::new());
            }
        }
    }

    if canonical == spec.default_shortcut {
        custom_shortcuts.remove(spec.action);
    } else {
        custom_shortcuts.insert(spec.action.to_string(), canonical.clone());
    }

    Ok(ShortcutUpdateOutcome {
        action: spec.action,
        label: spec.label,
        applied_display: chord.display_string(),
        applied_shortcut: canonical,
        reassigned_from_label,
    })
}

/// Resets a single native browser shortcut back to its built-in default.
/// If another action had stolen this action's default chord as a custom binding, unbinds the thief
/// so the restored default is guaranteed active.
pub fn reset_custom_browser_shortcut(
    custom_shortcuts: &mut BTreeMap<String, String>,
    action: &str,
) -> Result<ShortcutUpdateOutcome, String> {
    let Some(spec) = find_browser_shortcut_spec(action) else {
        return Err(format!("Action de raccourci inconnue : {action}"));
    };

    let mut reassigned_from_label = None;
    if !spec.default_shortcut.is_empty() {
        for other in BROWSER_SHORTCUTS {
            if other.action == spec.action {
                continue;
            }
            if effective_primary_shortcut(other, custom_shortcuts) == spec.default_shortcut {
                reassigned_from_label = Some(other.label);
                if other.default_shortcut.is_empty() {
                    custom_shortcuts.remove(other.action);
                } else {
                    custom_shortcuts.insert(other.action.to_string(), String::new());
                }
            }
        }
    }

    custom_shortcuts.remove(spec.action);

    Ok(ShortcutUpdateOutcome {
        action: spec.action,
        label: spec.label,
        applied_shortcut: spec.default_shortcut.to_string(),
        applied_display: format_shortcut_display(spec.default_shortcut),
        reassigned_from_label,
    })
}

/// Builds the fast runtime `HashMap<ShortcutChord, &'static str>` for WebView2 `AcceleratorKeyPressed`.
///
/// Precedence order:
/// 1. User-customized native browser shortcuts (always win)
/// 2. Default primary shortcuts for non-customized actions
/// 3. Default secondary aliases for non-customized actions (e.g. `F5`, `Ctrl+F4`, `Alt+D`, `F6`)
/// 4. Fixed tab-index shortcuts (`Ctrl+1..8`, `Ctrl+9`) unless overridden above
pub fn build_browser_shortcut_map(
    custom_shortcuts: &BTreeMap<String, String>,
) -> HashMap<ShortcutChord, &'static str> {
    let mut map: HashMap<ShortcutChord, &'static str> = HashMap::with_capacity(80);

    // Phase 1: Custom bindings
    for spec in BROWSER_SHORTCUTS {
        if let Some(custom) = custom_shortcuts.get(spec.action) {
            if !custom.is_empty() {
                if let Some(chord) = parse_shortcut_chord(custom) {
                    map.entry(chord).or_insert(spec.action);
                }
            }
        }
    }

    // Phase 2: Default primary bindings (only for non-customized actions)
    for spec in BROWSER_SHORTCUTS {
        if custom_shortcuts.contains_key(spec.action) || spec.default_shortcut.is_empty() {
            continue;
        }
        if let Some(chord) = parse_shortcut_chord(spec.default_shortcut) {
            map.entry(chord).or_insert(spec.action);
        }
    }

    // Phase 3: Default secondary aliases (only for non-customized actions)
    for spec in BROWSER_SHORTCUTS {
        if custom_shortcuts.contains_key(spec.action) {
            continue;
        }
        for alias in spec.default_aliases {
            if let Some(chord) = parse_shortcut_chord(alias) {
                map.entry(chord).or_insert(spec.action);
            }
        }
    }

    // Phase 4: Fixed tab-index shortcuts (Ctrl+1..9) unless claimed above
    for (chord_str, action) in FIXED_TAB_INDEX_SHORTCUTS {
        if let Some(chord) = parse_shortcut_chord(chord_str) {
            map.entry(chord).or_insert(*action);
        }
    }

    map
}

#[derive(Debug, Clone, Serialize)]
pub struct UiBrowserShortcut {
    pub action: &'static str,
    pub category: &'static str,
    pub category_label: &'static str,
    pub label: &'static str,
    pub shortcut: String,
    pub display: String,
    pub default_shortcut: &'static str,
    pub default_display: String,
    pub active_aliases: Vec<String>,
    pub active_aliases_display: Vec<String>,
    pub is_custom: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadowed_by_extension: Option<String>,
}

/// Builds the full UI list of customizable native browser shortcuts for `UiSnapshot`,
/// including which secondary aliases are actually active and whether an enabled extension
/// command currently shadows the primary chord.
pub fn build_ui_browser_shortcuts(
    custom_shortcuts: &BTreeMap<String, String>,
    ext_chord_owners: &HashMap<ShortcutChord, String>,
) -> Vec<UiBrowserShortcut> {
    let resolved_map = build_browser_shortcut_map(custom_shortcuts);
    let mut out = Vec::with_capacity(BROWSER_SHORTCUTS.len());

    for spec in BROWSER_SHORTCUTS {
        let is_custom = custom_shortcuts.contains_key(spec.action);
        let eff_str = effective_primary_shortcut(spec, custom_shortcuts);
        let parsed_primary = parse_shortcut_chord(eff_str);
        let shadowed_by_extension = parsed_primary
            .as_ref()
            .and_then(|c| ext_chord_owners.get(c).cloned());

        let mut active_aliases = Vec::new();
        let mut active_aliases_display = Vec::new();
        if !is_custom {
            for alias in spec.default_aliases {
                // Skip AZERTY shift-plus internal duplicate from noisy UI display
                if *alias == "Ctrl+Shift+Plus" {
                    continue;
                }
                if let Some(chord) = parse_shortcut_chord(alias) {
                    if resolved_map.get(&chord) == Some(&spec.action) {
                        active_aliases.push(chord.canonical_string());
                        active_aliases_display.push(chord.display_string());
                    }
                }
            }
        }

        out.push(UiBrowserShortcut {
            action: spec.action,
            category: spec.category,
            category_label: spec.category_label,
            label: spec.label,
            shortcut: eff_str.to_string(),
            display: format_shortcut_display(eff_str),
            default_shortcut: spec.default_shortcut,
            default_display: format_shortcut_display(spec.default_shortcut),
            active_aliases,
            active_aliases_display,
            is_custom,
            shadowed_by_extension,
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_native_and_extension_chords_safely() {
        assert_eq!(normalize_command_shortcut("ctrl+t").as_deref(), Some("Ctrl+T"));
        assert_eq!(normalize_command_shortcut("Ctrl++").as_deref(), Some("Ctrl+Plus"));
        assert_eq!(normalize_command_shortcut("Ctrl+-").as_deref(), Some("Ctrl+Minus"));
        assert_eq!(normalize_command_shortcut("Ctrl+,").as_deref(), Some("Ctrl+Comma"));
        assert_eq!(
            normalize_command_shortcut("Shift+Esc").as_deref(),
            Some("Shift+Escape")
        );
        assert_eq!(
            normalize_command_shortcut("Alt+ArrowLeft").as_deref(),
            Some("Alt+Left")
        );
        assert_eq!(normalize_command_shortcut("F12").as_deref(), Some("F12"));
        assert_eq!(normalize_command_shortcut("Shift+F3").as_deref(), Some("Shift+F3"));
        // Reject unsafe/incomplete chords
        assert_eq!(normalize_command_shortcut("A"), None);
        assert_eq!(normalize_command_shortcut("Shift+A"), None);
        assert_eq!(normalize_command_shortcut("Escape"), None);
        assert_eq!(normalize_command_shortcut("Ctrl+Alt+E"), None); // AltGr protected
        assert_eq!(
            normalize_command_shortcut("Ctrl+Alt+Shift+E").as_deref(),
            Some("Ctrl+Alt+Shift+E")
        );

        assert_eq!(format_shortcut_display("Ctrl+Plus"), "Ctrl++");
        assert_eq!(format_shortcut_display("Ctrl+Comma"), "Ctrl+,");
        assert_eq!(format_shortcut_display("Alt+Left"), "Alt+←");
        assert_eq!(format_shortcut_display("Shift+Escape"), "Shift+Esc");
        assert_eq!(format_shortcut_display("Ctrl+Shift+Delete"), "Ctrl+Shift+Suppr");
    }

    #[test]
    fn default_shortcut_map_contains_no_primary_collisions() {
        let map = build_browser_shortcut_map(&BTreeMap::new());
        for spec in BROWSER_SHORTCUTS {
            if spec.default_shortcut.is_empty() {
                continue;
            }
            let chord = parse_shortcut_chord(spec.default_shortcut)
                .unwrap_or_else(|| panic!("invalid default shortcut for {}", spec.action));
            assert_eq!(
                map.get(&chord),
                Some(&spec.action),
                "default chord {} should map to {}",
                spec.default_shortcut,
                spec.action
            );
        }
        // Secondary aliases work by default
        assert_eq!(
            map.get(&parse_shortcut_chord("F5").unwrap()),
            Some(&"reload")
        );
        assert_eq!(
            map.get(&parse_shortcut_chord("Ctrl+F4").unwrap()),
            Some(&"close_tab")
        );
        assert_eq!(
            map.get(&parse_shortcut_chord("Ctrl+Shift+I").unwrap()),
            Some(&"open_devtools")
        );
        assert_eq!(
            map.get(&parse_shortcut_chord("Ctrl+1").unwrap()),
            Some(&"tab_1")
        );
    }

    #[test]
    fn custom_shortcut_remaps_resolves_conflicts_unbinds_and_resets() {
        let mut custom = BTreeMap::new();

        // Remap `new_tab` to `Alt+T`
        let res = set_custom_browser_shortcut(&mut custom, "new_tab", "alt+t").unwrap();
        assert_eq!(res.applied_shortcut, "Alt+T");
        assert_eq!(res.reassigned_from_label, None);

        let map = build_browser_shortcut_map(&custom);
        assert_eq!(
            map.get(&parse_shortcut_chord("Alt+T").unwrap()),
            Some(&"new_tab")
        );
        // Old default Ctrl+T is released!
        assert_eq!(map.get(&parse_shortcut_chord("Ctrl+T").unwrap()), None);

        // Assign `Ctrl+H` (default of `open_history`) to `duplicate_tab` -> resolves conflict
        let res2 = set_custom_browser_shortcut(&mut custom, "duplicate_tab", "Ctrl+H").unwrap();
        assert_eq!(res2.applied_shortcut, "Ctrl+H");
        assert_eq!(res2.reassigned_from_label, Some("Ouvrir l'historique"));
        assert_eq!(custom.get("open_history").map(String::as_str), Some(""));

        let map2 = build_browser_shortcut_map(&custom);
        assert_eq!(
            map2.get(&parse_shortcut_chord("Ctrl+H").unwrap()),
            Some(&"duplicate_tab")
        );

        // Custom binding overriding a secondary alias (`F5`) steals `F5` without breaking `reload`'s `Ctrl+R`
        set_custom_browser_shortcut(&mut custom, "unload_other_tabs", "F5").unwrap();
        let map3 = build_browser_shortcut_map(&custom);
        assert_eq!(
            map3.get(&parse_shortcut_chord("F5").unwrap()),
            Some(&"unload_other_tabs")
        );
        assert_eq!(
            map3.get(&parse_shortcut_chord("Ctrl+R").unwrap()),
            Some(&"reload")
        );

        // Unbinding `reload` releases BOTH `Ctrl+R` and `F5`
        set_custom_browser_shortcut(&mut custom, "reload", "").unwrap();
        let map4 = build_browser_shortcut_map(&custom);
        assert_eq!(map4.get(&parse_shortcut_chord("Ctrl+R").unwrap()), None);

        // Resetting `open_history` restores `Ctrl+H` and unbinds `duplicate_tab`
        let res3 = reset_custom_browser_shortcut(&mut custom, "open_history").unwrap();
        assert_eq!(res3.applied_shortcut, "Ctrl+H");
        assert_eq!(res3.reassigned_from_label, Some("Dupliquer l'onglet actif"));
        assert!(!custom.contains_key("open_history"));
        assert!(!custom.contains_key("duplicate_tab")); // its default is ""
    }

    #[test]
    fn normalize_custom_shortcuts_cleans_invalid_and_redundant_entries() {
        let mut custom = BTreeMap::new();
        custom.insert("unknown_action".to_string(), "Ctrl+Q".to_string());
        custom.insert("new_tab".to_string(), "ctrl+t".to_string()); // redundant (same as default)
        custom.insert("close_tab".to_string(), "invalid_key".to_string()); // invalid
        custom.insert("reload".to_string(), "alt+r".to_string()); // valid custom
        custom.insert("duplicate_tab".to_string(), "".to_string()); // redundant (default is "")
        custom.insert("open_history".to_string(), "".to_string()); // valid explicit unbind

        normalize_custom_shortcuts(&mut custom);

        assert!(!custom.contains_key("unknown_action"));
        assert!(!custom.contains_key("new_tab"));
        assert!(!custom.contains_key("close_tab"));
        assert_eq!(custom.get("reload").map(String::as_str), Some("Alt+R"));
        assert!(!custom.contains_key("duplicate_tab"));
        assert_eq!(custom.get("open_history").map(String::as_str), Some(""));
    }
}
