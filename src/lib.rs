//! Spatial GUI for Horizon: inventories and containers on a screen floating in the world, with
//! the camera pulled back behind the player (or kept at their eyes, aiming with the crosshair).
//! A port of tastytrash's Spatial GUI (MIT) to Horizon's native mod API.
//!
//! Each world frame the game asks `camera_pose` (this mod moves the camera) and then
//! `screen_plane` (this mod places the screen); the game draws the screen into a picture, shows
//! it on the plane and casts the pointer onto it. The other hooks hide what the original hides:
//! the screen's dark backdrop and blur, the hand in third person, the HUD when asked.

mod config;
mod pose;

use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use config::{Placement, Settings, ViewMode};
use mod_api::{
    self, CameraPoseEvent, CameraType, ClientHost, ComputeFovEvent, ConfigKind, ConfigLoadingEvent,
    ConfigReloadingEvent, Flow, GuiLayerPreEvent, Hooks, HostSide, MenuBackgroundEvent,
    RegisterConfigsEvent, RenderFirstPersonBodyEvent, RenderHandEvent, ScreenPlane,
    ScreenPlaneEvent, ScreenPlanePointer, ScreenTransparentBackgroundEvent,
};
use pose::{Pose, ScreenFrame};

const MOD_ID: &str = "spatial_gui";
/// The parallax's smoothing time constant (`CameraMixin.PARALLAX_TAU_MS`).
const PARALLAX_TAU_MS: f32 = 50.0;
/// The largest parallax turn, in degrees, at the window's edge (`MAX_YAW_OFFSET`).
const MAX_PARALLAX_YAW: f32 = 90.0;

#[derive(Default)]
struct Mod {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    settings: Settings,
    /// The camera vanilla placed this frame, before this mod moved it.
    vanilla: Option<Pose>,
    /// The height of the camera entity's eyes above its feet, read each frame.
    eye_height: f64,
    session: Option<Session>,
}

/// A screen shown in the world, from when it opened until its closing animation ends.
struct Session {
    third_person: bool,
    crosshair: bool,
    /// The player's view when it opened; the screen keeps this rotation.
    yaw: f32,
    pitch: f32,
    opened: Instant,
    closed: Option<Instant>,
    /// The camera type the player had, given back at the end.
    restore: CameraType,
    /// The camera this mod set last while the screen was open: where closing starts from.
    last: Option<Pose>,
    /// Mouse look in crosshair mode, in degrees from the opening view.
    free_look: [f32; 2],
    /// The smoothed parallax turn, in degrees.
    parallax: [f32; 2],
    parallax_at: Instant,
    /// The window cursor, -1 to 1 across the window (down positive).
    cursor: [f32; 2],
}

impl Session {
    fn ms_since(at: Instant) -> f32 {
        at.elapsed().as_secs_f32() * 1000.0
    }

    /// How far the camera has moved toward its place: 0 at the player's eyes, 1 in place.
    fn camera_blend(&self, s: &Settings) -> f32 {
        let span = |ms: f32| {
            if s.transition_ms <= 0.0 {
                1.0
            } else {
                (ms / s.transition_ms).clamp(0.0, 1.0)
            }
        };
        match self.closed {
            None => {
                let t = s.transition_skip
                    + (1.0 - s.transition_skip) * span(Self::ms_since(self.opened));
                pose::ease_in_out_sine(t)
            }
            Some(at) => 1.0 - pose::ease_in_out_sine(span(Self::ms_since(at))),
        }
    }

    /// The screen's opacity and size factors for the open and close animations.
    fn animation(&self, s: &Settings) -> (f32, f32) {
        let (ms, closing) = match self.closed {
            None => (Self::ms_since(self.opened), false),
            Some(at) => (Self::ms_since(at), true),
        };
        let part = |total: f32| {
            if total <= 0.0 {
                1.0
            } else {
                (ms / total).clamp(0.0, 1.0)
            }
        };
        let fade = if s.fade { part(s.fade_ms) } else { 1.0 };
        let grow = if s.scale_animation {
            s.start_scale + (1.0 - s.start_scale) * s.easing.apply(part(s.open_ms))
        } else {
            1.0
        };
        if closing {
            let shrink = if s.scale_animation {
                1.0 - (1.0 - s.start_scale) * s.easing.apply(part(s.open_ms))
            } else {
                1.0
            };
            (1.0 - fade, shrink)
        } else {
            (fade, grow)
        }
    }

    /// Whether the closing animation is over.
    fn finished(&self, s: &Settings) -> bool {
        self.closed
            .is_some_and(|at| Self::ms_since(at) >= s.transition_ms.max(s.fade_ms).max(s.open_ms))
    }

    fn placement<'a>(&self, s: &'a Settings) -> &'a Placement {
        if self.third_person {
            &s.third
        } else {
            &s.first
        }
    }

    /// Eases the parallax toward the cursor's offset.
    fn update_parallax(&mut self, s: &Settings) {
        let p = self.placement(s);
        let target = if p.parallax && !self.crosshair && self.closed.is_none() {
            [
                self.cursor[0] * MAX_PARALLAX_YAW * p.sensitivity_yaw,
                self.cursor[1] * 180.0 * p.sensitivity_pitch,
            ]
        } else {
            [0.0, 0.0]
        };
        let dt = Self::ms_since(self.parallax_at);
        self.parallax_at = Instant::now();
        let k = 1.0 - (-dt / PARALLAX_TAU_MS).exp();
        for (p, t) in self.parallax.iter_mut().zip(target) {
            *p += (t - *p) * k;
        }
    }

    /// Where this mod puts the camera while the screen is open, for the player's eyes at `eye`.
    fn camera(&self, s: &Settings, eye: [f64; 3], eye_height: f64) -> Pose {
        if self.third_person {
            let yaw = self.yaw + s.camera_orbit_yaw;
            let side = if s.mirror {
                -s.camera_side
            } else {
                s.camera_side
            };
            let feet = [eye[0], eye[1] - eye_height, eye[2]];
            Pose {
                pos: pose::third_person_camera(feet, yaw, s.camera_distance, side, s.camera_height),
                yaw: yaw + self.parallax[0],
                pitch: (s.camera_target_pitch + self.parallax[1]).clamp(-90.0, 90.0),
            }
        } else {
            let (dy, dp) = if self.crosshair {
                (self.free_look[0], self.free_look[1])
            } else {
                (self.parallax[0], self.parallax[1])
            };
            Pose {
                pos: eye,
                yaw: self.yaw + dy,
                pitch: (self.pitch + dp).clamp(-90.0, 90.0),
            }
        }
    }
}

impl Mod {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Whether a session is on: the screen is shown, opening or closing.
fn active(state: &State) -> Option<&Session> {
    state.session.as_ref()
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(mod_api::Config::new(
            MOD_ID,
            ConfigKind::Client,
            config::DEFAULT,
        ));
    }

    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == MOD_ID {
            self.state().settings = Settings::parse(&event.config.text);
        }
    }

    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        if event.config.mod_id == MOD_ID {
            self.state().settings = Settings::parse(&event.config.text);
        }
    }

    /// Records vanilla's camera, then moves it behind the player (or turns it, in first
    /// person) while a screen is shown.
    fn camera_pose(&self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        let mut guard = self.state();
        let state = &mut *guard;
        let vanilla = Pose {
            pos: *event.position,
            yaw: event.yaw,
            pitch: event.pitch,
        };
        state.vanilla = Some(vanilla);
        state.eye_height = host
            .camera_entity()
            .and_then(|e| e.eye_height(host))
            .unwrap_or(1.62);
        let Some(session) = state.session.as_mut() else {
            return;
        };
        // Until the forced first-person type takes, vanilla's camera isn't at the eyes.
        if host.camera_type() != CameraType::FirstPerson {
            return;
        }
        let s = &state.settings;
        session.update_parallax(s);
        let blend = session.camera_blend(s);
        let pose = match session.closed {
            None => {
                let target = session.camera(s, vanilla.pos, state.eye_height);
                session.last = Some(target);
                vanilla.lerp(&target, blend)
            }
            Some(_) => match session.last {
                Some(last) => {
                    // Keep the camera's offset from the player while it returns.
                    vanilla.lerp(&last, blend)
                }
                None => vanilla,
            },
        };
        *event.position = pose.pos;
        event.yaw = pose.yaw;
        event.pitch = pose.pitch;
    }

    /// Places the open screen in the world, and runs its open and close animations.
    fn screen_plane(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenPlaneEvent<'_>,
    ) -> Option<ScreenPlane> {
        let input = event.input;
        let mut guard = self.state();
        let state = &mut *guard;
        let s = &state.settings;
        let shown = input
            .screen
            .filter(|screen| s.shows(screen, input.menu.as_deref()));

        match (shown, state.session.as_mut()) {
            (Some(_), Some(session)) if session.closed.is_none() => {}
            (Some(_), _) => {
                // Opening (or reopening while the last one closes).
                let camera_type = host.camera_type();
                let restore = state.session.take().map_or(camera_type, |old| old.restore);
                let third_person = if s.auto_detect_camera_mode {
                    restore != CameraType::FirstPerson
                } else {
                    s.view_mode == ViewMode::ThirdPerson
                };
                let (yaw, pitch) = match (state.vanilla, camera_type) {
                    (Some(v), CameraType::ThirdPersonFront) => (v.yaw + 180.0, -v.pitch),
                    (Some(v), _) => (v.yaw, v.pitch),
                    (None, _) => (0.0, 0.0),
                };
                let pitch = if third_person {
                    pitch
                } else {
                    pitch.clamp(-s.pitch_clamp, s.pitch_clamp)
                };
                if camera_type != CameraType::FirstPerson {
                    host.set_camera_type(CameraType::FirstPerson);
                }
                state.session = Some(Session {
                    third_person,
                    crosshair: !third_person && s.use_crosshair,
                    yaw,
                    pitch,
                    opened: Instant::now(),
                    closed: None,
                    restore,
                    last: None,
                    free_look: [0.0, 0.0],
                    parallax: [0.0, 0.0],
                    parallax_at: Instant::now(),
                    cursor: [0.0, 0.0],
                });
            }
            (None, Some(session)) => {
                let other_screen = input.screen.is_some();
                if session.closed.is_none() {
                    if s.close_animation && !other_screen {
                        session.closed = Some(Instant::now());
                    } else {
                        end(host, &mut state.session);
                        return None;
                    }
                }
                if other_screen || session.finished(s) {
                    end(host, &mut state.session);
                    return None;
                }
            }
            (None, None) => return None,
        }

        let session = state.session.as_mut()?;
        let [w, h] = input.window.map(|v| v.max(1) as f32);
        session.cursor = [
            (input.cursor[0] as f32 / w * 2.0 - 1.0).clamp(-1.0, 1.0),
            (input.cursor[1] as f32 / h * 2.0 - 1.0).clamp(-1.0, 1.0),
        ];
        if session.crosshair && session.closed.is_none() {
            let k = pose::look_degrees_per_unit(input.sensitivity);
            let sign = |inverted: bool| if inverted { -1.0 } else { 1.0 };
            session.free_look[0] += input.look[0] as f32 * k * sign(input.invert[0]);
            let pitch = session.free_look[1] + input.look[1] as f32 * k * sign(input.invert[1]);
            session.free_look[1] = pitch.clamp(-90.0 - session.pitch, 90.0 - session.pitch);
        }

        let eye = match (state.vanilla, host.camera_type()) {
            (Some(v), CameraType::FirstPerson) => v.pos,
            // The first frame, before the forced camera type takes: no plane yet.
            _ => return None,
        };
        let placement = session.placement(s);
        let frame = pose::screen_frame(
            !session.third_person,
            placement,
            eye,
            session.yaw,
            session.pitch,
            s.mirror,
        );
        let (alpha, grow) = session.animation(s);
        Some(plane(
            s,
            placement,
            &frame,
            w / h,
            alpha,
            grow,
            session.crosshair,
        ))
    }

    fn compute_fov(&self, _host: &dyn ClientHost, event: &mut ComputeFovEvent) {
        let state = self.state();
        let s = &state.settings;
        let Some(session) = active(&state) else {
            return;
        };
        if !s.override_fov {
            return;
        }
        let target = if s.fov_percent {
            event.degrees * s.target_fov_percent
        } else {
            s.target_fov
        };
        let t = session.camera_blend(s);
        event.degrees += (target - event.degrees) * t;
    }

    /// No dark backdrop behind a container shown in the world.
    fn screen_transparent_background(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenTransparentBackgroundEvent<'_>,
    ) -> Flow {
        if active(&self.state()).is_some_and(|s| s.closed.is_none()) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// No menu blur over the world while a screen is in it.
    fn menu_background(&self, _host: &dyn ClientHost, event: &mut MenuBackgroundEvent<'_>) {
        if active(&self.state()).is_some() {
            *event.radius = None;
        }
    }

    fn gui_layer_pre(&self, _host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        let state = self.state();
        let Some(session) = active(&state) else {
            return Flow::Continue;
        };
        let s = &state.settings;
        let hide = s.hide_hud
            || (s.hide_hotbar
                && matches!(
                    event.layer,
                    "minecraft:hotbar"
                        | "minecraft:contextual_info_bar"
                        | "minecraft:selected_item_name"
                        | "minecraft:item_name"
                ))
            || (session.third_person && event.layer == "minecraft:crosshair");
        if hide {
            event.cancelled = true;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// The first-person hand: gone while the camera is behind the player.
    fn render_hand(&self, _host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        let state = self.state();
        let Some(session) = active(&state) else {
            return Flow::Continue;
        };
        if session.third_person || state.settings.hide_hands {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The player's own model, drawn while the camera is behind them (the camera type stays
    /// first person so the camera starts from the eyes).
    fn render_first_person_body(
        &self,
        _host: &dyn ClientHost,
        event: &mut RenderFirstPersonBodyEvent<'_>,
    ) {
        let state = self.state();
        if active(&state).is_some_and(|s| s.third_person && s.camera_blend(&state.settings) > 0.05)
        {
            event.body.show = true;
            event.body.offset = [0.0; 3];
        }
    }
}

/// The session is over: the camera type it changed goes back.
fn end(host: &dyn ClientHost, session: &mut Option<Session>) {
    if let Some(old) = session.take()
        && old.restore != CameraType::FirstPerson
    {
        host.set_camera_type(old.restore);
    }
}

/// The plane for `frame`, `aspect` wide per unit tall, at the animation's opacity and size.
fn plane(
    s: &Settings,
    p: &Placement,
    frame: &ScreenFrame,
    aspect: f32,
    alpha: f32,
    grow: f32,
    crosshair: bool,
) -> ScreenPlane {
    let size = p.scale * grow.max(0.0);
    let half_w = f64::from(aspect * 0.5 * size);
    let half_h = f64::from(0.5 * size);
    let to_f32 = |v: [f64; 3]| v.map(|c| c as f32);
    let mut plane = ScreenPlane::new(
        frame.center,
        to_f32(pose::scale(frame.right, half_w)),
        to_f32(pose::scale(frame.up, half_h)),
    );
    let a = (s.screen_alpha * alpha).clamp(0.0, 1.0);
    plane.color = (u32::from((a * 255.0).round() as u8) << 24) | 0x00FF_FFFF;
    plane.linear = s.linear;
    if p.curved {
        plane.arc_degrees = p.arc_degrees;
    }
    if s.drop_shadow && s.drop_shadow_alpha > 0.0 {
        let [h, v, d] = s.shadow_offset.map(f64::from);
        let n = frame.normal();
        // Right and down along the screen, and behind it, growing with its size.
        let offset =
            [0, 1, 2].map(|i| (frame.right[i] * h + frame.up[i] * v - n[i] * d) * f64::from(size));
        plane.shadow_offset = to_f32(offset);
        plane.shadow_alpha = s.drop_shadow_alpha * a;
    }
    plane.pointer = if crosshair {
        ScreenPlanePointer::Crosshair
    } else {
        ScreenPlanePointer::Cursor
    };
    plane
}
