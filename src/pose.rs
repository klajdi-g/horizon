//! Where the screen and the camera go, in the original's math (`RenderUtil.applyScreenTransform`
//! and `CameraMixin.calculateCameraTransform`). World axes are Minecraft's: +X east, +Y up,
//! +Z south; yaw 0 faces south and grows clockwise seen from above, pitch grows looking down.

use crate::config::Placement;

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// The shortest turn from `a` to `b`, `t` of the way, in degrees (`Mth.rotLerp`).
pub fn rot_lerp(a: f32, b: f32, t: f32) -> f32 {
    let mut d = (b - a) % 360.0;
    if d >= 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    a + d * t
}

/// The direction a yaw and pitch (degrees) look along (`Entity.calculateViewVector`).
pub fn look(yaw: f32, pitch: f32) -> V3 {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// A camera: where it is and where it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub pos: V3,
    pub yaw: f32,
    pub pitch: f32,
}

impl Pose {
    /// `t` of the way from `self` to `to`.
    pub fn lerp(&self, to: &Pose, t: f32) -> Pose {
        let d = f64::from(t);
        Pose {
            pos: [0, 1, 2].map(|i| lerp(self.pos[i], to.pos[i], d)),
            yaw: rot_lerp(self.yaw, to.yaw, t),
            pitch: self.pitch + (to.pitch - self.pitch) * t,
        }
    }
}

/// The screen's centre and its unit right and up axes, as the player sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenFrame {
    pub center: V3,
    pub right: V3,
    pub up: V3,
}

impl ScreenFrame {
    /// The side facing the player: `right × up`.
    pub fn normal(&self) -> V3 {
        let (r, u) = (self.right, self.up);
        [
            r[1] * u[2] - r[2] * u[1],
            r[2] * u[0] - r[0] * u[2],
            r[0] * u[1] - r[1] * u[0],
        ]
    }
}

/// The screen placed from the player's eyes at `eye`, looking along `yaw` and `pitch` when it
/// opened. In first person it floats along the look; in third person ahead of the player at the
/// height of their eyes, turned by the yaw offset. `mirror` swaps a third-person screen's side.
pub fn screen_frame(
    first_person: bool,
    p: &Placement,
    eye: V3,
    yaw: f32,
    pitch: f32,
    mirror: bool,
) -> ScreenFrame {
    let y = f64::from(yaw).to_radians();
    let (side, yaw_offset) = if mirror && !first_person {
        (-p.side, -p.yaw_offset)
    } else {
        (p.side, p.yaw_offset)
    };
    let offset = if first_person {
        let l = look(yaw, pitch);
        [
            l[0] * p.distance + y.cos() * side,
            l[1] * p.distance + p.height,
            l[2] * p.distance + y.sin() * side,
        ]
    } else {
        [
            -y.sin() * p.distance + y.cos() * side,
            p.height,
            y.cos() * p.distance + y.sin() * side,
        ]
    };
    // rotateY(-yaw + yawOffset) · rotateX(-pitch + pitchOffset), applied to the model's x and y.
    let theta = -y + f64::from(yaw_offset).to_radians();
    let phi = if first_person {
        -f64::from(pitch).to_radians()
    } else {
        0.0
    } + f64::from(p.pitch_offset).to_radians();
    ScreenFrame {
        center: add(eye, offset),
        right: [theta.cos(), 0.0, -theta.sin()],
        up: [phi.sin() * theta.sin(), phi.cos(), phi.sin() * theta.cos()],
    }
}

/// The third-person camera's place: behind and beside the player's feet at `feet`, turned by
/// `yaw` (the player's plus the orbit).
pub fn third_person_camera(feet: V3, yaw: f32, distance: f64, side: f64, height: f64) -> V3 {
    let y = f64::from(yaw).to_radians();
    [
        feet[0] + y.sin() * distance + y.cos() * side,
        feet[1] + height,
        feet[2] - y.cos() * distance + y.sin() * side,
    ]
}

/// `easeInOutSine`, the camera transition's curve.
pub fn ease_in_out_sine(t: f32) -> f32 {
    -((std::f32::consts::PI * t.clamp(0.0, 1.0)).cos() - 1.0) / 2.0
}

/// Degrees the view turns per unit of raw pointer motion at mouse sensitivity `s` (0 to 1), as
/// the world's mouse look turns (`MouseHandler.turnPlayer`).
pub fn look_degrees_per_unit(s: f32) -> f32 {
    let f = s * 0.6 + 0.2;
    f * f * f * 8.0 * 0.15
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;

    fn near(a: V3, b: V3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
    }

    #[test]
    fn first_person_screen_faces_the_eye() {
        let s = Settings::default();
        let f = screen_frame(true, &s.first, [0.0; 3], 0.0, 0.0, false);
        assert!(near(f.center, [0.0, 0.0, 1.5]), "{:?}", f.center);
        // Facing south, the player's right is west (-X).
        assert!(near(f.right, [-1.0, 0.0, 0.0]), "{:?}", f.right);
        assert!(near(f.up, [0.0, 1.0, 0.0]));
        assert!(
            near(f.normal(), [0.0, 0.0, -1.0]),
            "faces back at the player"
        );
    }

    #[test]
    fn first_person_screen_tilts_with_pitch() {
        let s = Settings::default();
        let f = screen_frame(true, &s.first, [0.0; 3], 0.0, 45.0, false);
        let n = f.normal();
        let l = look(0.0, 45.0);
        let dot: f64 = (0..3).map(|i| n[i] * l[i]).sum();
        assert!((dot + 1.0).abs() < 1e-6, "normal opposes the look: {n:?}");
    }

    #[test]
    fn third_person_screen_is_ahead_and_right() {
        let s = Settings::default();
        let f = screen_frame(false, &s.third, [0.0; 3], 0.0, 30.0, false);
        assert!(near(f.center, [-0.6, -0.4, 2.5]), "{:?}", f.center);
        assert!(f.normal()[2] < -0.9, "faces roughly back: {:?}", f.normal());
        let m = screen_frame(false, &s.third, [0.0; 3], 0.0, 30.0, true);
        assert!(near(m.center, [0.6, -0.4, 2.5]));
    }

    #[test]
    fn third_person_camera_is_behind_and_right() {
        let c = third_person_camera([0.0; 3], 0.0, 1.7, -1.2, 1.5);
        assert!(near(c, [-1.2, 1.5, -1.7]), "{c:?}");
    }

    #[test]
    fn rot_lerp_turns_the_short_way() {
        assert!((rot_lerp(170.0, -170.0, 0.5) - 180.0).abs() < 1e-4);
        assert!((rot_lerp(-170.0, 170.0, 0.5) + 180.0).abs() < 1e-4);
    }
}
