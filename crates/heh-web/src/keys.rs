//! Names of keycodes, the picker's groups, and browser key codes.

use heh_protocol::keycode::{self, media, system, Keycode, LayerOp};

/// `(HID usage, KeyboardEvent.code, legend)`
const KEYS: &[(u8, &str, &str)] = &[
    (0x29, "Escape", "Esc"),
    (0x3A, "F1", "F1"),
    (0x3B, "F2", "F2"),
    (0x3C, "F3", "F3"),
    (0x3D, "F4", "F4"),
    (0x3E, "F5", "F5"),
    (0x3F, "F6", "F6"),
    (0x40, "F7", "F7"),
    (0x41, "F8", "F8"),
    (0x42, "F9", "F9"),
    (0x43, "F10", "F10"),
    (0x44, "F11", "F11"),
    (0x45, "F12", "F12"),
    (0x35, "Backquote", "`"),
    (0x1E, "Digit1", "1"),
    (0x1F, "Digit2", "2"),
    (0x20, "Digit3", "3"),
    (0x21, "Digit4", "4"),
    (0x22, "Digit5", "5"),
    (0x23, "Digit6", "6"),
    (0x24, "Digit7", "7"),
    (0x25, "Digit8", "8"),
    (0x26, "Digit9", "9"),
    (0x27, "Digit0", "0"),
    (0x2D, "Minus", "-"),
    (0x2E, "Equal", "="),
    (0x2A, "Backspace", "Backspace"),
    (0x2B, "Tab", "Tab"),
    (0x14, "KeyQ", "Q"),
    (0x1A, "KeyW", "W"),
    (0x08, "KeyE", "E"),
    (0x15, "KeyR", "R"),
    (0x17, "KeyT", "T"),
    (0x1C, "KeyY", "Y"),
    (0x18, "KeyU", "U"),
    (0x0C, "KeyI", "I"),
    (0x12, "KeyO", "O"),
    (0x13, "KeyP", "P"),
    (0x2F, "BracketLeft", "["),
    (0x30, "BracketRight", "]"),
    (0x31, "Backslash", "\\"),
    (0x32, "IntlHash", "ISO #"),
    (0x39, "CapsLock", "Caps"),
    (0x04, "KeyA", "A"),
    (0x16, "KeyS", "S"),
    (0x07, "KeyD", "D"),
    (0x09, "KeyF", "F"),
    (0x0A, "KeyG", "G"),
    (0x0B, "KeyH", "H"),
    (0x0D, "KeyJ", "J"),
    (0x0E, "KeyK", "K"),
    (0x0F, "KeyL", "L"),
    (0x33, "Semicolon", ";"),
    (0x34, "Quote", "'"),
    (0x28, "Enter", "Enter"),
    (0xE1, "ShiftLeft", "L Shift"),
    (0x64, "IntlBackslash", "ISO \\"),
    (0x1D, "KeyZ", "Z"),
    (0x1B, "KeyX", "X"),
    (0x06, "KeyC", "C"),
    (0x19, "KeyV", "V"),
    (0x05, "KeyB", "B"),
    (0x11, "KeyN", "N"),
    (0x10, "KeyM", "M"),
    (0x36, "Comma", ","),
    (0x37, "Period", "."),
    (0x38, "Slash", "/"),
    (0xE5, "ShiftRight", "R Shift"),
    (0xE0, "ControlLeft", "L Ctrl"),
    (0xE3, "MetaLeft", "L Win"),
    (0xE2, "AltLeft", "L Alt"),
    (0x2C, "Space", "Space"),
    (0xE6, "AltRight", "R Alt"),
    (0xE7, "MetaRight", "R Win"),
    (0x65, "ContextMenu", "Menu"),
    (0xE4, "ControlRight", "R Ctrl"),
    (0x46, "PrintScreen", "PrtSc"),
    (0x47, "ScrollLock", "ScrLk"),
    (0x48, "Pause", "Pause"),
    (0x49, "Insert", "Ins"),
    (0x4A, "Home", "Home"),
    (0x4B, "PageUp", "PgUp"),
    (0x4C, "Delete", "Del"),
    (0x4D, "End", "End"),
    (0x4E, "PageDown", "PgDn"),
    (0x52, "ArrowUp", "Up"),
    (0x50, "ArrowLeft", "Left"),
    (0x51, "ArrowDown", "Down"),
    (0x4F, "ArrowRight", "Right"),
    (0x53, "NumLock", "Num"),
    (0x54, "NumpadDivide", "Num /"),
    (0x55, "NumpadMultiply", "Num *"),
    (0x56, "NumpadSubtract", "Num -"),
    (0x57, "NumpadAdd", "Num +"),
    (0x58, "NumpadEnter", "Num Ent"),
    (0x59, "Numpad1", "Num 1"),
    (0x5A, "Numpad2", "Num 2"),
    (0x5B, "Numpad3", "Num 3"),
    (0x5C, "Numpad4", "Num 4"),
    (0x5D, "Numpad5", "Num 5"),
    (0x5E, "Numpad6", "Num 6"),
    (0x5F, "Numpad7", "Num 7"),
    (0x60, "Numpad8", "Num 8"),
    (0x61, "Numpad9", "Num 9"),
    (0x62, "Numpad0", "Num 0"),
    (0x63, "NumpadDecimal", "Num ."),
    (0x68, "F13", "F13"),
    (0x69, "F14", "F14"),
    (0x6A, "F15", "F15"),
    (0x6B, "F16", "F16"),
    (0x6C, "F17", "F17"),
    (0x6D, "F18", "F18"),
    (0x6E, "F19", "F19"),
    (0x6F, "F20", "F20"),
    (0x70, "F21", "F21"),
    (0x71, "F22", "F22"),
    (0x72, "F23", "F23"),
    (0x73, "F24", "F24"),
];

const OTHERS: &[(u16, &str)] = &[
    (media::MUTE, "Mute"),
    (media::VOL_DOWN, "Vol -"),
    (media::VOL_UP, "Vol +"),
    (media::PLAY, "Play"),
    (media::PREV, "Prev"),
    (media::NEXT, "Next"),
    (media::STOP, "Stop"),
    (media::BRIGHT_DOWN, "Screen -"),
    (media::BRIGHT_UP, "Screen +"),
    (media::CALC, "Calc"),
    (media::BROWSER, "Browser"),
    (media::MAIL, "Mail"),
    (system::LED_TOGGLE, "Light on/off"),
    (system::LED_NEXT, "Next effect"),
    (system::LED_PREV, "Prev effect"),
    (system::LED_BRIGHTER, "Brighter"),
    (system::LED_DIMMER, "Dimmer"),
    (system::LED_FASTER, "Faster"),
    (system::LED_SLOWER, "Slower"),
    (system::LED_HUE, "Next hue"),
    (system::GLOW_TOGGLE, "Glow on/off"),
    (system::GLOW_NEXT, "Next glow"),
    (system::WIN_LOCK, "Win lock"),
    (system::PROFILE_NEXT, "Next profile"),
    (system::REBOOT, "Restart"),
    (system::BOOTLOADER, "Boot loader"),
];

/// HID usage for a browser `KeyboardEvent.code`.
pub fn usage_of(code: &str) -> Option<u8> {
    KEYS.iter().find(|(_, c, _)| *c == code).map(|(u, ..)| *u)
}

fn key_name(usage: u8) -> &'static str {
    KEYS.iter().find(|(u, ..)| *u == usage).map_or("?", |(.., n)| n)
}

pub const MODS: [(u8, &str); 4] = [(1, "Ctrl"), (2, "Shift"), (4, "Alt"), (8, "Win")];

pub fn name(code: u16) -> String {
    match Keycode::from(code) {
        Keycode::None => String::new(),
        Keycode::Transparent => "▽".into(),
        Keycode::Key(u) => key_name(u).into(),
        Keycode::Layer(op, l) => format!(
            "{} {l}",
            match op {
                LayerOp::Momentary => "Hold L",
                LayerOp::Toggle => "Toggle L",
                LayerOp::To => "Go to L",
                LayerOp::Default => "Default L",
                LayerOp::OneShot => "Next key L",
            }
        ),
        Keycode::Macro(n) => format!("Macro {}", n + 1),
        Keycode::ModTap { mods, usage } => {
            let held: Vec<_> = MODS.iter().filter(|(m, _)| mods & m != 0).map(|(_, n)| *n).collect();
            format!("{} / {}", key_name(usage), held.join("+"))
        }
        Keycode::LayerTap { layer, usage } => format!("{} / L{layer}", key_name(usage)),
        Keycode::Media(_) | Keycode::System(_) => {
            if (system::PROFILE..system::PROFILE + 16).contains(&code) {
                return format!("Profile {}", code - system::PROFILE + 1);
            }
            OTHERS.iter().find(|(c, _)| *c == code).map_or_else(|| format!("{code:04X}"), |(_, n)| (*n).into())
        }
        Keycode::Unknown(c) => format!("{c:04X}"),
    }
}

/// What to say where an empty legend would be confusing.
pub fn long_name(code: u16) -> String {
    match code {
        keycode::NO => "Nothing".into(),
        keycode::TRANSPARENT => "Same as the layer below".into(),
        c => name(c),
    }
}

/// Assignable codes by topic, limited to what the keyboard can do.
pub fn groups(caps: &heh_protocol::Capabilities) -> Vec<(&'static str, Vec<u16>)> {
    let usages = |range: std::ops::Range<usize>| KEYS[range].iter().map(|(u, ..)| *u as u16).collect::<Vec<_>>();
    let at = |code: &str| KEYS.iter().position(|(_, c, _)| *c == code).unwrap_or(0);
    let mut typing = vec![keycode::NO, keycode::TRANSPARENT];
    typing.extend(usages(0..at("PrintScreen")));
    let mut layers = Vec::new();
    for op in [LayerOp::Momentary, LayerOp::Toggle, LayerOp::To, LayerOp::OneShot, LayerOp::Default] {
        layers.extend((0..caps.layers).map(|l| keycode::layer(op, l)));
    }
    let per_key = caps.per_key_leds > 0;
    let glow = caps.underglow_leds > 0;
    let other = |from: u16, to: u16| OTHERS.iter().map(|(c, _)| *c).filter(move |c| (from..=to).contains(c));
    let light: Vec<u16> = other(system::LED_TOGGLE, system::GLOW_NEXT)
        .filter(|c| if *c >= system::GLOW_TOGGLE { glow } else { per_key || glow })
        .collect();
    let mut board: Vec<u16> = other(system::BOOTLOADER, system::PROFILE_NEXT).collect();
    board.extend((0..caps.profiles as u16).map(|p| system::PROFILE + p));
    [
        ("Typing", typing),
        ("Navigation", usages(at("PrintScreen")..at("NumLock"))),
        ("Number pad", usages(at("NumLock")..at("F13"))),
        ("F13 to F24", usages(at("F13")..KEYS.len())),
        ("Media", other(media::MUTE, media::MAIL).collect()),
        ("Layers", layers),
        ("Macros", (0..caps.macros).map(keycode::macro_key).collect()),
        ("Lighting", light),
        ("Keyboard", board),
    ]
    .into_iter()
    .filter(|(_, c): &(_, Vec<u16>)| !c.is_empty())
    .collect()
}
