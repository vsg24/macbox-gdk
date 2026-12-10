//! PC bindings, input-device handoff, and mouse-to-stick drag.

use std::collections::BTreeMap;
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::{Arc, LazyLock, RwLock};

use super::{
    A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, MouseInput, PADS, PadState, RIGHT,
    RIGHT_SHOULDER, RIGHT_STICK, Seat, UP, VIEW, X, Y,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(super) enum Mode {
    #[default]
    Auto,
    MouseKeyboard,
    Pad,
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug)]
pub(super) enum Prompts {
    Auto,
    Keys,
    Pad,
}

const BUTTONS: &[(&str, u32)] = &[
    ("confirm", A),
    ("jump", A),
    ("sprint", LEFT_STICK),
    ("crouch", B),
    ("cancel", B),
    ("reload", B),
    ("melee", X),
    ("interact", Y),
    ("weapon_wheel", LEFT_SHOULDER),
    ("cover", RIGHT_SHOULDER),
    ("look_behind", RIGHT_STICK),
    ("focus", LEFT_STICK | RIGHT_STICK),
    ("view", VIEW),
    ("pause", MENU),
    ("dpad_up", UP),
    ("dpad_down", DOWN),
    ("dpad_left", LEFT),
    ("dpad_right", RIGHT),
];

#[cfg(any(windows, test))]
const COMMON: &[(&str, &str)] = &[
    ("move_up", "W"),
    ("move_down", "S"),
    ("move_left", "A"),
    ("move_right", "D"),
    ("look_up", "I"),
    ("look_down", "K"),
    ("look_left", "J"),
    ("look_right", "L"),
    ("confirm", "Enter"),
    ("cancel", "Backspace"),
    ("pause", "Esc, P"),
    ("weapon_wheel", "Tab"),
    ("dpad_down", "Down"),
    ("dpad_left", "Left"),
    ("dpad_right", "Right"),
    ("handbrake", "Space"),
    ("aim_key", "Mouse2"),
    ("shoot_key", "Mouse1"),
];

#[cfg(any(windows, test))]
const CLASSIC: &[(&str, &str)] = &[
    ("dpad_up", "Up, T"),
    ("walk", "G"),
    ("view", "V, M"),
    ("jump", "Space"),
    ("sprint", "Shift"),
    ("crouch", "Ctrl"),
    ("melee", "B"),
    ("interact", "F, E"),
    ("cover", "Q, Mouse3"),
    ("look_behind", "C"),
    ("focus", "CapsLock"),
    ("aim_key", "Mouse2, Z"),
    ("shoot_key", "Mouse1, X"),
    ("horn", "G"),
    ("radio_wheel", "Q"),
    ("headlights", "H"),
    ("lean_up", "Shift"),
    ("lean_down", "Ctrl"),
    ("left_stick_drag", "Mouse4"),
    ("right_stick_drag", "R, Mouse5"),
    ("flight_throttle_up", "W, NumAdd"),
    ("flight_throttle_down", "S, NumSubtract"),
    ("flight_yaw_left", "A, Num7"),
    ("flight_yaw_right", "D, Num9"),
    ("flight_pitch_down", "Num8, I"),
    ("flight_pitch_up", "Num5, K"),
    ("flight_roll_left", "Num4, J"),
    ("flight_roll_right", "Num6, L"),
    ("flight_fire", "Space, Num0"),
    ("flight_gear", "G"),
];

#[cfg(any(windows, test))]
const MODERN: &[(&str, &str)] = &[
    ("dpad_up", "Up"),
    ("walk", "LAlt"),
    ("view", "V"),
    ("confirm", "Enter, Shift"),
    ("jump", "Space"),
    ("crouch", "LCtrl, C"),
    ("reload", "R"),
    ("interact", "F"),
    ("cover", "Q, E"),
    ("look_behind", "Z, Mouse3"),
];

const FLIGHT: &[(&str, u32)] = &[
    ("flight_yaw_left", X),
    ("flight_yaw_right", B),
    ("flight_fire", RIGHT_SHOULDER),
    ("flight_gear", LEFT_STICK),
    ("flight_throttle_up", 0),
    ("flight_throttle_down", 0),
    ("flight_pitch_down", 0),
    ("flight_pitch_up", 0),
    ("flight_roll_left", 0),
    ("flight_roll_right", 0),
];

#[derive(Debug)]
pub(super) struct Controls {
    keys: BTreeMap<&'static str, Vec<u8>>,
    classic: bool,
    pub mode: Mode,
    pub invert_y: bool,
    #[cfg(windows)]
    pub invert_wheel: bool,
    #[cfg(windows)]
    pub sensitivity: Option<f64>,
    #[cfg(windows)]
    pub deadzone: Option<f64>,
    pub flight_mouse: bool,
    pub keyboard_driving: bool,
    #[cfg(windows)]
    pub prompts: Prompts,
    #[cfg(windows)]
    pub vehicle_auto_center: bool,
    drag_range: f32,
}

impl Controls {
    #[cfg(any(windows, test))]
    pub fn parse(text: &str) -> Self {
        let values: BTreeMap<_, _> = text
            .trim_start_matches('\u{feff}')
            .lines()
            .filter_map(|line| {
                let (key, value) = line.split(['#', ';']).next()?.split_once('=')?;
                Some((
                    key.trim().to_ascii_lowercase(),
                    value.trim().to_ascii_lowercase(),
                ))
            })
            .collect();
        let get = |key| values.get(key).map(String::as_str);
        let boolean = |key, default| match get(key) {
            Some("0" | "off" | "false" | "no") => false,
            Some("1" | "on" | "true" | "yes") => true,
            _ => default,
        };
        let float = |key, min, max| {
            get(key)
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|value| *value >= min && *value <= max)
        };
        let classic = get("profile") != Some("modern")
            && !(get("profile") == Some("custom") && get("base_profile") == Some("modern"));
        let preset = if classic { CLASSIC } else { MODERN };
        let mut keys: BTreeMap<_, _> = COMMON
            .iter()
            .chain(preset)
            .map(|&(name, default)| (name, parse_keys(default).expect("valid built-in key")))
            .collect();
        for name in COMMON
            .iter()
            .chain(CLASSIC)
            .chain(MODERN)
            .map(|&(name, _)| name)
        {
            if let Some(binding) = get(name).and_then(parse_keys) {
                keys.insert(name, binding);
            }
        }
        Self {
            keys,
            classic,
            mode: match get("mode") {
                Some("mnk") => Mode::MouseKeyboard,
                Some("pad") => Mode::Pad,
                _ => Mode::Auto,
            },
            invert_y: boolean("invert_y", false),
            #[cfg(windows)]
            invert_wheel: boolean("invert_wheel", false),
            #[cfg(windows)]
            sensitivity: float("mouse_sensitivity", 0.001, 8.0),
            #[cfg(windows)]
            deadzone: float("mouse_deadzone", 0.0, 0.45),
            flight_mouse: boolean("flight_mouse", false),
            // Existing MacBox drivers keep their automatic W/S mapping under Modern PC.
            keyboard_driving: boolean("keyboard_driving", true),
            #[cfg(windows)]
            prompts: match get("prompts") {
                Some("keys") => Prompts::Keys,
                Some("pad" | "off") => Prompts::Pad,
                _ => Prompts::Auto,
            },
            #[cfg(windows)]
            vehicle_auto_center: boolean("vehicle_auto_center", true),
            drag_range: float("stick_drag_range", 16.0, 4000.0).unwrap_or(400.0) as f32,
        }
    }

    #[cfg(windows)]
    pub fn wheel_buttons(&self) -> [u32; 2] {
        if self.classic {
            [LEFT, RIGHT]
        } else {
            [LEFT_SHOULDER, RIGHT_SHOULDER]
        }
    }

    #[cfg(windows)]
    pub fn prompt_keys(&self) -> Vec<(super::prompts::pad::PadControl, Vec<u8>)> {
        use super::prompts::pad::PadControl as C;
        C::ALL
            .iter()
            .copied()
            .map(|control| {
                let names: &[&str] = match control {
                    C::Menu => &["pause"],
                    C::View => &["view"],
                    C::A if self.classic => &["confirm", "jump"],
                    C::A => &["confirm"],
                    C::B if self.classic => &["cancel", "crouch", "reload"],
                    C::B => &["cancel", "reload"],
                    C::X if self.classic => &["melee"],
                    C::X => &["jump", "melee"],
                    C::Y => &["interact"],
                    C::Up => &["dpad_up"],
                    C::Down => &["dpad_down"],
                    C::Left => &["dpad_left"],
                    C::Right => &["dpad_right"],
                    C::LeftShoulder => &["weapon_wheel"],
                    C::RightShoulder => &["cover"],
                    C::LeftStick if self.classic => &["sprint"],
                    C::LeftStick => &["crouch", "sprint"],
                    C::RightStick => &["look_behind"],
                    C::LeftTrigger => &["aim_key"],
                    C::RightTrigger => &["shoot_key"],
                    C::LeftStickUp => &["move_up"],
                    C::LeftStickDown => &["move_down"],
                    C::LeftStickLeft => &["move_left"],
                    C::LeftStickRight => &["move_right"],
                    C::RightStickUp => &["look_up"],
                    C::RightStickDown => &["look_down"],
                    C::RightStickLeft => &["look_left"],
                    C::RightStickRight => &["look_right"],
                };
                let keys = names
                    .iter()
                    .filter_map(|name| self.keys.get(name))
                    .flatten()
                    .copied()
                    .collect();
                (control, keys)
            })
            .collect()
    }

    pub fn map(
        &self,
        keys: &[KeyState],
        mouse: MouseInput,
        seat: Seat,
        drag: &mut Drag,
    ) -> PadState {
        let held = |key| keyboard_held(keys, key) || mouse.key_held(key);
        let active = |name| {
            self.keys
                .get(name)
                .is_some_and(|keys| keys.iter().copied().any(held))
        };
        let driving = seat == Seat::Driver && self.keyboard_driving;
        let flying =
            seat == Seat::Pilot && FLIGHT.iter().any(|(name, _)| self.keys.contains_key(name));
        let contextual = if driving {
            &[
                ("handbrake", A),
                ("horn", LEFT_STICK),
                ("radio_wheel", LEFT),
                ("headlights", X),
                ("lean_up", 0),
                ("lean_down", 0),
            ][..]
        } else if flying {
            FLIGHT
        } else {
            &[]
        };
        let claimed = |key| {
            contextual
                .iter()
                .any(|(name, _)| self.keys.get(name).is_some_and(|keys| keys.contains(&key)))
        };
        let regular = |name| {
            self.keys
                .get(name)
                .is_some_and(|keys| keys.iter().copied().any(|key| held(key) && !claimed(key)))
        };
        let axis = |positive, negative| f32::from(active(positive)) - f32::from(active(negative));
        let regular_axis =
            |positive, negative| f32::from(regular(positive)) - f32::from(regular(negative));
        let mut buttons = mouse.pad.buttons;
        for &(name, mut bit) in BUTTONS {
            if !self.classic {
                bit = match name {
                    "jump" => X,
                    "crouch" => LEFT_STICK,
                    _ => bit,
                };
            }
            if regular(name) {
                buttons |= bit;
            }
        }
        for &(name, bit) in contextual {
            if active(name) {
                buttons |= if name == "handbrake" && !self.classic {
                    X
                } else {
                    bit
                };
            }
        }
        let walk = if regular("walk") { 0.42 } else { 1.0 };
        let mut result = PadState {
            buttons,
            left_x: regular_axis("move_right", "move_left") * walk,
            left_y: regular_axis("move_up", "move_down") * walk,
            right_x: (regular_axis("look_right", "look_left") + mouse.pad.right_x).clamp(-1.0, 1.0),
            right_y: (regular_axis("look_up", "look_down") + mouse.pad.right_y).clamp(-1.0, 1.0),
            left_trigger: f32::from(regular("aim_key")),
            right_trigger: f32::from(regular("shoot_key")),
        };
        if driving {
            let keyboard_trigger = |name| {
                self.keys.get(name).is_some_and(|binding| {
                    binding
                        .iter()
                        .any(|&key| keyboard_held(keys, key) && !claimed(key))
                })
            };
            result.left_trigger = f32::from(active("move_down") || keyboard_trigger("aim_key"));
            result.right_trigger = f32::from(active("move_up") || keyboard_trigger("shoot_key"));
            result.left_y = axis("lean_up", "lean_down");
            let wheel_open = active("weapon_wheel");
            if (wheel_open && mouse.key_held(0x04))
                || (self.classic && !wheel_open && mouse.key_held(0x01))
            {
                result.buttons |= RIGHT_SHOULDER;
            }
        } else if flying {
            result.left_trigger = result
                .left_trigger
                .max(f32::from(active("flight_throttle_down")));
            result.right_trigger = result
                .right_trigger
                .max(f32::from(active("flight_throttle_up")));
            result.left_x = axis("flight_roll_right", "flight_roll_left");
            result.left_y = axis("flight_pitch_down", "flight_pitch_up");
            if mouse.captured && self.flight_mouse {
                result.left_x = (result.left_x + mouse.pad.right_x).clamp(-1.0, 1.0);
                result.left_y = (result.left_y + mouse.pad.right_y).clamp(-1.0, 1.0);
                (result.right_x, result.right_y) = (0.0, 0.0);
            }
        }

        drag.left_held = mouse.captured && active("left_stick_drag");
        let left = drag.left.update(drag.left_held, mouse, self);
        let right = drag
            .right
            .update(mouse.captured && active("right_stick_drag"), mouse, self);
        if let Some(pos) = left {
            (result.left_x, result.left_y) = pos;
        }
        if left.is_some() || right.is_some() {
            (result.right_x, result.right_y) = right.unwrap_or((0.0, 0.0));
        }
        result
    }
}

#[cfg(any(windows, test))]
fn parse_keys(text: &str) -> Option<Vec<u8>> {
    if matches!(text.trim(), "" | "none" | "unbound") {
        return Some(Vec::new());
    }
    text.split(',').map(|key| virtual_key(key.trim())).collect()
}

#[cfg(any(windows, test))]
fn virtual_key(key: &str) -> Option<u8> {
    let key = key.to_ascii_uppercase();
    let bytes = key.as_bytes();
    if bytes.len() == 1 && bytes[0].is_ascii_alphanumeric() {
        return Some(bytes[0]);
    }
    if let Some(n) = key
        .strip_prefix("NUM")
        .filter(|n| n.len() == 1)
        .and_then(|n| n.parse::<u8>().ok())
    {
        return Some(0x60 + n);
    }
    if let Some(n) = key
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|n| (1..=24).contains(n))
    {
        return Some(0x6f + n);
    }
    Some(match key.as_str() {
        "MOUSE1" => 1,
        "MOUSE2" => 2,
        "MOUSE3" => 4,
        "MOUSE4" => 5,
        "MOUSE5" => 6,
        "BACKSPACE" => 8,
        "TAB" => 9,
        "ENTER" => 0x0d,
        "SHIFT" => 0x10,
        "CTRL" => 0x11,
        "ALT" => 0x12,
        "CAPSLOCK" => 0x14,
        "ESC" => 0x1b,
        "SPACE" => 0x20,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        "LSHIFT" => 0xa0,
        "RSHIFT" => 0xa1,
        "LCTRL" => 0xa2,
        "RCTRL" => 0xa3,
        "LALT" => 0xa4,
        "RALT" => 0xa5,
        "NUMADD" => 0x6b,
        "NUMSUBTRACT" => 0x6d,
        _ => return None,
    })
}

pub(super) fn keyboard_held(keys: &[KeyState], key: u8) -> bool {
    keys.iter().any(|state| match key {
        0x10 => matches!(state.virtual_key, 0x10 | 0xa0 | 0xa1),
        0x11 => matches!(state.virtual_key, 0x11 | 0xa2 | 0xa3),
        0x12 => matches!(state.virtual_key, 0x12 | 0xa4 | 0xa5),
        _ => state.virtual_key == key,
    })
}

#[derive(Default)]
pub(super) struct Drag {
    pub left_held: bool,
    left: DragStick,
    right: DragStick,
}

#[derive(Default)]
struct DragStick((f32, f32));

impl DragStick {
    fn update(&mut self, held: bool, mouse: MouseInput, settings: &Controls) -> Option<(f32, f32)> {
        if !held {
            self.0 = (0.0, 0.0);
            return None;
        }
        let (x, y) = self.0;
        let x = x + mouse.dx as f32 / settings.drag_range;
        let dy = mouse.dy as f32 / settings.drag_range;
        let y = if settings.invert_y { y + dy } else { y - dy };
        let length = x.hypot(y);
        let divisor = length.max(1.0);
        self.0 = (x / divisor, y / divisor);
        if length < 0.025 {
            return Some((0.0, 0.0));
        }
        let output = (0.18 + 0.82 * length.min(1.0)) / length;
        Some((x * output, y * output))
    }
}

#[derive(Default)]
pub(super) struct Handoff {
    active: Option<(usize, u64)>,
    previous: [Option<PadState>; PADS],
}

impl Handoff {
    pub fn pad_active(&mut self, pads: &[Option<PadState>; PADS], keyboard_mouse_active: bool, now: u64) -> bool {
        let previous = std::mem::replace(&mut self.previous, *pads);
        if keyboard_mouse_active {
            self.active = None;
            return false;
        }

        // After a mouse or keyboard takeover, an unchanged held button, stick,
        // or trigger must not reclaim control on the next poll.
        if let Some(slot) = pads.iter().zip(previous).enumerate().find_map(|(slot, (pad, before))| {
            let pad = (*pad)?;
            let before = before.unwrap_or_default();
            let continuing = self.active.is_some_and(|(active, _)| active == slot);
            let trigger = |value: f32, old| {
                value > 0.08 && (continuing || old <= 0.08 || value - old > 0.08)
            };
            let stick = |x: f32, y: f32, old_x: f32, old_y: f32| {
                x.hypot(y) > 0.18
                    && (continuing || old_x.hypot(old_y) <= 0.18 || (x - old_x).hypot(y - old_y) > 0.10)
            };
            let buttons = if continuing { pad.buttons } else { pad.buttons & !before.buttons };
            (buttons != 0
                || trigger(pad.left_trigger, before.left_trigger)
                || trigger(pad.right_trigger, before.right_trigger)
                || stick(pad.left_x, pad.left_y, before.left_x, before.left_y)
                || stick(pad.right_x, pad.right_y, before.right_x, before.right_y))
                .then_some(slot)
        }) {
            self.active = Some((slot, now));
        }
        self.active = self.active.filter(|&(slot, when)| {
            pads[slot].is_some() && now.saturating_sub(when) < 300_000
        });
        self.active.is_some()
    }
}

#[cfg(windows)]
pub(super) fn file_path() -> Option<PathBuf> {
    std::env::var_os("MACBOX_CONTROLS_FILE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

#[cfg(windows)]
static CONTROLS: LazyLock<RwLock<Arc<Controls>>> = LazyLock::new(|| {
    let text = file_path()
        .map(std::fs::read_to_string)
        .and_then(Result::ok)
        .unwrap_or_default();
    RwLock::new(Arc::new(with_environment(&text)))
});

#[cfg(windows)]
pub(super) fn current() -> Arc<Controls> {
    Arc::clone(&CONTROLS.read().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(windows)]
fn with_environment(text: &str) -> Controls {
    let mut controls = Controls::parse(text);
    if let Ok(value) = std::env::var("MACBOX_CONTROLS") {
        controls.mode = match value.trim() {
            "mnk" => Mode::MouseKeyboard,
            "pad" => Mode::Pad,
            "auto" => Mode::Auto,
            _ => controls.mode,
        };
    }
    if let Ok(value) = std::env::var("MACBOX_PROMPTS") {
        controls.prompts = match value.trim() {
            "auto" => Prompts::Auto,
            "keys" => Prompts::Keys,
            "pad" | "off" => Prompts::Pad,
            _ => controls.prompts,
        };
    }
    if let Ok(value) = std::env::var("MACBOX_VEHICLE_AUTO_CENTER") {
        controls.vehicle_auto_center = !matches!(value.trim(), "0" | "off" | "false");
    }
    controls
}

#[cfg(windows)]
pub(super) fn load_text(text: &str) {
    *CONTROLS.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(with_environment(text));
}

#[cfg(windows)]
pub(super) fn template(profile: &str, previous: &str) -> String {
    use std::fmt::Write;

    let bindings: BTreeMap<_, _> = COMMON
        .iter()
        .chain(if profile == "modern" { MODERN } else { CLASSIC })
        .copied()
        .collect();
    let mut out = format!("profile = {profile}\n");
    for (key, default) in OPTIONS {
        let value = previous
            .lines()
            .filter_map(|line| line.split(['#', ';']).next()?.split_once('='))
            .filter(|(name, _)| name.trim().eq_ignore_ascii_case(key))
            .map(|(_, value)| value.trim())
            .next_back()
            .unwrap_or(default);
        let _ = writeln!(out, "{key} = {value}");
    }
    out.push_str("\n# Bindings accept comma-separated keys or none.\n");
    for (key, value) in bindings {
        let _ = writeln!(out, "{key} = {value}");
    }
    out
}

#[cfg(windows)]
const OPTIONS: &[(&str, &str)] = &[
    ("mode", "auto"),
    ("mouse_sensitivity", "1.5"),
    ("mouse_deadzone", "0.16"),
    ("invert_y", "0"),
    ("invert_wheel", "0"),
    ("keyboard_driving", "1"),
    ("flight_mouse", "0"),
    ("stick_drag_range", "400"),
    ("prompts", "auto"),
    ("vehicle_auto_center", "1"),
];

#[cfg(windows)]
pub(super) fn shareable(text: &str) -> String {
    text.lines()
        .filter(|line| {
            let Some((key, _)) = line.split_once('=') else {
                return false;
            };
            let key = key.trim();
            ["profile", "base_profile"].contains(&key)
                || OPTIONS
                    .iter()
                    .chain(COMMON)
                    .chain(CLASSIC)
                    .chain(MODERN)
                    .any(|(name, _)| key.eq_ignore_ascii_case(name))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(windows)]
pub(super) fn normalize_profile(text: &str) -> String {
    let active = Controls::parse(text);
    let profile = if active.classic { "classic" } else { "modern" };
    let preset = Controls::parse(&format!("profile = {profile}"));
    if active.keys == preset.keys {
        return text.to_owned();
    }
    let remaining = text
        .lines()
        .filter(|line| {
            !line.split_once('=').is_some_and(|(key, _)| {
                ["profile", "base_profile"]
                    .iter()
                    .any(|name| key.trim().eq_ignore_ascii_case(name))
            })
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("profile = custom\nbase_profile = {profile}\n{remaining}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(keys: &[u8]) -> Vec<KeyState> {
        keys.iter()
            .map(|&virtual_key| KeyState {
                virtual_key,
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn classic_modern_and_custom_bindings_map_through_the_same_path() {
        let mouse = MouseInput {
            captured: true,
            buttons: 4,
            ..Default::default()
        };
        let mut drag = Drag::default();
        let classic = Controls::parse("");
        let state = classic.map(
            &keys(&[0xa0, 0x20, 0x09, b'T']),
            mouse,
            Seat::Regular,
            &mut drag,
        );
        assert_eq!(
            state.buttons,
            LEFT_STICK | A | LEFT_SHOULDER | RIGHT_SHOULDER | UP
        );
        let modern = Controls::parse("profile = modern");
        assert_eq!(
            modern
                .map(
                    &keys(&[0xa0, 0x20]),
                    MouseInput::default(),
                    Seat::Regular,
                    &mut drag
                )
                .buttons,
            A | X
        );
        let custom = Controls::parse(
            "profile = custom\nbase_profile = modern\njump = none\nmove_up = W, Num8\nshoot_key = Mouse3",
        );
        let state = custom.map(&keys(&[0x68, 0x20]), mouse, Seat::Regular, &mut drag);
        assert_eq!(state.left_y, 1.0);
        assert_eq!(state.right_trigger, 1.0);
        assert_eq!(state.buttons, RIGHT_STICK);
    }

    #[test]
    fn flight_and_vehicle_bindings_claim_keys_only_in_the_correct_seat() {
        let config = Controls::parse("flight_mouse=1");
        let mut drag = Drag::default();
        let mouse = MouseInput {
            captured: true,
            pad: PadState {
                right_y: 0.3,
                ..Default::default()
            },
            ..Default::default()
        };
        let board = keys(&[b'W', b'A', b'I', b'G', 0x20]);
        let flight = config.map(&board, mouse, Seat::Pilot, &mut drag);
        assert_eq!(flight.right_trigger, 1.0);
        assert_eq!(flight.buttons, X | LEFT_STICK | RIGHT_SHOULDER);
        assert_eq!(flight.left_y, 1.0);
        assert_eq!(flight.right_y, 0.0);
        let drive = config.map(
            &keys(&[b'W', b'G', b'Q', b'H', 0x20, 0xa2]),
            mouse,
            Seat::Driver,
            &mut drag,
        );
        assert_eq!(drive.left_y, -1.0);
        assert_eq!(drive.buttons, A | LEFT_STICK | LEFT | X);
        let walking = config.map(&keys(b"WQ"), mouse, Seat::Regular, &mut drag);
        assert_eq!(walking.left_y, 1.0);
        assert_eq!(walking.right_trigger, 0.0);
        assert_eq!(walking.buttons, RIGHT_SHOULDER);
    }

    #[test]
    fn puzzle_drag_holds_position_and_recenters_on_release() {
        let config = Controls::parse("");
        let mut drag = Drag::default();
        let mut mouse = MouseInput {
            captured: true,
            buttons: 8,
            dx: 400.0,
            pad: PadState {
                right_y: 0.5,
                ..Default::default()
            },
            ..Default::default()
        };
        let sample = config.map(&[], mouse, Seat::Regular, &mut drag);
        assert_eq!((sample.left_x, sample.right_y), (1.0, 0.0));
        mouse.dx = 0.0;
        assert_eq!(config.map(&[], mouse, Seat::Regular, &mut drag).left_x, 1.0);
        mouse.buttons = 0;
        let sample = config.map(&[], mouse, Seat::Regular, &mut drag);
        assert_eq!((sample.left_x, sample.right_y), (0.0, 0.5));
    }

    #[test]
    fn controller_handoff_waits_for_idle_and_ends_on_disconnect() {
        let mut handoff = Handoff::default();
        let active = Some(PadState {
            left_x: 1.0,
            ..Default::default()
        });
        let mut pads = [None; PADS];
        pads[0] = active;
        assert!(handoff.pad_active(&pads, false, 0));
        pads[0] = Some(PadState::default());
        assert!(handoff.pad_active(&pads, false, 299_999));
        assert!(!handoff.pad_active(&pads, false, 300_000));
        pads[0] = active;
        assert!(handoff.pad_active(&pads, false, 400_000));
        pads[0] = None;
        assert!(!handoff.pad_active(&pads, false, 400_001));
    }

    #[cfg(windows)]
    #[test]
    fn sharing_controls_keeps_local_paths_out_and_preset_edits_become_custom() {
        let edited = "profile = modern\njump = Q\nmouse_sensitivity = 2\ncache_dir = C:\\secret\n";
        let settings = normalize_profile(edited);
        assert!(settings.starts_with("profile = custom\nbase_profile = modern\n"));
        let shared = shareable(&settings);
        assert!(!shared.contains("cache_dir"));
        assert!(shared.contains("mouse_sensitivity = 2"));
        assert_eq!(Controls::parse(&shared).keys, Controls::parse(edited).keys);
    }
}
