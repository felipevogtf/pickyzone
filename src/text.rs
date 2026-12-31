//! Every string the user sees, in Spanish and in English.

use std::sync::{Mutex, PoisonError};

use windows::Win32::Globalization::GetUserDefaultUILanguage;

use crate::settings::{self, Language};

pub struct Text {
    /// The title of the window people pick in their call.
    pub shared_window: &'static str,
    pub zones: [&'static str; 3],
    /// The only zone there is, when it is the monitor or a 16:9 part of it.
    pub whole_screen: &'static str,
    pub widescreen_zone: &'static str,
    pub selector_help: &'static str,
    pub stop_help: &'static str,
    /// Next to the size of a zone that cannot be shared.
    pub too_small: &'static str,
    pub pause: &'static str,
    pub resume: &'static str,
    pub change_zone: &'static str,
    pub move_zone: &'static str,
    pub stop: &'static str,
    pub share_hint: &'static str,
    pub choose_zone: &'static str,
    pub start_with_windows: &'static str,
    pub exit: &'static str,
    /// The title of the settings panel, and its entry in the menu.
    pub settings: &'static str,
    pub settings_window: &'static str,
    pub language: &'static str,
    pub automatic: &'static str,
    /// What the automatic language is.
    pub automatic_hint: &'static str,
    pub change: &'static str,
    pub cancel: &'static str,
    pub press_keys: &'static str,
    /// Why a combination was not saved.
    pub needs_modifier: &'static str,
    /// The combination is typed or used in every app.
    pub everyday: &'static str,
    pub used_by_other_action: &'static str,
    pub used_by_other_app: &'static str,
    /// Windows does not let the app start with it.
    pub turned_off: &'static str,
    /// In these, `{keys}` is a shortcut.
    pub welcome: &'static str,
    pub shortcut_taken: &'static str,
    /// `{old}` is the shortcut that goes on working.
    pub shortcut_kept: &'static str,
    pub share_failed: &'static str,
    pub pause_taken: &'static str,
    pub rotated: &'static str,
    pub monitor_changed: &'static str,
}

const SPANISH: Text = Text {
    shared_window: "Zona compartida",
    zones: ["Izquierda", "Centro", "Derecha"],
    whole_screen: "Toda la pantalla",
    widescreen_zone: "Zona 16:9",
    selector_help: "Arrastra para elegir otra zona · Enter para confirmar · Esc para salir",
    stop_help: "Supr para dejar de compartir",
    too_small: "Muy pequeña",
    pause: "Pausar",
    resume: "Reanudar",
    change_zone: "Cambiar zona",
    move_zone: "Mantén apretado para mover la zona",
    stop: "Dejar de compartir",
    share_hint: "En tu llamada, comparte la ventana «Zona compartida»",
    choose_zone: "Elegir zona",
    start_with_windows: "Iniciar con Windows",
    exit: "Salir",
    settings: "Ajustes",
    settings_window: "Ajustes de PickyZone",
    language: "Idioma",
    automatic: "Automático",
    automatic_hint: "Sigue a Windows: español o inglés.",
    change: "Cambiar",
    cancel: "Cancelar",
    press_keys: "Presiona la combinación…",
    needs_modifier: "Usa Ctrl, Alt o Win con otra tecla",
    everyday: "Se usa al escribir o en otras apps",
    used_by_other_action: "Ya la usas para la otra acción",
    used_by_other_app: "Otra app usa esa combinación",
    turned_off: "Actívalo en la Configuración de Windows",
    welcome: "PickyZone está en la bandeja. Presiona {keys} para elegir una zona.",
    shortcut_taken: "Otra app usa {keys}. Puedes elegir otro atajo en los ajustes de PickyZone.",
    shortcut_kept: "Otra app usa {keys}. Sigue funcionando {old}.",
    share_failed: "No se pudo compartir la zona.",
    pause_taken: "Otra app usa {keys}. Para pausar, usa el botón junto a la zona.",
    rotated: "Todavía no se puede compartir desde un monitor girado.",
    monitor_changed: "Se dejó de compartir porque el monitor cambió.",
};

const ENGLISH: Text = Text {
    shared_window: "Shared zone",
    zones: ["Left", "Center", "Right"],
    whole_screen: "Whole screen",
    widescreen_zone: "16:9 zone",
    selector_help: "Drag to pick another zone · Enter to confirm · Esc to exit",
    stop_help: "Del to stop sharing",
    too_small: "Too small",
    pause: "Pause",
    resume: "Resume",
    change_zone: "Change zone",
    move_zone: "Hold to move the zone",
    stop: "Stop sharing",
    share_hint: "In your call, share the window “Shared zone”",
    choose_zone: "Choose zone",
    start_with_windows: "Start with Windows",
    exit: "Exit",
    settings: "Settings",
    settings_window: "PickyZone settings",
    language: "Language",
    automatic: "Automatic",
    automatic_hint: "Follows Windows: Spanish or English.",
    change: "Change",
    cancel: "Cancel",
    press_keys: "Press the keys…",
    needs_modifier: "Use Ctrl, Alt or Win plus a key",
    everyday: "Used for typing or by other apps",
    used_by_other_action: "The other action already uses it",
    used_by_other_app: "Another app uses those keys",
    turned_off: "Turn it on in Windows Settings",
    welcome: "PickyZone is in the tray. Press {keys} to choose a zone.",
    shortcut_taken:
        "Another app uses {keys}. You can choose another shortcut in the settings of PickyZone.",
    shortcut_kept: "Another app uses {keys}. {old} goes on working.",
    share_failed: "Could not share the zone.",
    pause_taken: "Another app uses {keys}. To pause, use the button next to the zone.",
    rotated: "Sharing from a rotated monitor is not possible yet.",
    monitor_changed: "Sharing stopped because the monitor changed.",
};

/// The language of the settings, read again only after `reload`.
static CHOSEN: Mutex<Option<Language>> = Mutex::new(None);

pub fn strings() -> &'static Text {
    let chosen = *CHOSEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(settings::language);
    in_language(chosen)
}

/// Makes the next `strings` read the settings again.
pub fn reload() {
    *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn in_language(chosen: Language) -> &'static Text {
    // The low ten bits say the language, without the country.
    const PRIMARY_LANGUAGE: u16 = 0x3ff;
    const LANG_SPANISH: u16 = 0x0a;
    let spanish = match chosen {
        Language::Spanish => true,
        Language::English => false,
        Language::Automatic => {
            let windows = unsafe { GetUserDefaultUILanguage() };
            windows & PRIMARY_LANGUAGE == LANG_SPANISH
        }
    };
    if spanish {
        &SPANISH
    } else {
        &ENGLISH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_language_wins_over_the_one_of_windows() {
        assert_eq!(in_language(Language::Spanish).exit, SPANISH.exit);
        assert_eq!(in_language(Language::English).exit, ENGLISH.exit);
    }

    #[test]
    fn the_hint_names_the_window_as_it_is_called() {
        for text in [SPANISH, ENGLISH] {
            assert!(text.share_hint.contains(text.shared_window));
        }
    }
}
