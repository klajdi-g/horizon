//! `config/spatial_gui-client.toml`: the settings of the original mod that this port keeps,
//! under the same names in snake case. The file is read with a small parser for the plain
//! `key = value` subset the default file uses (booleans, numbers, strings and string arrays,
//! in `[sections]`), so the mod needs no dependency beyond the API.

/// The file the game writes on first run, and every key's default.
pub const DEFAULT: &str = r#"# Spatial GUI: screens shown on a plane in the world.
# A port of tastytrash's Spatial GUI (MIT). Values are read when the game starts and when the
# file changes.

[general]
enabled = true
# "third_person" pulls the camera behind the player; "first_person" keeps it at the eyes.
view_mode = "third_person"
# Use first person while the game's camera is in first person, third person otherwise.
auto_detect_camera_mode = false
# In first person, aim with the crosshair (mouse look) instead of a free cursor.
use_crosshair_for_first_person = true
# Swap the third-person screen and camera to the player's other side.
mirror_third_person = false
hide_hud = false
hide_hotbar = false
hide_hands_in_first_person = false

[screens]
# The player's own inventory (and the creative inventory).
inventory = true
# Containers the server opens: chests, furnaces, crafting tables...
containers = true
# Every screen in the world, menus included.
all_screens = false
# Screen ids (inventory, creative, chat, paused...) or menu ids (minecraft:generic_9x3...)
# always or never shown in the world.
enabled_screens = []
disabled_screens = []

[appearance]
# 0 to 255.
screen_alpha = 255
linear_filtering = true
drop_shadow = true
drop_shadow_alpha = 120
drop_shadow_horizontal_offset = 0.008
drop_shadow_vertical_offset = -0.012
drop_shadow_depth_offset = 0.002

[third_person]
screen_distance = 2.5
screen_side_offset = -0.6
screen_height_offset = -0.4
screen_yaw_offset = 160.0
screen_pitch_offset = 0.0
screen_scale = 3.5
curved_screen = false
curved_screen_arc_degrees = 30
camera_distance = 1.7
camera_side_offset = -1.2
camera_height_offset = 1.5
camera_orbit_yaw = 0.0
camera_target_pitch = 10.0
# The camera follows the cursor a little (degrees per window half-width / half-height).
parallax = true
mouse_sensitivity_yaw = 0.1
mouse_sensitivity_pitch = 0.03

[first_person]
screen_distance = 1.5
screen_side_offset = 0.0
screen_height_offset = 0.0
screen_yaw_offset = 180.0
screen_pitch_offset = 0.0
screen_scale = 1.8
curved_screen = false
curved_screen_arc_degrees = 30
pitch_clamp = 40
parallax = true
mouse_sensitivity_yaw = 0.4
mouse_sensitivity_pitch = 0.12

[animation]
close_animation = true
fade = true
fade_duration_ms = 150
scale = true
open_duration_ms = 300
start_scale_percent = 75
# linear, sine, quad, cubic, back, elastic
easing = "back"
transition_duration_ms = 300
transition_skip_percent = 15

[fov]
override_fov = false
# "absolute": target_fov degrees; "percent": target_fov_percent of the current field of view.
mode = "absolute"
target_fov = 70
target_fov_percent = 100
"#;

/// How the camera is placed while a screen is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    FirstPerson,
    ThirdPerson,
}

/// An easing curve for the open and close animations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    Linear,
    Sine,
    Quad,
    Cubic,
    Back,
    Elastic,
}

impl Easing {
    /// The eased `t` (0 to 1), an ease-out like the original's.
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::Sine => (t * std::f32::consts::FRAC_PI_2).sin(),
            Easing::Quad => 1.0 - (1.0 - t) * (1.0 - t),
            Easing::Cubic => 1.0 - (1.0 - t).powi(3),
            Easing::Back => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
            Easing::Elastic => {
                if t == 0.0 || t == 1.0 {
                    t
                } else {
                    let c4 = 2.0 * std::f32::consts::PI / 3.0;
                    2f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * c4).sin() + 1.0
                }
            }
        }
    }
}

/// The screen's placement for one view mode.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub distance: f64,
    pub side: f64,
    pub height: f64,
    pub yaw_offset: f32,
    pub pitch_offset: f32,
    pub scale: f32,
    pub curved: bool,
    pub arc_degrees: f32,
    pub parallax: bool,
    pub sensitivity_yaw: f32,
    pub sensitivity_pitch: f32,
}

/// Every setting the port reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub enabled: bool,
    pub view_mode: ViewMode,
    pub auto_detect_camera_mode: bool,
    pub use_crosshair: bool,
    pub mirror: bool,
    pub hide_hud: bool,
    pub hide_hotbar: bool,
    pub hide_hands: bool,

    pub inventory: bool,
    pub containers: bool,
    pub all_screens: bool,
    pub enabled_screens: Vec<String>,
    pub disabled_screens: Vec<String>,

    pub screen_alpha: f32,
    pub linear: bool,
    pub drop_shadow: bool,
    pub drop_shadow_alpha: f32,
    pub shadow_offset: [f32; 3],

    pub third: Placement,
    pub camera_distance: f64,
    pub camera_side: f64,
    pub camera_height: f64,
    pub camera_orbit_yaw: f32,
    pub camera_target_pitch: f32,

    pub first: Placement,
    pub pitch_clamp: f32,

    pub close_animation: bool,
    pub fade: bool,
    pub fade_ms: f32,
    pub scale_animation: bool,
    pub open_ms: f32,
    pub start_scale: f32,
    pub easing: Easing,
    pub transition_ms: f32,
    pub transition_skip: f32,

    pub override_fov: bool,
    pub fov_percent: bool,
    pub target_fov: f32,
    pub target_fov_percent: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings::parse(DEFAULT)
    }
}

/// A parsed value.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<String>),
}

/// `section.key = value` pairs of a TOML file's plain subset; lines it can't read are skipped.
fn entries(text: &str) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let mut section = String::new();
    for line in text.lines() {
        let line = strip_comment(line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().trim_matches('"');
        let Some(value) = value_of(value.trim()) else {
            continue;
        };
        let key = if section.is_empty() {
            key.to_owned()
        } else {
            format!("{section}.{key}")
        };
        out.push((key, value));
    }
    out
}

/// The line up to a `#` outside quotes.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

fn value_of(text: &str) -> Option<Value> {
    match text {
        "true" => return Some(Value::Bool(true)),
        "false" => return Some(Value::Bool(false)),
        _ => {}
    }
    if let Some(inner) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        let items = inner
            .split(',')
            .map(str::trim)
            .filter(|i| !i.is_empty())
            .filter_map(|i| match value_of(i) {
                Some(Value::Text(t)) => Some(t),
                _ => None,
            })
            .collect();
        return Some(Value::List(items));
    }
    if let Some(inner) = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .or_else(|| text.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')))
    {
        return Some(Value::Text(inner.to_owned()));
    }
    text.replace('_', "").parse().ok().map(Value::Number)
}

/// Values looked up by key, falling back to the defaults' when missing or of another kind.
struct Table {
    read: Vec<(String, Value)>,
    defaults: Vec<(String, Value)>,
}

impl Table {
    fn get(&self, key: &str) -> &Value {
        let find = |list: &'_ [(String, Value)]| -> Option<usize> {
            list.iter().rposition(|(k, _)| k == key)
        };
        let default = find(&self.defaults).map(|i| &self.defaults[i].1);
        let read = find(&self.read).map(|i| &self.read[i].1);
        match (read, default) {
            (Some(r), Some(d)) if std::mem::discriminant(r) == std::mem::discriminant(d) => r,
            (_, Some(d)) => d,
            (Some(r), None) => r,
            (None, None) => panic!("spatial_gui: no default for {key}"),
        }
    }
    fn bool(&self, key: &str) -> bool {
        matches!(self.get(key), Value::Bool(true))
    }
    fn num(&self, key: &str) -> f64 {
        match self.get(key) {
            Value::Number(n) if n.is_finite() => *n,
            _ => 0.0,
        }
    }
    fn f32(&self, key: &str) -> f32 {
        self.num(key) as f32
    }
    fn text(&self, key: &str) -> String {
        match self.get(key) {
            Value::Text(t) => t.to_ascii_lowercase(),
            _ => String::new(),
        }
    }
    fn list(&self, key: &str) -> Vec<String> {
        match self.get(key) {
            Value::List(l) => l.clone(),
            _ => Vec::new(),
        }
    }
    fn placement(&self, section: &str) -> Placement {
        let k = |name: &str| format!("{section}.{name}");
        Placement {
            distance: self.num(&k("screen_distance")),
            side: self.num(&k("screen_side_offset")),
            height: self.num(&k("screen_height_offset")),
            yaw_offset: self.f32(&k("screen_yaw_offset")),
            pitch_offset: self.f32(&k("screen_pitch_offset")),
            scale: self.f32(&k("screen_scale")).max(0.01),
            curved: self.bool(&k("curved_screen")),
            arc_degrees: self.f32(&k("curved_screen_arc_degrees")).clamp(0.0, 180.0),
            parallax: self.bool(&k("parallax")),
            sensitivity_yaw: self.f32(&k("mouse_sensitivity_yaw")),
            sensitivity_pitch: self.f32(&k("mouse_sensitivity_pitch")),
        }
    }
}

impl Settings {
    /// The settings in `text`; anything missing or unreadable keeps its default.
    pub fn parse(text: &str) -> Self {
        let t = Table {
            read: entries(text),
            defaults: entries(DEFAULT),
        };
        let easing = match t.text("animation.easing").as_str() {
            "linear" => Easing::Linear,
            "sine" => Easing::Sine,
            "quad" => Easing::Quad,
            "cubic" => Easing::Cubic,
            "elastic" => Easing::Elastic,
            _ => Easing::Back,
        };
        Settings {
            enabled: t.bool("general.enabled"),
            view_mode: if t.text("general.view_mode") == "first_person" {
                ViewMode::FirstPerson
            } else {
                ViewMode::ThirdPerson
            },
            auto_detect_camera_mode: t.bool("general.auto_detect_camera_mode"),
            use_crosshair: t.bool("general.use_crosshair_for_first_person"),
            mirror: t.bool("general.mirror_third_person"),
            hide_hud: t.bool("general.hide_hud"),
            hide_hotbar: t.bool("general.hide_hotbar"),
            hide_hands: t.bool("general.hide_hands_in_first_person"),

            inventory: t.bool("screens.inventory"),
            containers: t.bool("screens.containers"),
            all_screens: t.bool("screens.all_screens"),
            enabled_screens: t.list("screens.enabled_screens"),
            disabled_screens: t.list("screens.disabled_screens"),

            screen_alpha: (t.f32("appearance.screen_alpha") / 255.0).clamp(0.0, 1.0),
            linear: t.bool("appearance.linear_filtering"),
            drop_shadow: t.bool("appearance.drop_shadow"),
            drop_shadow_alpha: (t.f32("appearance.drop_shadow_alpha") / 255.0).clamp(0.0, 1.0),
            shadow_offset: [
                t.f32("appearance.drop_shadow_horizontal_offset"),
                t.f32("appearance.drop_shadow_vertical_offset"),
                t.f32("appearance.drop_shadow_depth_offset"),
            ],

            third: t.placement("third_person"),
            camera_distance: t.num("third_person.camera_distance"),
            camera_side: t.num("third_person.camera_side_offset"),
            camera_height: t.num("third_person.camera_height_offset").clamp(-4.0, 4.0),
            camera_orbit_yaw: t.f32("third_person.camera_orbit_yaw"),
            camera_target_pitch: t.f32("third_person.camera_target_pitch"),

            first: t.placement("first_person"),
            pitch_clamp: t.f32("first_person.pitch_clamp").clamp(0.0, 90.0),

            close_animation: t.bool("animation.close_animation"),
            fade: t.bool("animation.fade"),
            fade_ms: t.f32("animation.fade_duration_ms").max(0.0),
            scale_animation: t.bool("animation.scale"),
            open_ms: t.f32("animation.open_duration_ms").max(0.0),
            start_scale: (t.f32("animation.start_scale_percent") / 100.0).clamp(0.0, 1.0),
            easing,
            transition_ms: t.f32("animation.transition_duration_ms").max(0.0),
            transition_skip: (t.f32("animation.transition_skip_percent") / 100.0).clamp(0.0, 1.0),

            override_fov: t.bool("fov.override_fov"),
            fov_percent: t.text("fov.mode") == "percent",
            target_fov: t.f32("fov.target_fov").clamp(1.0, 179.0),
            target_fov_percent: t.f32("fov.target_fov_percent").clamp(1.0, 500.0) / 100.0,
        }
    }

    /// Whether `screen` (with the server's `menu`, for a container) is shown in the world.
    pub fn shows(&self, screen: &str, menu: Option<&str>) -> bool {
        if !self.enabled {
            return false;
        }
        let named = |list: &[String]| {
            list.iter()
                .any(|n| n == screen || menu.is_some_and(|m| m == n || bare(m) == n))
        };
        if named(&self.disabled_screens) {
            return false;
        }
        if named(&self.enabled_screens) || self.all_screens {
            return true;
        }
        match (screen, menu) {
            ("inventory", Some(_)) => self.containers,
            ("inventory" | "creative", None) => self.inventory,
            _ => false,
        }
    }
}

/// `minecraft:generic_9x3` as `generic_9x3`.
fn bare(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_parse() {
        let s = Settings::default();
        assert_eq!(s.view_mode, ViewMode::ThirdPerson);
        assert_eq!(s.third.distance, 2.5);
        assert_eq!(s.first.scale, 1.8);
        assert_eq!(s.easing, Easing::Back);
        assert!((s.drop_shadow_alpha - 120.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn a_file_overrides_and_keeps_defaults() {
        let s = Settings::parse(
            "[general]\nview_mode = \"first_person\" # comment\nhide_hud = true\n\
             [screens]\nenabled_screens = [\"chat\", 'paused']\n[third_person]\nscreen_scale = \"big\"\n",
        );
        assert_eq!(s.view_mode, ViewMode::FirstPerson);
        assert!(s.hide_hud);
        assert_eq!(s.enabled_screens, ["chat", "paused"]);
        assert_eq!(
            s.third.scale, 3.5,
            "a value of the wrong kind keeps the default"
        );
        assert!(s.shows("chat", None));
        assert!(!s.shows("options", None));
    }

    #[test]
    fn screen_selection() {
        let mut s = Settings::default();
        assert!(s.shows("inventory", None));
        assert!(s.shows("inventory", Some("minecraft:generic_9x3")));
        assert!(!s.shows("paused", None));
        s.disabled_screens = vec!["generic_9x3".into()];
        assert!(!s.shows("inventory", Some("minecraft:generic_9x3")));
        assert!(s.shows("inventory", Some("minecraft:furnace")));
    }

    #[test]
    fn easing_ends() {
        for e in [
            Easing::Linear,
            Easing::Sine,
            Easing::Quad,
            Easing::Cubic,
            Easing::Back,
            Easing::Elastic,
        ] {
            assert!(e.apply(0.0).abs() < 1e-5, "{e:?}");
            assert!((e.apply(1.0) - 1.0).abs() < 1e-5, "{e:?}");
        }
    }
}
