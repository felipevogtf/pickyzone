//! Every string the user sees, in Spanish and in English.

use windows::Win32::Globalization::GetUserDefaultUILanguage;

pub struct Text {
    /// The title of the window people pick in their call.
    pub shared_window: &'static str,
    pub zones: [&'static str; 3],
    pub full_screen: &'static str,
    pub selector_help: &'static str,
    pub stop_help: &'static str,
    pub pause: &'static str,
    pub resume: &'static str,
    pub change_zone: &'static str,
    pub stop: &'static str,
    pub share_hint: &'static str,
}

const SPANISH: Text = Text {
    shared_window: "Zona compartida",
    zones: ["Izquierda", "Centro", "Derecha"],
    full_screen: "Pantalla completa",
    selector_help: "Arrastra para elegir otra zona · Enter para confirmar · Esc para salir",
    stop_help: "Supr para dejar de compartir",
    pause: "Pausar  Win+Shift+X",
    resume: "Reanudar  Win+Shift+X",
    change_zone: "Cambiar zona  Win+Shift+Z",
    stop: "Dejar de compartir",
    share_hint: "En tu llamada, comparte la ventana «Zona compartida»",
};

const ENGLISH: Text = Text {
    shared_window: "Shared zone",
    zones: ["Left", "Center", "Right"],
    full_screen: "Full screen",
    selector_help: "Drag to pick another zone · Enter to confirm · Esc to exit",
    stop_help: "Del to stop sharing",
    pause: "Pause  Win+Shift+X",
    resume: "Resume  Win+Shift+X",
    change_zone: "Change zone  Win+Shift+Z",
    stop: "Stop sharing",
    share_hint: "In your call, share the window “Shared zone”",
};

pub fn strings() -> &'static Text {
    // The low ten bits say the language, without the country.
    const PRIMARY_LANGUAGE: u16 = 0x3ff;
    const LANG_SPANISH: u16 = 0x0a;
    if unsafe { GetUserDefaultUILanguage() } & PRIMARY_LANGUAGE == LANG_SPANISH {
        &SPANISH
    } else {
        &ENGLISH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_names_the_window_as_it_is_called() {
        for text in [SPANISH, ENGLISH] {
            assert!(text.share_hint.contains(text.shared_window));
        }
    }
}
