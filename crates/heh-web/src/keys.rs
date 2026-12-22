//! Names of keycodes, the picker's groups, and browser key codes.

use heh_protocol::keycode::{self, media, mouse, system, Keycode, LayerOp};
use heh_protocol::{Capabilities, Features};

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
    (0x67, "NumpadEqual", "Num ="),
    (0x85, "NumpadComma", "Num ,"),
    (0x66, "Power", "Power"),
    (0x87, "IntlRo", "JIS \\"),
    (0x89, "IntlYen", "JIS ¥"),
    (0x88, "KanaMode", "Kana"),
    (0x8A, "Convert", "Henkan"),
    (0x8B, "NonConvert", "Muhenkan"),
    (0x94, "Lang5", "Zenkaku"),
    (0x92, "Lang3", "Katakana"),
    (0x93, "Lang4", "Hiragana"),
    (0x90, "Lang1", "Hangul"),
    (0x91, "Lang2", "Hanja"),
];

/// A keyboard to pick from: position of each row, then usage and width of its
/// keys. 0 is a gap.
const DRAWN: [(f32, &[(u8, f32)]); 6] = [
    (
        0.0,
        &[
            (0x29, 1.0),
            (0, 1.0),
            (0x3A, 1.0),
            (0x3B, 1.0),
            (0x3C, 1.0),
            (0x3D, 1.0),
            (0, 0.5),
            (0x3E, 1.0),
            (0x3F, 1.0),
            (0x40, 1.0),
            (0x41, 1.0),
            (0, 0.5),
            (0x42, 1.0),
            (0x43, 1.0),
            (0x44, 1.0),
            (0x45, 1.0),
            (0, 0.25),
            (0x46, 1.0),
            (0x47, 1.0),
            (0x48, 1.0),
        ],
    ),
    (
        1.25,
        &[
            (0x35, 1.0),
            (0x1E, 1.0),
            (0x1F, 1.0),
            (0x20, 1.0),
            (0x21, 1.0),
            (0x22, 1.0),
            (0x23, 1.0),
            (0x24, 1.0),
            (0x25, 1.0),
            (0x26, 1.0),
            (0x27, 1.0),
            (0x2D, 1.0),
            (0x2E, 1.0),
            (0x2A, 2.0),
            (0, 0.25),
            (0x49, 1.0),
            (0x4A, 1.0),
            (0x4B, 1.0),
            (0, 0.25),
            (0x53, 1.0),
            (0x54, 1.0),
            (0x55, 1.0),
            (0x56, 1.0),
        ],
    ),
    (
        2.25,
        &[
            (0x2B, 1.5),
            (0x14, 1.0),
            (0x1A, 1.0),
            (0x08, 1.0),
            (0x15, 1.0),
            (0x17, 1.0),
            (0x1C, 1.0),
            (0x18, 1.0),
            (0x0C, 1.0),
            (0x12, 1.0),
            (0x13, 1.0),
            (0x2F, 1.0),
            (0x30, 1.0),
            (0x31, 1.5),
            (0, 0.25),
            (0x4C, 1.0),
            (0x4D, 1.0),
            (0x4E, 1.0),
            (0, 0.25),
            (0x5F, 1.0),
            (0x60, 1.0),
            (0x61, 1.0),
            (0x57, 1.0),
        ],
    ),
    (
        3.25,
        &[
            (0x39, 1.75),
            (0x04, 1.0),
            (0x16, 1.0),
            (0x07, 1.0),
            (0x09, 1.0),
            (0x0A, 1.0),
            (0x0B, 1.0),
            (0x0D, 1.0),
            (0x0E, 1.0),
            (0x0F, 1.0),
            (0x33, 1.0),
            (0x34, 1.0),
            (0x28, 2.25),
            (0, 3.5),
            (0x5C, 1.0),
            (0x5D, 1.0),
            (0x5E, 1.0),
        ],
    ),
    (
        4.25,
        &[
            (0xE1, 2.25),
            (0x1D, 1.0),
            (0x1B, 1.0),
            (0x06, 1.0),
            (0x19, 1.0),
            (0x05, 1.0),
            (0x11, 1.0),
            (0x10, 1.0),
            (0x36, 1.0),
            (0x37, 1.0),
            (0x38, 1.0),
            (0xE5, 2.75),
            (0, 1.25),
            (0x52, 1.0),
            (0, 1.25),
            (0x59, 1.0),
            (0x5A, 1.0),
            (0x5B, 1.0),
            (0x58, 1.0),
        ],
    ),
    (
        5.25,
        &[
            (0xE0, 1.25),
            (0xE3, 1.25),
            (0xE2, 1.25),
            (0x2C, 6.25),
            (0xE6, 1.25),
            (0xE7, 1.25),
            (0x65, 1.25),
            (0xE4, 1.25),
            (0, 0.25),
            (0x50, 1.0),
            (0x51, 1.0),
            (0x4F, 1.0),
            (0, 0.25),
            (0x62, 2.0),
            (0x63, 1.0),
        ],
    ),
];
pub const DRAWN_SIZE: (f32, f32) = (22.5, 6.25);

/// Usage, x, y and width of every key of the drawn keyboard, in key units.
pub fn drawn() -> Vec<(u8, f32, f32, f32)> {
    let mut out = Vec::new();
    for (y, row) in DRAWN {
        let mut x = 0.0;
        for &(usage, w) in row {
            if usage != 0 {
                out.push((usage, x, y, w));
            }
            x += w;
        }
    }
    out
}

/// Left to right and top to bottom, the 35 keys that differ between them.
pub const ALPHABETS: [(&str, [u8; 35]); 4] = [
    ("QWERTY", letters(b"-=qwertyuiop[]asdfghjkl;'zxcvbnm,./")),
    ("Dvorak", letters(b"[]',.pyfgcrl/=aoeuidhtns-;qjkxbmwvz")),
    ("Colemak", letters(b"-=qwfpgjluy;[]arstdhneio'zxcvbkm,./")),
    ("Colemak DH", letters(b"-=qwfpbjluy;[]arstgmneio'zxcdvkh,./")),
];

const fn letters(text: &[u8; 35]) -> [u8; 35] {
    let mut out = [0; 35];
    let mut i = 0;
    while i < 35 {
        out[i] = match text[i] {
            c @ b'a'..=b'z' => c - b'a' + 4,
            b'-' => 0x2D,
            b'=' => 0x2E,
            b'[' => 0x2F,
            b']' => 0x30,
            b';' => 0x33,
            b'\'' => 0x34,
            b',' => 0x36,
            b'.' => 0x37,
            _ => 0x38,
        };
        i += 1;
    }
    out
}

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
    (media::FAST_FORWARD, "Forward"),
    (media::REWIND, "Rewind"),
    (media::EJECT, "Eject"),
    (media::PLAYER, "Player"),
    (media::FILES, "Files"),
    (media::SEARCH, "Search"),
    (media::BACK, "Page back"),
    (media::FORWARD, "Page forward"),
    (media::REFRESH, "Reload"),
    (media::HOME_PAGE, "Home page"),
    (media::SLEEP, "Sleep"),
    (media::LOCK, "Lock screen"),
    (media::MISSION_CONTROL, "Mission Control"),
    (media::LAUNCHPAD, "Launchpad"),
    (media::DICTATION, "Dictation"),
    (media::GLOBE, "Globe"),
    (mouse::BUTTON, "Click"),
    (mouse::BUTTON + 1, "Right click"),
    (mouse::BUTTON + 2, "Middle click"),
    (mouse::BUTTON + 3, "Mouse back"),
    (mouse::BUTTON + 4, "Mouse forward"),
    (mouse::WHEEL_UP, "Wheel up"),
    (mouse::WHEEL_DOWN, "Wheel down"),
    (mouse::WHEEL_LEFT, "Wheel left"),
    (mouse::WHEEL_RIGHT, "Wheel right"),
    (mouse::UP, "Pointer up"),
    (mouse::DOWN, "Pointer down"),
    (mouse::LEFT, "Pointer left"),
    (mouse::RIGHT, "Pointer right"),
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
    (system::BOOTLOADER, "Recovery"),
    (system::CONTROLLER, "Controller on/off"),
];

/// `(modifiers, usage, what for)`
const SHORTCUTS: &[(u8, u8, &str)] = &[
    (1, 0x1D, "Undo"),
    (1, 0x1C, "Redo"),
    (1, 0x1B, "Cut"),
    (1, 0x06, "Copy"),
    (1, 0x19, "Paste"),
    (3, 0x19, "Paste without formatting"),
    (1, 0x04, "Select all"),
    (1, 0x16, "Save"),
    (1, 0x09, "Find"),
    (1, 0x17, "New tab"),
    (3, 0x17, "Reopen the closed tab"),
    (1, 0x1A, "Close the tab"),
    (4, 0x3D, "Close the window"),
    (4, 0x2B, "Next window"),
    (3, 0x29, "Task manager"),
    (8, 0x07, "Show the desktop"),
    (8, 0x08, "File explorer"),
    (8, 0x0F, "Lock the computer"),
    (10, 0x16, "Screenshot of an area"),
    (8, 0x19, "Clipboard history"),
    (8, 0x37, "Emoji"),
    (9, 0x50, "Desktop to the left"),
    (9, 0x4F, "Desktop to the right"),
];

/// The same with the names on a Mac, where Win is Command and Alt is Option.
const MAC: &[(u16, &str)] = &[
    (0xE3, "Left Command, the Windows key elsewhere"),
    (0xE2, "Left Option, Alt elsewhere"),
    (0xE7, "Right Command"),
    (0xE6, "Right Option"),
    (keycode::shortcut(8, 0x2C), "Spotlight"),
    (keycode::shortcut(8, 0x06), "Copy"),
    (keycode::shortcut(8, 0x19), "Paste"),
    (keycode::shortcut(8, 0x1D), "Undo"),
    (keycode::shortcut(8, 0x14), "Quit the app"),
    (keycode::shortcut(10, 0x20), "Screenshot"),
    (keycode::shortcut(10, 0x21), "Screenshot of an area"),
    (keycode::shortcut(9, 0x14), "Lock the screen"),
    (media::MISSION_CONTROL, "Mission Control"),
    (media::LAUNCHPAD, "Launchpad"),
    (media::GLOBE, "The globe key: next language, or emoji"),
    (media::DICTATION, "Dictation"),
];

/// HID usage for a browser `KeyboardEvent.code`.
pub fn usage_of(code: &str) -> Option<u8> {
    KEYS.iter().find(|(_, c, _)| *c == code).map(|(u, ..)| *u)
}

fn key_name(usage: u8) -> &'static str {
    KEYS.iter().find(|(u, ..)| *u == usage).map_or("?", |(.., n)| n)
}

fn modifiers(mods: u8) -> String {
    let held: Vec<_> = MODS.iter().filter(|(m, _)| mods & m != 0).map(|(_, n)| *n).collect();
    held.join("+")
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
                LayerOp::Momentary => "Fn",
                LayerOp::Toggle => "Toggle L",
                LayerOp::To => "Go to L",
                LayerOp::Default => "Default L",
                LayerOp::OneShot => "Next key L",
            }
        ),
        Keycode::Macro(n) => format!("Macro {}", n + 1),
        Keycode::ModTap { mods, usage } => {
            format!("{} / {}", key_name(usage), modifiers(mods))
        }
        Keycode::Shortcut { mods, usage } => format!("{}+{}", modifiers(mods), key_name(usage)),
        Keycode::GraveEsc => "Esc / `".into(),
        Keycode::LayerTap { layer, usage } => format!("{} / L{layer}", key_name(usage)),
        Keycode::Media(_) | Keycode::Mouse(_) | Keycode::System(_) => {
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

/// One sentence on what a key does.
pub fn describe(code: u16) -> String {
    let layer_op = |op, l| match op {
        LayerOp::Momentary => format!("Opens layer {l} while it is held"),
        LayerOp::Toggle => format!("Turns layer {l} on, and off again with the next press"),
        LayerOp::To => format!("Goes to layer {l} and leaves all others"),
        LayerOp::Default => format!("Makes layer {l} the one that is always active"),
        LayerOp::OneShot => format!("Opens layer {l} for the next key only"),
    };
    let known = |list: &[(u8, u8, &'static str)]| {
        list.iter().find(|(m, u, _)| keycode::shortcut(*m, *u) == code).map(|(.., what)| *what)
    };
    let text = match code {
        keycode::NO => "Does nothing",
        keycode::TRANSPARENT => "Does what the next lower active layer says",
        keycode::GRAVE_ESC => "Esc, or ` while Shift or Win is held",
        0x46 => "Print Screen: takes a screenshot",
        0x47 => "Scroll Lock",
        0x48 => "Pause, or Break with Ctrl",
        0x53 => "Num Lock: switches the number pad between digits and arrows",
        0x65 => "Opens the context menu, like a right click",
        0x64 => "The key left of Z on ISO keyboards",
        0x32 => "The key next to Enter on ISO keyboards",
        0x68..=0x73 => "Exists on no normal keyboard, so it is free for shortcuts of your own",
        0x66 => "Turns the computer off on some systems",
        0x88 => "Switches between hiragana and katakana",
        0x8A => "Japanese: converts to kanji",
        0x8B => "Japanese: keeps the kana",
        0x94 => "Japanese: full or half width",
        0x90 => "Korean: switches between Hangul and English",
        0x91 => "Korean: converts to Hanja",
        media::MUTE => "Sound on or off",
        media::VOL_DOWN => "Lowers the volume",
        media::VOL_UP => "Raises the volume",
        media::PLAY => "Plays or pauses",
        media::PREV => "Previous track",
        media::NEXT => "Next track",
        media::STOP => "Stops playing",
        media::BRIGHT_DOWN => "Darker screen",
        media::BRIGHT_UP => "Brighter screen",
        media::CALC => "Opens the calculator",
        media::BROWSER => "Opens the browser",
        media::MAIL => "Opens the mail program",
        media::FAST_FORWARD => "Plays forward faster",
        media::REWIND => "Plays backward",
        media::EJECT => "Ejects a disc",
        media::PLAYER => "Opens the media player",
        media::FILES => "Opens the file manager",
        media::SEARCH => "Opens the search",
        media::BACK => "One page back in the browser",
        media::FORWARD => "One page forward in the browser",
        media::REFRESH => "Loads the page again",
        media::HOME_PAGE => "Goes to the home page",
        media::SLEEP => "Sends the computer to sleep",
        media::LOCK => "Locks the screen",
        media::MISSION_CONTROL => "Mac: shows all windows",
        media::LAUNCHPAD => "Mac: shows all apps",
        media::DICTATION => "Starts dictation",
        media::GLOBE => "Mac and iPad: next language, or emoji",
        mouse::BUTTON => "Left mouse button",
        0x0121 => "Right mouse button",
        0x0122 => "Middle mouse button",
        0x0123 => "The mouse button that goes back",
        0x0124 => "The mouse button that goes forward",
        mouse::WHEEL_UP..=mouse::WHEEL_RIGHT => "Turns the wheel, and keeps turning while held",
        mouse::UP..=mouse::RIGHT => "Moves the pointer, faster the longer it is held",
        system::LED_TOGGLE => "Key lights on or off",
        system::GLOW_TOGGLE => "Underglow on or off",
        system::WIN_LOCK => "Switches the Win keys off while you play, and on again",
        system::PROFILE_NEXT => "Goes to the next profile",
        system::REBOOT => "Restarts the keyboard. Changes that are not saved are lost",
        system::BOOTLOADER => {
            "Recovery mode, for new firmware: the keyboard types nothing until it is plugged in again"
        }
        system::CONTROLLER => "Switches the controller of this profile on or off",
        _ => match Keycode::from(code) {
            Keycode::Layer(op, l) => return layer_op(op, l),
            Keycode::LayerTap { layer, usage } => {
                return format!("Tap for {}, hold for layer {layer}", key_name(usage));
            }
            Keycode::ModTap { mods, usage } => {
                return format!("Tap for {}, hold for {}", key_name(usage), modifiers(mods))
            }
            Keycode::Macro(n) => return format!("Plays macro {}, which you record on the Macros page", n + 1),
            Keycode::Shortcut { .. } => match known(SHORTCUTS) {
                Some(what) => what,
                None => match MAC.iter().find(|m| m.0 == code) {
                    Some((_, what)) => return format!("Mac: {what}"),
                    None => return format!("Presses {} together", name(code)),
                },
            },
            Keycode::System(_) if (system::PROFILE..system::PROFILE + 16).contains(&code) => {
                return format!("Goes to profile {}", code - system::PROFILE + 1);
            }
            Keycode::Key(u) => return key_name(u).into(),
            _ => return name(code),
        },
    };
    text.into()
}

/// What a search finds, best matches first. All words have to occur.
pub fn search(caps: &Capabilities, text: &str) -> Vec<u16> {
    let words: Vec<_> = text.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let mut found = Vec::new();
    for code in groups(caps).into_iter().flat_map(|g| g.1) {
        let short = name(code).to_lowercase();
        let long = format!("{short} {}", describe(code)).to_lowercase();
        if words.iter().all(|w| long.contains(w)) && !found.iter().any(|(_, c)| *c == code) {
            let rank = if short.replace('+', " ") == words.join(" ").replace('+', " ") {
                0
            } else if words.iter().all(|w| short.contains(w)) {
                1
            } else {
                2
            };
            found.push((rank, code));
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

/// The group that is drawn as a keyboard.
pub const BASIC: &str = "Basic";
pub const SHORTCUT: &str = "Shortcuts";

/// Assignable codes by topic, limited to what the keyboard can do.
pub fn groups(caps: &Capabilities) -> Vec<(&'static str, Vec<u16>)> {
    let has = |f: Features| caps.features.has(f);
    let more = has(Features::MORE_KEYS);
    let usages = |list: &[u8]| list.iter().map(|u| *u as u16).collect::<Vec<_>>();
    let other = |from: u16, to: u16| OTHERS.iter().map(|(c, _)| *c).filter(move |c| (from..=to).contains(c));

    let mut basic = vec![keycode::NO, keycode::TRANSPARENT];
    basic.extend(drawn().iter().map(|k| k.0 as u16));
    let mut extended: Vec<u16> = if more { vec![keycode::GRAVE_ESC] } else { Vec::new() };
    extended.extend(0x68..=0x73);
    extended.extend(usages(&[0x32, 0x64, 0x67, 0x85, 0x66]));
    let mut layers = Vec::new();
    for op in [LayerOp::Momentary, LayerOp::Toggle, LayerOp::To, LayerOp::OneShot, LayerOp::Default] {
        layers.extend((0..caps.layers).map(|l| keycode::layer(op, l)));
    }
    let per_key = caps.per_key_leds > 0;
    let glow = caps.underglow_leds > 0;
    let light: Vec<u16> = other(system::LED_TOGGLE, system::GLOW_NEXT)
        .filter(|c| if *c >= system::GLOW_TOGGLE { glow } else { per_key || glow })
        .collect();
    let mut board: Vec<u16> = other(system::BOOTLOADER, system::PROFILE_NEXT).collect();
    board.extend((0..caps.profiles as u16).map(|p| system::PROFILE + p));
    if has(Features::CONTROLLER) {
        board.push(system::CONTROLLER);
    }
    let last = if more { media::LOCK } else { media::MAIL };
    [
        (BASIC, basic),
        ("Extended", extended),
        ("Languages", usages(&[0x87, 0x89, 0x88, 0x8A, 0x8B, 0x94, 0x92, 0x93, 0x90, 0x91])),
        ("Media", other(media::MUTE, last).collect()),
        ("Mouse", if has(Features::MOUSE) { other(mouse::BUTTON, mouse::RIGHT).collect() } else { Vec::new() }),
        (SHORTCUT, if more { SHORTCUTS.iter().map(|s| keycode::shortcut(s.0, s.1)).collect() } else { Vec::new() }),
        ("Mac", if more { MAC.iter().map(|m| m.0).collect() } else { Vec::new() }),
        ("Layers", layers),
        ("Macros", (0..caps.macros).map(keycode::macro_key).collect()),
        ("Lighting", light),
        ("Keyboard", board),
    ]
    .into_iter()
    .filter(|(_, c): &(_, Vec<u16>)| !c.is_empty())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use heh_protocol::Device;

    fn caps() -> Capabilities {
        heh_sim::VirtualBoard::new().capabilities()
    }

    #[test]
    fn every_key_has_a_name_and_a_description() {
        let all: Vec<u16> = groups(&caps()).into_iter().flat_map(|g| g.1).collect();
        assert!(all.len() > 250);
        for code in all.into_iter().filter(|c| *c != keycode::NO) {
            let hex = format!("{code:04X}");
            for text in [name(code), describe(code)] {
                assert!(!text.is_empty() && !text.contains('?') && !text.contains(&hex), "{hex}: {text}");
            }
        }
        let used: std::collections::HashSet<_> = KEYS.iter().map(|k| k.0).collect();
        assert_eq!(used.len(), KEYS.len(), "a usage occurs twice");
    }

    #[test]
    fn nothing_is_offered_that_the_firmware_does_not_know() {
        let old = Capabilities { features: Features(0), profiles: 0, ..caps() };
        for code in groups(&old).into_iter().flat_map(|g| g.1) {
            assert!(!matches!(Keycode::from(code), Keycode::Mouse(_) | Keycode::Shortcut { .. } | Keycode::GraveEsc));
            assert!(code <= media::MAIL || code >= 0x300, "{code:x}");
        }
    }

    #[test]
    fn searching_puts_the_obvious_first() {
        let first = |text| search(&caps(), text).first().copied();
        assert_eq!(first("a"), Some(4));
        assert_eq!(first("volume"), Some(media::VOL_DOWN));
        assert_eq!(first("raises volume"), Some(media::VOL_UP));
        assert_eq!(first("Copy"), Some(keycode::shortcut(1, 6)));
        assert_eq!(first("ctrl c"), Some(keycode::shortcut(1, 6)));
        assert_eq!(first("win lock"), Some(system::WIN_LOCK));
        assert!(search(&caps(), "layer 2").contains(&keycode::layer(LayerOp::Momentary, 2)));
    }

    #[test]
    fn alphabets_have_the_same_letters() {
        let sorted = |mut a: [u8; 35]| {
            a.sort();
            a
        };
        assert!(ALPHABETS.iter().all(|a| sorted(a.1) == sorted(ALPHABETS[0].1)));
        let mut unique = ALPHABETS[0].1.to_vec();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 35);
    }

    #[test]
    fn the_drawn_keyboard_fits_its_box() {
        let keys = drawn();
        assert_eq!(keys.len(), 104);
        let right = keys.iter().map(|k| k.1 + k.3).fold(0.0, f32::max);
        assert_eq!((right, keys.iter().map(|k| k.2 + 1.0).fold(0.0, f32::max)), DRAWN_SIZE);
    }
}
