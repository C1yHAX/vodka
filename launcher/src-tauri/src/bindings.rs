use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::settings;

pub const ACTION_KEYS: &[&str] = &[
    "MoveUp",
    "MoveDown",
    "MoveLeft",
    "MoveRight",
    "Sprint",
    "RT",
    "LT",
    "A",
    "B",
    "X",
    "Y",
    "LB",
    "RB",
    "LS",
    "RS",
    "Menu",
    "View",
    "DpadUp",
    "DpadDown",
    "DpadLeft",
    "DpadRight",
    "Headlights",
    "QuickThrow",
    "SwitchShoulder",
    "Dive",
    "VehicleAim",
    "Handbrake",
    "AircraftYawLeft",
    "AircraftYawRight",
    "Walk",
    "Horn",
    "Radio",
    "FlightThrottleUp",
    "FlightThrottleDown",
    "FlightYawLeft",
    "FlightYawRight",
    "FlightPitchDown",
    "FlightPitchUp",
    "FlightRollLeft",
    "FlightRollRight",
    "FlightFire",
    "FlightGear",
    "AircraftPitchForward",
    "AircraftPitchBack",
    "AircraftGear",
    "Focus",
    "RightStickMouse",
    "LookUp",
    "LookDown",
    "LookLeft",
    "LookRight",
];

/// The seat keys vodka.exe reads (walk on foot, horn and radio at the wheel, the
/// pilot's seat): written after the vehicle keys, `none` when unbound. Older
/// vodka.exe versions skip these lines.
const SEAT_ACTIONS: &[&str] = &[
    "Walk",
    "Horn",
    "Radio",
    "FlightThrottleUp",
    "FlightThrottleDown",
    "FlightYawLeft",
    "FlightYawRight",
    "FlightPitchDown",
    "FlightPitchUp",
    "FlightRollLeft",
    "FlightRollRight",
    "FlightFire",
    "FlightGear",
];

/// These actions have one runtime slot. Older lists use their first key in game.
pub const SINGLE_KEY_ACTIONS: &[&str] = &[
    "Headlights",
    "QuickThrow",
    "SwitchShoulder",
    "Dive",
    "VehicleAim",
    "Handbrake",
    "AircraftGear",
    "RightStickMouse",
];

/// Newer native/vehicle/minigame action keys whose defaults are filled in when
/// loading an older `bindings.ini` that didn't mention them at all (vodka.exe
/// fills in the same defaults).
const BACKFILL_ACTIONS: &[&str] = &[
    "Headlights",
    "QuickThrow",
    "SwitchShoulder",
    "Dive",
    "VehicleAim",
    "Handbrake",
    "AircraftYawLeft",
    "AircraftYawRight",
    "Walk",
    "Horn",
    "Radio",
    "FlightThrottleUp",
    "FlightThrottleDown",
    "FlightYawLeft",
    "FlightYawRight",
    "FlightPitchDown",
    "FlightPitchUp",
    "FlightRollLeft",
    "FlightRollRight",
    "FlightFire",
    "FlightGear",
    "AircraftPitchForward",
    "AircraftPitchBack",
    "AircraftGear",
    "Focus",
    "RightStickMouse",
];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BindingsPayload {
    pub path: PathBuf,
    pub exists: bool,
    pub scheme: Scheme,
    pub bindings: Bindings,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    Standard,
    Classic,
}

// Keep both layouts in one atomic INI write. The game reads the active keys
// normally and preserves comment lines when editing individual keys via F10.
const PROFILE_PREFIX: &str = "# VODKA controls = ";

#[derive(Deserialize, Serialize)]
struct Profiles {
    active: Scheme,
    alternate: Option<KeyMap>,
}

#[derive(Deserialize, Serialize)]
struct KeyMap {
    keys: BTreeMap<String, Vec<String>>,
    sprint_mode: String,
}

impl Profiles {
    fn read(text: &str, bindings: &Bindings) -> Result<Self> {
        if let Some(value) = text
            .lines()
            .find_map(|line| line.trim_start_matches('\u{feff}').strip_prefix(PROFILE_PREFIX))
        {
            return serde_json::from_str(value).context("Invalid VODKA controls profile");
        }
        // Legacy Standard files use the dedicated moving LS sprint and A to jump.
        let standard = matches!(bindings.sprint_mode.as_str(), "hold" | "click")
            && !bindings.keys["Sprint"].is_empty()
            && (bindings.keys["A"].iter().any(|k| k == "Space")
                || bindings.keys["X"].iter().any(|k| k == "R"));
        Ok(Self {
            active: if standard { Scheme::Standard } else { Scheme::Classic },
            alternate: None,
        })
    }

    fn select(&mut self, b: &mut Bindings, target: Scheme) {
        if self.active == target {
            return;
        }
        let previous = KeyMap {
            keys: b.keys.clone(),
            sprint_mode: b.sprint_mode.clone(),
        };
        if let Some(saved) = self.alternate.take() {
            b.keys = saved.keys;
            b.sprint_mode = saved.sprint_mode;
        } else {
            // Seed only once. Subsequent switches restore the exact edited map.
            b.convert_scheme(target);
        }
        self.active = target;
        self.alternate = Some(previous);
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Bindings {
    /// The Keybinds tab has no master switch. Preserve the user's INI setting.
    pub enabled: bool,
    pub sensitivity: f32,
    pub native_aim: bool,
    pub aim_sensitivity: f32,
    pub invert_y: bool,
    pub menu_mouse: bool,
    pub prompts: String,
    pub keyboard_driving: bool,
    pub vehicle_auto_center: String,
    pub native_actions: bool,
    pub wheel_weapon_switch: bool,
    pub sprint_mode: String,
    pub keys: BTreeMap<String, Vec<String>>,
}

impl Default for Bindings {
    fn default() -> Self {
        let mut keys = BTreeMap::new();
        for &(action, list) in &[
            ("MoveUp", &["W"][..]),
            ("MoveDown", &["S"][..]),
            ("MoveLeft", &["A"][..]),
            ("MoveRight", &["D"][..]),
            // Default is empty because A = Shift, Enter maps Shift directly to
            // Run/Sprint on GTA VI's Classic scheme without crouching.
            ("Sprint", &[][..]),
            ("RT", &["Mouse1"][..]),
            ("LT", &["Mouse2"][..]),
            ("A", &["Shift", "Enter"][..]),
            ("B", &["R", "Backspace"][..]),
            ("X", &["Space", "X"][..]),
            ("Y", &["F"][..]),
            ("LB", &["Tab"][..]),
            ("RB", &["Q", "Mouse5"][..]),
            ("LS", &["Ctrl"][..]),
            ("RS", &["C", "Mouse3"][..]),
            ("Menu", &["Esc"][..]),
            ("View", &["V"][..]),
            ("DpadUp", &["Up"][..]),
            ("DpadDown", &["Down"][..]),
            ("DpadLeft", &["Left"][..]),
            ("DpadRight", &["E", "Right"][..]),
            ("Headlights", &["H"][..]),
            // B, not G: G walks on foot and works the landing gear in aircraft.
            ("QuickThrow", &["B"][..]),
            ("SwitchShoulder", &["X"][..]),
            ("Dive", &["Ctrl"][..]),
            ("VehicleAim", &["Mouse2"][..]),
            ("Handbrake", &["Space"][..]),
            ("AircraftYawLeft", &["Q"][..]),
            ("AircraftYawRight", &["E"][..]),
            ("Walk", &["G"][..]),
            ("Horn", &["E"][..]),
            ("Radio", &["Q"][..]),
            ("FlightThrottleUp", &["W"][..]),
            ("FlightThrottleDown", &["S"][..]),
            ("FlightYawLeft", &["A"][..]),
            ("FlightYawRight", &["D"][..]),
            ("FlightPitchDown", &["Num8"][..]),
            ("FlightPitchUp", &["Num5"][..]),
            ("FlightRollLeft", &["Num4"][..]),
            ("FlightRollRight", &["Num6"][..]),
            ("FlightFire", &["Space"][..]),
            ("FlightGear", &["G"][..]),
            ("AircraftPitchForward", &[][..]),
            ("AircraftPitchBack", &[][..]),
            ("AircraftGear", &[][..]),
            ("Focus", &["CapsLock", "Mouse4"][..]),
            ("RightStickMouse", &["Alt"][..]),
            ("LookUp", &["I"][..]),
            ("LookDown", &["K"][..]),
            ("LookLeft", &["J"][..]),
            ("LookRight", &["L"][..]),
        ] {
            keys.insert(
                action.to_owned(),
                list.iter().map(|s| (*s).to_owned()).collect(),
            );
        }
        Self {
            enabled: true,
            sensitivity: 0.135,
            native_aim: true,
            aim_sensitivity: 0.0015,
            invert_y: false,
            menu_mouse: true,
            prompts: "auto".to_owned(),
            keyboard_driving: true,
            vehicle_auto_center: "auto".to_owned(),
            native_actions: true,
            wheel_weapon_switch: true,
            sprint_mode: "tap".to_owned(),
            keys,
        }
    }
}

impl Bindings {
    fn convert_scheme(&mut self, target: Scheme) {
        let before = self.keys.clone();
        let mapping = match target {
            Scheme::Standard => {
                self.sprint_mode = "hold".into();
                [("Sprint", "A"), ("A", "X"), ("B", "LS"), ("X", "B")]
            }
            Scheme::Classic => [("A", "Sprint"), ("X", "A"), ("LS", "B"), ("B", "X")],
        };
        let clear = if target == Scheme::Standard { "LS" } else { "Sprint" };
        self.keys.insert(clear.into(), Vec::new());
        for (to, from) in mapping {
            let mut list = before[from].clone();
            // Menu shortcuts remain on their physical confirm/cancel buttons.
            list.retain(|k| !matches!((from, k.as_str()), ("A", "Enter") | ("B", "Backspace")));
            let shortcut = match to {
                "A" => "Enter",
                "B" => "Backspace",
                _ => "",
            };
            if before[to].iter().any(|k| k == shortcut) && !list.iter().any(|k| k == shortcut) {
                list.push(shortcut.into());
            }
            self.keys.insert(to.into(), list);
        }
    }
}

pub fn resolve_path(bindings: &Path, game_dir: &Path, base: &Path) -> PathBuf {
    if !bindings.as_os_str().is_empty() {
        return bindings.to_owned();
    }
    if !game_dir.as_os_str().is_empty() {
        return game_dir.join("bindings.ini");
    }
    base.join("bindings.ini")
}

fn parse_flag(input: &str) -> Option<bool> {
    match input.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn is_unbound(input: &str) -> bool {
    matches!(
        input.trim().to_ascii_lowercase().as_str(),
        "" | "none" | "unbound" | "off"
    )
}

fn normalize_sprint_mode(input: &str) -> Option<&'static str> {
    match input.trim().to_ascii_lowercase().as_str() {
        "click" => Some("click"),
        "hold" | "holdls" => Some("hold"),
        "tap" | "tapa" => Some("tap"),
        "holda" => Some("holda"),
        _ => None,
    }
}

fn normalize_prompts(input: &str) -> Option<&'static str> {
    match input.trim().to_ascii_lowercase().as_str() {
        "auto" => Some("auto"),
        "keys" | "keycaps" | "keyboard" | "kb" => Some("keys"),
        "xbox" => Some("xbox"),
        "playstation" | "ps" | "dualsense" => Some("playstation"),
        _ => None,
    }
}

fn normalize_auto_center(input: &str) -> Option<&'static str> {
    match input.trim().to_ascii_lowercase().as_str() {
        "auto" | "delay" | "pc" => Some("auto"),
        "0" | "off" | "false" | "no" | "never" => Some("off"),
        "1" | "on" | "true" | "yes" | "stock" => Some("on"),
        _ => None,
    }
}

pub fn normalize_key(token: &str) -> Result<String> {
    let trimmed = token.trim();
    ensure!(!trimmed.is_empty(), "Key binding cannot be empty");
    let upper = trimmed.to_ascii_uppercase();
    if upper.len() == 1 && upper.as_bytes()[0].is_ascii_alphanumeric() {
        return Ok(upper);
    }
    if let Some(hex) = upper.strip_prefix("0X") {
        let code = u8::from_str_radix(hex, 16)
            .with_context(|| format!("Invalid hex virtual key code: {trimmed}"))?;
        ensure!(
            code > 0 && code < 255,
            "Virtual key code must be between 0x01 and 0xFE: {trimmed}"
        );
        return Ok(format!("0x{code:02X}"));
    }
    if let Some(rest) = upper.strip_prefix('F')
        && let Ok(n) = rest.parse::<u8>()
        && (1..=12).contains(&n)
    {
        return Ok(format!("F{n}"));
    }
    if let Some(rest) = upper.strip_prefix("NUMPAD").or_else(|| upper.strip_prefix("NUM"))
        && rest.len() == 1
        && rest.as_bytes()[0].is_ascii_digit()
    {
        return Ok(format!("Num{rest}"));
    }
    // The game's punctuation names (it writes them when a key is rebound in
    // game, F10): kept as virtual key codes, as the Controls tab records them.
    if let Some(code) = punctuation_vk(&upper) {
        return Ok(format!("0x{code:02X}"));
    }
    // Every name the game reads (crates/larp-hle gameinput/mnk.rs `key`).
    let named = match upper.as_str() {
        "MOUSE1" | "LMB" | "LEFTMOUSE" => "Mouse1",
        "MOUSE2" | "RMB" | "RIGHTMOUSE" => "Mouse2",
        "MOUSE3" | "MMB" => "Mouse3",
        "MOUSE4" | "MB4" | "XBUTTON1" => "Mouse4",
        "MOUSE5" | "MB5" | "XBUTTON2" => "Mouse5",
        "WHEELUP" => "WheelUp",
        "WHEELDOWN" => "WheelDown",
        "BACKSPACE" | "BKSP" | "BACK" => "Backspace",
        "TAB" => "Tab",
        "ENTER" | "RETURN" => "Enter",
        "SHIFT" => "Shift",
        "LSHIFT" | "LEFT_SHIFT" | "LEFTSHIFT" => "LShift",
        "RSHIFT" | "RIGHT_SHIFT" | "RIGHTSHIFT" => "RShift",
        "CTRL" | "CONTROL" => "Ctrl",
        "LCTRL" | "LCONTROL" | "LEFT_CTRL" | "LEFTCTRL" => "LCtrl",
        "RCTRL" | "RCONTROL" | "RIGHT_CTRL" | "RIGHTCTRL" => "RCtrl",
        "ALT" | "MENU" => "Alt",
        "LALT" | "LMENU" | "LEFT_ALT" | "LEFTALT" => "LAlt",
        "RALT" | "RMENU" | "RIGHT_ALT" | "RIGHTALT" => "RAlt",
        "CAPSLOCK" | "CAPS" => "CapsLock",
        "ESC" | "ESCAPE" => "Esc",
        "SPACE" | "SPACEBAR" => "Space",
        "PAGEUP" | "PGUP" => "PageUp",
        "PAGEDOWN" | "PGDN" => "PageDown",
        "END" => "End",
        "HOME" => "Home",
        "INSERT" | "INS" => "Insert",
        "DELETE" | "DEL" => "Delete",
        "LEFT" | "ARROW_LEFT" => "Left",
        "UP" | "ARROW_UP" => "Up",
        "RIGHT" | "ARROW_RIGHT" => "Right",
        "DOWN" | "ARROW_DOWN" => "Down",
        _ => bail!("Unsupported key binding: {trimmed}"),
    };
    Ok(named.to_owned())
}

/// The virtual key code of a punctuation key by the game's name for it.
fn punctuation_vk(upper: &str) -> Option<u8> {
    Some(match upper {
        "SEMICOLON" => 0xBA,
        "EQUALS" | "PLUS" => 0xBB,
        "COMMA" => 0xBC,
        "MINUS" => 0xBD,
        "PERIOD" | "DOT" => 0xBE,
        "SLASH" => 0xBF,
        "GRAVE" | "TILDE" => 0xC0,
        "LBRACKET" => 0xDB,
        "BACKSLASH" => 0xDC,
        "RBRACKET" => 0xDD,
        "QUOTE" | "APOSTROPHE" => 0xDE,
        _ => return None,
    })
}

/// Older action names the game still reads.
const ACTION_ALIASES: &[(&str, &str)] = &[
    ("quick_throw", "QuickThrow"),
    ("switch_shoulder", "SwitchShoulder"),
    ("vehicle_aim", "VehicleAim"),
    ("aircraft_yaw_left", "AircraftYawLeft"),
    ("YawLeft", "AircraftYawLeft"),
    ("aircraft_yaw_right", "AircraftYawRight"),
    ("YawRight", "AircraftYawRight"),
    ("aircraft_gear", "AircraftGear"),
    ("LandingGear", "AircraftGear"),
    ("right_stick_mouse", "RightStickMouse"),
];

fn canonical_action(name: &str) -> Option<&'static str> {
    ACTION_KEYS
        .iter()
        .copied()
        .find(|candidate| candidate.eq_ignore_ascii_case(name))
        .or_else(|| {
            ACTION_ALIASES
                .iter()
                .find(|(alias, _)| alias.eq_ignore_ascii_case(name))
                .map(|&(_, action)| action)
        })
}

pub fn parse(text: &str) -> Result<Bindings> {
    parse_with_extras(text, |_| {})
}

fn parse_with_extras(text: &str, mut keep: impl FnMut(&str)) -> Result<Bindings> {
    let defaults = Bindings::default();
    let mut b = Bindings {
        enabled: defaults.enabled,
        // What the game uses for a file without the line (not the default file's values).
        sensitivity: 0.045,
        native_aim: true,
        aim_sensitivity: 0.0015,
        invert_y: false,
        menu_mouse: true,
        prompts: defaults.prompts.clone(),
        keyboard_driving: defaults.keyboard_driving,
        vehicle_auto_center: defaults.vehicle_auto_center.clone(),
        native_actions: defaults.native_actions,
        wheel_weapon_switch: defaults.wheel_weapon_switch,
        sprint_mode: "tap".to_owned(),
        keys: ACTION_KEYS
            .iter()
            .map(|&k| (k.to_owned(), Vec::new()))
            .collect(),
    };
    let mut sprint_mode_set = false;
    let mut sensitivity_set = false;
    let mut seen_actions = std::collections::HashSet::<&'static str>::new();
    for (idx, raw_line) in text.trim_start_matches('\u{FEFF}').lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            keep(raw_line);
            continue;
        }
        let line_no = idx + 1;
        let Some((lhs, rhs)) = line.split_once('=') else {
            bail!("bindings.ini line {line_no}: expected Key = Value");
        };
        let key = lhs.trim();
        let val = rhs.trim();
        if key.eq_ignore_ascii_case("Enabled") {
            b.enabled = parse_flag(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid Enabled"))?;
            continue;
        }
        if key.eq_ignore_ascii_case("Sensitivity") {
            let parsed: f32 = val
                .parse()
                .ok()
                .filter(|v: &f32| v.is_finite() && *v > 0.0)
                .with_context(|| format!("bindings.ini line {line_no}: invalid Sensitivity"))?;
            b.sensitivity = parsed;
            sensitivity_set = true;
            continue;
        }
        if key.eq_ignore_ascii_case("AimSensitivity") || key.eq_ignore_ascii_case("MouseSensitivity") {
            let parsed: f32 = val
                .parse()
                .ok()
                .filter(|v: &f32| v.is_finite() && *v > 0.0)
                .with_context(|| format!("bindings.ini line {line_no}: invalid AimSensitivity"))?;
            b.aim_sensitivity = parsed;
            continue;
        }
        if key.eq_ignore_ascii_case("NativeAim") {
            b.native_aim = parse_flag(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid NativeAim"))?;
            continue;
        }
        if key.eq_ignore_ascii_case("InvertY") {
            b.invert_y = parse_flag(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid InvertY"))?;
            continue;
        }
        if key.eq_ignore_ascii_case("MenuMouse") {
            b.menu_mouse = parse_flag(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid MenuMouse"))?;
            continue;
        }
        if key.eq_ignore_ascii_case("Prompts") {
            b.prompts = normalize_prompts(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid Prompts"))?
                .to_owned();
            continue;
        }
        if key.eq_ignore_ascii_case("KeyboardDriving") || key.eq_ignore_ascii_case("keyboard_driving") {
            b.keyboard_driving = parse_flag(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid KeyboardDriving"))?;
            continue;
        }
        if key.eq_ignore_ascii_case("VehicleAutoCenter") || key.eq_ignore_ascii_case("vehicle_auto_center") {
            b.vehicle_auto_center = normalize_auto_center(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid VehicleAutoCenter"))?
                .to_owned();
            continue;
        }
        if key.eq_ignore_ascii_case("NativeActions") || key.eq_ignore_ascii_case("native_actions") {
            b.native_actions = parse_flag(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid NativeActions"))?;
            continue;
        }
        if key.eq_ignore_ascii_case("WheelWeaponSwitch") || key.eq_ignore_ascii_case("wheel_weapon_switch") {
            b.wheel_weapon_switch = parse_flag(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid WheelWeaponSwitch"))?;
            continue;
        }
        if key.eq_ignore_ascii_case("SprintMode") {
            sprint_mode_set = true;
            b.sprint_mode = normalize_sprint_mode(val)
                .with_context(|| format!("bindings.ini line {line_no}: invalid SprintMode"))?
                .to_owned();
            continue;
        }
        // The game skips unknown settings. Keep them for newer versions and mods.
        let Some(action) = canonical_action(key) else {
            keep(raw_line);
            continue;
        };
        seen_actions.insert(action);
        let entry = b.keys.entry(action.to_owned()).or_default();
        // The game uses the last assignment for single-key actions. Combining
        // an alias with its replacement would produce an unreadable key list.
        if SINGLE_KEY_ACTIONS.contains(&action) || SEAT_ACTIONS.contains(&action) || matches!(action, "AircraftYawLeft" | "AircraftYawRight") {
            entry.clear();
        }
        // An unbound row adds no key. Only single-key actions clear earlier rows.
        if is_unbound(val) {
            continue;
        }
        for part in val.split(',') {
            if is_unbound(part) {
                continue;
            }
            let norm = normalize_key(part)
                .with_context(|| format!("bindings.ini line {line_no}: invalid key"))?;
            if !entry.iter().any(|k| k.eq_ignore_ascii_case(&norm)) {
                entry.push(norm);
            }
        }
    }
    // Match startup recovery without filling intentional gaps in custom maps.
    if seen_actions.is_empty() && b.enabled {
        if !sensitivity_set {
            b.sensitivity = defaults.sensitivity;
        }
        if !sprint_mode_set {
            b.sprint_mode = defaults.sprint_mode;
        }
        b.keys = defaults.keys;
        return Ok(b);
    }
    // Backfill newly added native/vehicle/minigame action defaults when reading
    // an older bindings.ini that never specified them.
    // Existing files can already use N for a different action. Keep that
    // key and serialize Horn = none instead of masking it on the next save.
    let horn_key_taken = b.keys.values().flatten().any(|key| key == "N" || key == "0x4E");
    let pitch_explicit = seen_actions.contains("AircraftPitchForward") || seen_actions.contains("AircraftPitchBack");
    // Do not add a second pitch/gear layout to existing CNF profiles,
    // or claim movement keys in a file from the upstream launcher.
    let cnf_seat = SEAT_ACTIONS.iter().any(|&a| a != "Horn" && seen_actions.contains(a));
    for &action in BACKFILL_ACTIONS {
        if cnf_seat && matches!(action, "AircraftPitchForward" | "AircraftPitchBack" | "AircraftGear") {
            continue;
        }
        if !cnf_seat && SEAT_ACTIONS.contains(&action) && action != "Horn" {
            continue;
        }
        if !cnf_seat && !seen_actions.contains(action) {
            let legacy = match action {
                "AircraftPitchForward" if !pitch_explicit => Some("Shift"),
                "AircraftPitchBack" if !pitch_explicit => Some("Ctrl"),
                "AircraftGear" => Some("G"),
                _ => None,
            };
            if let Some(key) = legacy {
                b.keys.insert(action.to_owned(), vec![key.to_owned()]);
                continue;
            }
        }
        if action == "Horn" && !seen_actions.contains(action) {
            if !horn_key_taken {
                b.keys.insert(action.to_owned(), vec!["N".into()]);
            }
            continue;
        }
        if !seen_actions.contains(action)
            && let Some(def_keys) = defaults.keys.get(action)
        {
            b.keys.insert(action.to_owned(), def_keys.clone());
        }
    }
    Ok(b)
}

pub fn validate_and_normalize(mut b: Bindings) -> Result<Bindings> {
    ensure!(
        b.sensitivity.is_finite() && b.sensitivity > 0.0 && b.sensitivity <= 5.0,
        "Stick sensitivity must be between 0.005 and 5.0"
    );
    ensure!(
        b.aim_sensitivity.is_finite() && (0.00005..=0.05).contains(&b.aim_sensitivity),
        "1:1 Aim sensitivity must be between 0.00005 and 0.05"
    );
    b.sprint_mode = normalize_sprint_mode(&b.sprint_mode)
        .context("Sprint mode must be click, hold, tap, or holda")?
        .to_owned();
    b.prompts = normalize_prompts(&b.prompts)
        .context("Prompts must be auto, keys, xbox, or playstation")?
        .to_owned();
    b.vehicle_auto_center = normalize_auto_center(&b.vehicle_auto_center)
        .context("Vehicle auto-center must be auto, off, or on")?
        .to_owned();

    let mut normalized_keys: BTreeMap<String, Vec<String>> = ACTION_KEYS
        .iter()
        .map(|&k| (k.to_owned(), Vec::new()))
        .collect();
    for (action, list) in b.keys {
        let Some(canon) = canonical_action(&action) else {
            bail!("Unknown keybind action '{action}'");
        };
        let mut out = Vec::new();
        for token in list {
            if is_unbound(&token) {
                continue;
            }
            let norm = normalize_key(&token)?;
            if !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&norm))
            {
                out.push(norm);
            }
        }
        // Keep old files editable on load, but never write a list the runtime rejects.
        ensure!(
            out.len() <= 1 || !SINGLE_KEY_ACTIONS.contains(&canon),
            "{canon} accepts only one key. Remove extra bindings before saving."
        );
        normalized_keys.insert(canon.to_owned(), out);
    }
    b.keys = normalized_keys;
    Ok(b)
}

pub fn format_ini(b: &Bindings) -> String {
    let mut out = String::new();
    out.push_str("# Edit while the game is closed, or live via F10 -> Controls.\n");
    out.push_str("# Multiple keys for one button are separated by commas. Mouse1 = left, Mouse2 = right.\n");
    out.push_str(&format!(
        "# These actions accept only one key each: {}\n",
        SINGLE_KEY_ACTIONS.join(", ")
    ));
    out.push_str("# A-Z, 0-9, named keys (CapsLock, Shift, Ctrl, Alt, Mouse1..5, WheelUp/WheelDown, F1..F12,\n");
    out.push_str("# Num0..Num9, Arrows), or Windows virtual key codes such as 0xA2.\n");
    out.push_str("# Live hotkeys: Ctrl+F5 = on-foot mode, Ctrl+F6 = cursor lock, F7 = first-person, F8 = auto-center, [/] = AimSensitivity\n");
    out.push_str("# Enabled = 0 disables VODKA's mouse and keyboard input.\n");
    out.push_str(&format!("Enabled = {}\n", u8::from(b.enabled)));
    out.push_str(&format!("Sensitivity = {}\n", b.sensitivity));
    out.push_str(&format!("NativeAim = {}\n", u8::from(b.native_aim)));
    out.push_str(&format!("AimSensitivity = {}\n", b.aim_sensitivity));
    out.push_str(&format!("InvertY = {}\n", u8::from(b.invert_y)));
    out.push_str(&format!("MenuMouse = {}\n", u8::from(b.menu_mouse)));
    out.push_str(&format!("Prompts = {}\n", b.prompts));
    out.push_str(&format!("KeyboardDriving = {}\n", u8::from(b.keyboard_driving)));
    out.push_str(&format!("VehicleAutoCenter = {}\n", b.vehicle_auto_center));
    out.push_str(&format!("NativeActions = {}\n", u8::from(b.native_actions)));
    out.push_str(&format!("WheelWeaponSwitch = {}\n", u8::from(b.wheel_weapon_switch)));

    let write_action = |out: &mut String, action: &str, write_none: bool| {
        if let Some(list) = b.keys.get(action)
            && !list.is_empty()
        {
            out.push_str(&format!("{action} = {}\n", list.join(", ")));
        } else if write_none {
            out.push_str(&format!("{action} = none\n"));
        }
    };

    for action in [
        "Headlights",
        "QuickThrow",
        "SwitchShoulder",
        "Dive",
        "VehicleAim",
        "Handbrake",
        "AircraftYawLeft",
        "AircraftYawRight",
        "AircraftPitchForward",
        "AircraftPitchBack",
        "AircraftGear",
    ]
    .into_iter()
    .chain(SEAT_ACTIONS.iter().copied())
    .chain(["Focus", "RightStickMouse"])
    {
        write_action(&mut out, action, true);
    }

    for action in ["MoveUp", "MoveDown", "MoveLeft", "MoveRight"] {
        write_action(&mut out, action, false);
    }
    write_action(&mut out, "Sprint", true);
    out.push_str(&format!("SprintMode = {}\n", b.sprint_mode));
    for action in [
        "RT",
        "LT",
        "A",
        "B",
        "X",
        "Y",
        "LB",
        "RB",
        "LS",
        "RS",
        "Menu",
        "View",
        "DpadUp",
        "DpadDown",
        "DpadLeft",
        "DpadRight",
        "LookUp",
        "LookDown",
        "LookLeft",
        "LookRight",
    ] {
        write_action(&mut out, action, action == "LS");
    }
    out
}

pub fn load(path: &Path) -> Result<BindingsPayload> {
    match fs::read_to_string(path) {
        Ok(text) => {
            let bindings = parse(&text)?;
            Ok(BindingsPayload {
                path: path.to_owned(),
                exists: true,
                scheme: Profiles::read(&text, &bindings)?.active,
                bindings,
            })
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BindingsPayload {
            path: path.to_owned(),
            exists: false,
            scheme: Scheme::Classic,
            bindings: Bindings::default(),
        }),
        Err(error) => Err(error).with_context(|| format!("Reading {}", path.display())),
    }
}

pub fn save(path: &Path, bindings: Bindings) -> Result<BindingsPayload> {
    edit(path, Some(bindings), None, None)
}

pub fn save_profile(path: &Path, bindings: Bindings, scheme: Scheme) -> Result<BindingsPayload> {
    edit(path, Some(bindings), Some(scheme), None)
}

pub fn switch(path: &Path, from: Scheme, to: Scheme) -> Result<BindingsPayload> {
    edit(path, None, Some(from), Some(to))
}

fn edit(path: &Path, edit: Option<Bindings>, expected: Option<Scheme>, target: Option<Scheme>) -> Result<BindingsPayload> {
    // Preserve sections and unknown assignments from disk without exposing
    // arbitrary INI lines as writable fields in the frontend payload.
    let mut extras = String::new();
    let original = settings::read_optional(path)?;
    let on_disk = if !original.is_empty() {
        parse_with_extras(&original, |line| {
            extras.push_str(line);
            extras.push('\n');
        })?
    } else {
        Bindings::default()
    };
    let mut profiles = Profiles::read(&original, &on_disk)?;
    ensure!(expected.is_none_or(|s| s == profiles.active), "Reload bindings.ini from disk");
    let enabled = on_disk.enabled;
    let mut clean = edit.unwrap_or(on_disk);
    if !original.is_empty() {
        clean.enabled = enabled;
    }
    if let Some(to) = target {
        profiles.select(&mut clean, to);
    }
    write_bindings(path, validate_and_normalize(clean)?, &extras, profiles)
}

fn write_bindings(path: &Path, clean: Bindings, extras: &str, profiles: Profiles) -> Result<BindingsPayload> {
    let mut ini = format_ini(&clean);
    ini.push_str(PROFILE_PREFIX);
    ini.push_str(&serde_json::to_string(&profiles)?);
    ini.push('\n');
    ini.push_str(extras);
    settings::atomic_write(path, ini.as_bytes())?;
    Ok(BindingsPayload {
        path: path.to_owned(),
        exists: true,
        scheme: profiles.active,
        bindings: clean,
    })
}

/// Lenient read of the `Enabled` switch (last valid line wins, like `parse`),
/// so a reset keeps it even when the rest of the file no longer parses.
fn scan_enabled(text: &str) -> Option<bool> {
    text.trim_start_matches('\u{FEFF}').lines().rev().find_map(|raw| {
        let (key, val) = raw.split('#').next().unwrap_or("").split_once('=')?;
        if key.trim().eq_ignore_ascii_case("Enabled") {
            parse_flag(val)
        } else {
            None
        }
    })
}

/// Restores the default keybinds but keeps the on-disk `Enabled` switch: the
/// Keybinds tab neither shows nor owns it, so a reset must not silently turn
/// VODKA's mouse and keyboard back on for TrueKeys / input-mod users.
pub fn reset(path: &Path) -> Result<BindingsPayload> {
    let mut defaults = Bindings::default();
    let original = settings::read_optional(path)?;
    let mut extras = String::new();
    let parsed = parse_with_extras(&original, |line| {
        extras.push_str(line);
        extras.push('\n');
    });
    if parsed.is_err() {
        extras.clear();
    }
    let profiles = Profiles::read(&original, &parsed.unwrap_or_default())?;
    if profiles.active == Scheme::Standard {
        defaults.convert_scheme(Scheme::Standard);
    }
    if let Some(enabled) = scan_enabled(&original) {
        defaults.enabled = enabled;
    }
    write_bindings(path, defaults, &extras, profiles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_legacy_standard_keeps_two_independent_maps_and_live_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bindings.ini");
        fs::write(&path, "Enabled = 0\nA = Space\nB = C\nX = R\nSprint = Shift\nSprintMode = hold\n\
            LS = none\nRS = Mouse3\nDive = C\nWalk = Ctrl\n[Mod]\nExtra = 10\n").unwrap();
        let first = load(&path).unwrap();
        assert_eq!(first.scheme, Scheme::Standard);
        let mut classic = switch(&path, Scheme::Standard, Scheme::Classic).unwrap().bindings;
        assert_eq!(classic.keys["A"], ["Shift"]);
        assert_eq!(classic.keys["LS"], ["C"]);
        assert_eq!(classic.keys["X"], ["Space"]);
        assert_eq!(classic.keys["B"], ["R"]);
        assert!(classic.keys["Sprint"].is_empty());
        assert_eq!(classic.keys["Dive"], ["C"]);
        assert_eq!(classic.keys["RS"], ["Mouse3"]);
        assert!(!classic.enabled);
        classic.keys.insert("LS".into(), vec!["Z".into()]);
        classic.sprint_mode = "tap".into();
        save_profile(&path, classic.clone(), Scheme::Classic).unwrap();
        assert!(save_profile(&path, first.bindings.clone(), Scheme::Standard).is_err());
        let text = fs::read_to_string(&path).unwrap().replace("Dive = C", "Dive = Z");
        fs::write(&path, text).unwrap();
        classic.keys.insert("Dive".into(), vec!["Z".into()]);
        assert_eq!(switch(&path, Scheme::Classic, Scheme::Standard).unwrap(), first);
        let mut updated = first.bindings.clone();
        updated.keys.insert("X".into(), vec!["K".into()]);
        save_profile(&path, updated.clone(), Scheme::Standard).unwrap();
        assert_eq!(switch(&path, Scheme::Standard, Scheme::Classic).unwrap().bindings, classic);
        assert_eq!(switch(&path, Scheme::Classic, Scheme::Standard).unwrap().bindings, updated);
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches(PROFILE_PREFIX).count(), 1);
        assert!(text.ends_with("[Mod]\nExtra = 10\n"));
        let reset = reset(&path).unwrap();
        assert!(fs::read_to_string(&path).unwrap().ends_with("[Mod]\nExtra = 10\n"));
        assert_eq!(reset.scheme, Scheme::Standard);
        assert_eq!(reset.bindings.keys["Sprint"], ["Shift"]);
        assert_eq!(reset.bindings.sprint_mode, "hold");
        assert!(!reset.bindings.enabled);
        let restored = switch(&path, Scheme::Standard, Scheme::Classic).unwrap().bindings;
        assert_eq!(restored.keys, classic.keys);
        assert_eq!(restored.sprint_mode, "tap");
    }

    #[test]
    fn new_file_and_classic_migration_preserve_menu_shortcuts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bindings.ini");
        let standard = switch(&path, Scheme::Classic, Scheme::Standard).unwrap();
        assert_eq!(standard.bindings.keys["A"], ["Space", "X", "Enter"]);
        assert_eq!(standard.bindings.keys["B"], ["Ctrl", "Backspace"]);
        assert_eq!(standard.bindings.keys["X"], ["R"]);
        assert_eq!(standard.bindings.keys["Sprint"], ["Shift"]);
        assert_eq!(load(&path).unwrap(), standard);
        assert_eq!(switch(&path, Scheme::Standard, Scheme::Classic).unwrap().bindings, Bindings::default());
        fs::write(&path, "A = Shift\n# VODKA controls = invalid\n").unwrap();
        assert!(switch(&path, Scheme::Classic, Scheme::Standard).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "A = Shift\n# VODKA controls = invalid\n");
    }

    #[test]
    fn default_bindings_roundtrip_and_preserve_rockstar_pc_defaults() {
        let def = Bindings::default();
        let text = format_ini(&def);
        assert!(text.contains("Prompts = auto"));
        assert!(text.contains("KeyboardDriving = 1"));
        assert!(text.contains("VehicleAutoCenter = auto"));
        assert!(text.contains("NativeActions = 1"));
        assert!(text.contains("WheelWeaponSwitch = 1"));
        assert!(text.contains("Sprint = none"));
        assert!(text.contains("A = Shift, Enter"));
        assert!(text.contains("Enabled = 1"));
        let parsed = parse(&text).expect("default ini should parse cleanly");
        assert_eq!(parsed, def);
    }

    #[test]
    fn enabled_off_survives_load_save_and_reset() {
        // TrueKeys / input-mod users turn VODKA's mouse and keyboard off by
        // hand; saving from the Keybinds tab must not turn it back on.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bindings.ini");
        fs::write(&path, "\u{FEFF}Enabled = 0\nSensitivity = 0.2\nA = Enter\n").unwrap();

        let loaded = load(&path).unwrap();
        assert!(!loaded.bindings.enabled);

        // Simulate a Keybinds tab edit (the frontend sends the loaded object back).
        let payload = serde_json::to_value(&loaded.bindings).unwrap();
        assert_eq!(payload["enabled"], serde_json::Value::Bool(false));
        let mut edited: Bindings = serde_json::from_value(payload).unwrap();
        edited.keys.insert("B".to_owned(), vec!["R".to_owned()]);
        let saved = save(&path, edited).unwrap();
        assert!(!saved.bindings.enabled);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\nEnabled = 0\n"), "{text}");
        let reloaded = load(&path).unwrap().bindings;
        assert!(!reloaded.enabled);
        assert_eq!(reloaded.keys["A"], vec!["Enter"]);
        assert_eq!(reloaded.keys["B"], vec!["R"]);

        // Reset restores default keys but keeps the switch, even when the rest
        // of the file is broken.
        fs::write(&path, "\u{FEFF}Enabled = off\nA = NotAKey\n").unwrap();
        assert!(load(&path).is_err());
        let reset_payload = reset(&path).unwrap();
        assert!(!reset_payload.bindings.enabled);
        assert_eq!(reset_payload.bindings.keys, Bindings::default().keys);
        assert!(!load(&path).unwrap().bindings.enabled);

        // No file / no Enabled line keeps the default (on).
        let fresh = dir.path().join("fresh.ini");
        assert!(reset(&fresh).unwrap().bindings.enabled);
        assert!(parse("A = Enter\n").unwrap().enabled);
        assert!(parse("Enabled = maybe\n").is_err());
        // The lenient scan follows parse's last-line-wins and skips comments.
        assert_eq!(scan_enabled("Enabled = 0\n# Enabled = 1\n"), Some(false));
        assert_eq!(scan_enabled("Enabled = 0\nenabled = on # x\n"), Some(true));
        assert_eq!(scan_enabled("Enabled = maybe\n"), None);
    }

    #[test]
    fn settings_only_files_restore_keys_without_overwriting_explicit_unbinds() {
        let recovered = parse("NativeAim = 0\n# no controls\n").unwrap();
        assert!(!recovered.native_aim);
        assert_eq!(recovered.sensitivity, 0.135);
        assert_eq!(parse(&format_ini(&recovered)).unwrap().sensitivity, 0.135);
        assert_eq!(parse("NativeAim = 0\nSensitivity = 0.09").unwrap().sensitivity, 0.09);
        assert_eq!(parse("NativeAim = 0\nA = none").unwrap().sensitivity, 0.045);
        assert_eq!(parse("Enabled = 0").unwrap().sensitivity, 0.045);
        assert_eq!(recovered.keys, Bindings::default().keys);
        assert_eq!(recovered.sprint_mode, Bindings::default().sprint_mode);
        assert_eq!(parse("SprintMode = click").unwrap().sprint_mode, "click");
        assert!(parse("Enabled = 0").unwrap().keys["A"].is_empty());
        assert!(parse("A = none").unwrap().keys["A"].is_empty());
        assert!(parse("MoveUp = Z").unwrap().keys["A"].is_empty());
    }

    #[test]
    fn aircraft_defaults_match_legacy_files_and_custom_bindings_roundtrip() {
        let defaults = Bindings::default();
        // CNF's explicit Num8/Num5 and G assignments take priority. Do not bind a second pair.
        for key in ["AircraftPitchForward", "AircraftPitchBack", "AircraftGear"] {
            assert!(defaults.keys[key].is_empty());
        }
        assert_eq!(parse(&format_ini(&defaults)).unwrap().keys, defaults.keys);
        for b in [parse("MoveUp = Z\nMoveDown = S").unwrap(), parse("MoveUp = W\nHorn = N").unwrap()] {
            assert_eq!(b.keys["AircraftPitchForward"], ["Shift"]);
            assert_eq!(b.keys["AircraftPitchBack"], ["Ctrl"]);
            assert_eq!(b.keys["AircraftGear"], ["G"]);
            assert_eq!(parse(&format_ini(&b)).unwrap().keys, b.keys);
        }
        let custom = parse(
            "MoveUp = I, Z\nMoveDown = K\nAircraftPitchForward = Num8, LShift\nAircraftPitchForward = P\n\
             AircraftPitchBack = Num2\nLandingGear = P\naircraft_gear = Mouse5\nHorn = N",
        ).unwrap();
        assert_eq!(custom.keys["AircraftPitchForward"], ["Num8", "LShift", "P"]);
        assert_eq!(custom.keys["AircraftPitchBack"], ["Num2"]);
        assert_eq!(custom.keys["AircraftGear"], ["Mouse5"]);
        let saved = format_ini(&validate_and_normalize(custom.clone()).unwrap());
        assert_eq!(parse(&saved).unwrap(), custom);
        let partial = parse("AircraftPitchForward = Num8\nAircraftGear = none").unwrap();
        assert!(partial.keys["AircraftPitchBack"].is_empty());
        assert!(partial.keys["AircraftGear"].is_empty());
        assert_eq!(parse(&format_ini(&partial)).unwrap(), partial);
    }

    #[test]
    fn legacy_horn_does_not_take_an_existing_key() {
        for action in ["Y = n", "Y = 0x4e", "A = Shift, N", "Headlights = N"] {
            let parsed = parse(action).unwrap();
            assert!(parsed.keys["Horn"].is_empty());
            let saved = format_ini(&parsed);
            assert!(saved.contains("Horn = none"));
            assert_eq!(parse(&saved).unwrap().keys, parsed.keys);
        }
        assert_eq!(parse("Y = N\nHorn = P").unwrap().keys["Horn"], ["P"]);
        assert_eq!(parse("Y = N\nHorn = N").unwrap().keys["Horn"], ["N"]);
    }

    #[test]
    fn legacy_bindings_backfill_native_actions_without_clobbering_custom_keys() {
        let legacy = "Sensitivity = 0.12\nMoveUp = W\nA = Enter\nSprint = Shift\nSprintMode = click\n";
        let parsed = parse(legacy).expect("legacy ini should parse");
        assert_eq!(parsed.keys["A"], vec!["Enter"]);
        assert_eq!(parsed.keys["Sprint"], vec!["Shift"]);
        assert_eq!(parsed.sprint_mode, "click");
        assert!(parsed.native_actions);
        assert!(parsed.keyboard_driving);
        assert_eq!(parsed.keys["Headlights"], vec!["H"]);
        assert_eq!(parsed.keys["Horn"], vec!["N"]);
        assert_eq!(parsed.keys["Focus"], vec!["CapsLock", "Mouse4"]);
    }

    #[test]
    fn seat_keys_roundtrip_backfill_and_clear() {
        let def = Bindings::default();
        let text = format_ini(&def);
        assert!(text.contains("QuickThrow = B\n"));
        assert!(text.contains("AircraftYawLeft = Q\n"));
        assert!(text.contains("FlightYawLeft = A\n"));
        assert!(text.contains("FlightYawRight = D\n"));
        assert!(text.contains("Walk = G\n"));
        assert!(text.contains("Horn = E\n"));
        assert!(text.contains("Radio = Q\n"));
        assert!(text.contains("FlightPitchDown = Num8\n"));
        assert!(text.contains("FlightFire = Space\n"));
        for &action in SEAT_ACTIONS {
            assert!(ACTION_KEYS.contains(&action) && BACKFILL_ACTIONS.contains(&action), "{action}");
            assert!(!def.keys[action].is_empty(), "{action} has a default");
        }

        // An older file without them gets the defaults; a cleared key stays cleared.
        let old = parse("QuickThrow = G\nHorn = none\nFlightGear = Num0\n").expect("parses");
        assert_eq!(old.keys["Walk"], vec!["G"]);
        assert_eq!(old.keys["QuickThrow"], vec!["G"]);
        assert!(old.keys["Horn"].is_empty());
        assert_eq!(old.keys["FlightGear"], vec!["Num0"]);
        let saved = format_ini(&validate_and_normalize(old.clone()).expect("valid"));
        assert!(saved.contains("Horn = none\n"));
        assert_eq!(parse(&saved).expect("saved parses"), validate_and_normalize(old).expect("valid"));
    }

    #[test]
    fn single_key_actions_remain_editable_but_cannot_save_multiple_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bindings.ini");
        assert!(SINGLE_KEY_ACTIONS.contains(&"RightStickMouse"));
        for &action in SINGLE_KEY_ACTIONS {
            let original = format!("{action} = Alt, Z\nFocus = CapsLock, Mouse4\n");
            fs::write(&path, &original).unwrap();
            let mut b = load(&path).unwrap().bindings;
            assert_eq!(b.keys[action], ["Alt", "Z"]);
            let error = save(&path, b.clone()).unwrap_err();
            assert!(error.to_string().contains(action));
            assert_eq!(fs::read_to_string(&path).unwrap(), original);

            b.keys
                .insert(action.to_owned(), vec!["z".into(), "Z".into()]);
            let mut fixed = save(&path, b).unwrap().bindings;
            assert_eq!(fixed.keys[action], ["Z"]);
            assert_eq!(fixed.keys["Focus"], ["CapsLock", "Mouse4"]);
            fixed.keys.get_mut(action).unwrap().clear();
            save(&path, fixed).unwrap();
            assert!(load(&path).unwrap().bindings.keys[action].is_empty());
        }
    }

    #[test]
    fn normalizes_named_alpha_and_hex_keys() {
        assert_eq!(normalize_key("w").unwrap(), "W");
        assert_eq!(normalize_key("mouse1").unwrap(), "Mouse1");
        assert_eq!(normalize_key("wheelup").unwrap(), "WheelUp");
        assert_eq!(normalize_key("capslock").unwrap(), "CapsLock");
        assert_eq!(normalize_key("f8").unwrap(), "F8");
        assert_eq!(normalize_key("numpad4").unwrap(), "Num4");
        assert_eq!(normalize_key("0xa2").unwrap(), "0xA2");
        assert!(normalize_key("0x00").is_err());
        assert!(normalize_key("0xFF").is_err());
        assert!(normalize_key("NotAKey").is_err());
    }

    #[test]
    fn editing_bindings_preserves_unknown_assignments_with_their_sections() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bindings.ini");
        fs::write(&path, "[Controls]\nA = Comma\n").unwrap();
        let mut edited = load(&path).unwrap().bindings;
        edited.keys.insert("A".to_owned(), vec!["Enter".to_owned()]);
        let updated = "[Controls]\nEnabled = 0\nA = Comma\n[Plugin]\nCustom = 42 # keep\n";
        fs::write(&path, updated).unwrap();
        for _ in 0..2 {
            edited = save(&path, edited).unwrap().bindings;
            assert!(!edited.enabled);
        }
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.ends_with("[Controls]\n[Plugin]\nCustom = 42 # keep\n"));
        assert_eq!(text.matches("Custom =").count(), 1);
        assert_eq!(load(&path).unwrap().bindings.keys["A"], vec!["Enter"]);
    }

    #[test]
    fn legacy_aliases_preserve_overrides_and_unbound_actions() {
        let legacy = "keyboard_driving = off\nvehicle_auto_center = never\n\
                      native_actions = no\nwheel_weapon_switch = 0\n\
                      YawLeft = Q\nAircraftYawLeft = Z\nright_stick_mouse = none\n\
                      Focus = CapsLock\nFocus = Mouse4\n";
        let parsed = parse(legacy).unwrap();
        assert!(!parsed.keyboard_driving);
        assert_eq!(parsed.vehicle_auto_center, "off");
        assert!(!parsed.native_actions);
        assert!(!parsed.wheel_weapon_switch);
        assert_eq!(parsed.keys["AircraftYawLeft"], vec!["Z"]);
        assert!(parsed.keys["RightStickMouse"].is_empty());
        assert_eq!(parsed.keys["Focus"], vec!["CapsLock", "Mouse4"]);
        assert_eq!(parse(&format_ini(&parsed)).unwrap(), parsed);
    }

    #[test]
    fn reads_what_the_game_writes() {
        // Named keys and punctuation emitted by the in-game F10 menu.
        for name in [
            "Mouse1", "Mouse5", "WheelUp", "Backspace", "LShift", "RCtrl", "LAlt", "CapsLock", "Esc",
            "PageUp", "Insert", "Num0", "F12", "Semicolon", "Equals", "Comma", "Minus", "Period",
            "Slash", "Grave", "LBracket", "Backslash", "RBracket", "Quote", "0x7C",
        ] {
            assert!(normalize_key(name).is_ok(), "{name}");
        }
        assert_eq!(normalize_key("Comma").unwrap(), "0xBC");
        assert_eq!(normalize_key("tilde").unwrap(), "0xC0");
        assert_eq!(normalize_key("LBracket").unwrap(), "0xDB");
        assert_eq!(normalize_key("Quote").unwrap(), "0xDE");
        assert_eq!(normalize_key("LeftMouse").unwrap(), "Mouse1");
        assert_eq!(normalize_key("Spacebar").unwrap(), "Space");
        assert_eq!(normalize_key("LControl").unwrap(), "LCtrl");
        assert_eq!(normalize_key("arrow_up").unwrap(), "Up");

        // An older file: a section header, an unknown key and old names, as the game reads it.
        let legacy = "[Controls]\nMouseSensitivity = 0.002\nUnknownLegacyKey = 123\n\
                      YawLeft = Z\nquick_throw = Grave\nA = Shift, Comma\nLookUp = I\n";
        let parsed = parse(legacy).expect("legacy ini should parse");
        assert_eq!(parsed.aim_sensitivity, 0.002);
        assert_eq!(parsed.keys["AircraftYawLeft"], vec!["Z"]);
        assert_eq!(parsed.keys["QuickThrow"], vec!["0xC0"]);
        assert_eq!(parsed.keys["A"], vec!["Shift", "0xBC"]);
        assert_eq!(parsed.keys["LookUp"], vec!["I"]);
        assert_eq!(parse(&format_ini(&parsed)).unwrap(), parsed);
        assert!(parse("A = NotAKey\n").is_err());
        assert!(parse("just text\n").is_err());
    }

    #[test]
    fn settings_a_file_leaves_out_keep_the_games_defaults() {
        // The game (crates/larp-hle gameinput/mnk.rs `parse_bindings`) reads a
        // missing Sensitivity as 0.045 and a missing SprintMode as tap. Saving
        // writes both lines, so loading must not turn them into other values.
        let parsed = parse("MoveUp = W\nSprint = Shift\n").unwrap();
        assert_eq!(parsed.sensitivity, 0.045);
        assert_eq!(parsed.sprint_mode, "tap");
        let text = format_ini(&parsed);
        assert!(text.contains("\nSensitivity = 0.045\n"), "{text}");
        assert!(text.contains("\nSprintMode = tap\n"), "{text}");
    }

    #[test]
    fn an_unbound_row_does_not_remove_keys_from_another_row() {
        // The game adds the keys of every row of a button, axis, Sprint or
        // Focus; a `none` row adds nothing and removes nothing.
        let parsed = parse("A = Shift\nA = none\nSprint = none\nSprint = Z\nFocus = Mouse4\nFocus = off\n").unwrap();
        assert_eq!(parsed.keys["A"], vec!["Shift"]);
        assert_eq!(parsed.keys["Sprint"], vec!["Z"]);
        assert_eq!(parsed.keys["Focus"], vec!["Mouse4"]);
        // Single-key actions: the last row wins, `none` included.
        assert!(parse("Headlights = H\nHeadlights = none\n").unwrap().keys["Headlights"].is_empty());
    }
}
