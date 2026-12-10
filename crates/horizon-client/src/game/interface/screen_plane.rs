//! A native mod's `screen_plane`: the open screen shown on a plane in the world. Each world
//! frame asks the mods once, after the camera is posed; the answer moves the screen's cursor to
//! where the camera's ray through the window cursor (or its centre) meets the plane, holds the
//! pointer for a crosshair plane, and marks the screen's vertices in the frame's HUD batch for
//! the renderer (`gfx::screen_plane`).
use super::*;
use horizon_client::gfx::screen_plane::ScreenPlaneDraw;
use mod_api::ScreenPlanePointer;

/// The plane this frame and what the pointer did since.
#[derive(Default)]
pub(in crate::game) struct ScreenPlaneState {
    /// This frame's plane and where its pointer comes from; `None` for the stock screen.
    plane: Option<(ScreenPlaneDraw, ScreenPlanePointer)>,
    /// The window cursor, in window pixels, as last reported.
    pub(in crate::game) window_cursor: Option<(f64, f64)>,
    /// Pointer motion while a crosshair plane holds it, summed until the next frame asks.
    look: (f64, f64),
    /// A crosshair plane holds the pointer (it was free for the screen).
    pub(in crate::game) grabbed: bool,
}

impl ScreenPlaneState {
    /// Motion of the pointer a crosshair plane holds.
    pub(in crate::game) fn moved(&mut self, x: f64, y: f64) {
        self.look.0 += x;
        self.look.1 += y;
    }
}

impl Game<'_> {
    /// The open screen as the screen plane sees it: not while playing, nor while a book, a
    /// sign or a pack prompt is drawn in its place (they draw outside the screen's vertices).
    fn screen_plane_screen(&self) -> Option<Screen> {
        (self.screen != Screen::Playing
            && self.server_packs.prompt.is_none()
            && self.book.is_none()
            && !self.dialog_open()
            && self.active_editor_overlay().is_none())
        .then_some(self.screen)
    }

    /// Asks the mods for this frame's plane, before the HUD is drawn, and moves the cursor
    /// onto it. `camera` is the frame's camera as mods read it.
    pub(in crate::game) fn update_screen_plane(&mut self, size: [u32; 2]) {
        let camera = self.native_camera_frame.clone();
        let screen = self.screen_plane_screen();
        let Some(camera) = camera else {
            self.screen_plane.plane = None;
            self.release_screen_plane_pointer();
            return;
        };
        let menu = screen
            .and_then(|s| self.screen_menu_name(s))
            .map(str::to_owned);
        let look = std::mem::take(&mut self.screen_plane.look);
        let centre = size.map(|s| f64::from(s) / 2.0);
        let cursor = match self.screen_plane.window_cursor {
            Some((x, y)) if !self.screen_plane.grabbed => [x, y],
            _ => centre,
        };
        let input = mod_api::ScreenPlaneInput::from_game(
            screen.map(Screen::id),
            menu,
            [look.0, look.1],
            self.settings.sensitivity,
            [self.settings.invert_x, self.settings.invert_y],
            size,
            cursor,
        );
        let mut answer = None;
        self.native_screen_plane(&input, &mut answer);
        let plane = answer.and_then(|p| {
            let unpack = |argb: u32| {
                let [a, r, g, b] = argb.to_be_bytes();
                [r, g, b, a].map(|c| f32::from(c) / 255.0)
            };
            let draw = ScreenPlaneDraw {
                capture: None,
                center: glam::DVec3::from_array(p.center),
                right: glam::Vec3::from_array(p.right),
                up: glam::Vec3::from_array(p.up),
                arc: p.arc_degrees.to_radians(),
                color: unpack(p.color),
                shadow_offset: glam::Vec3::from_array(p.shadow_offset),
                shadow_alpha: p.shadow_alpha,
                linear: p.linear,
            };
            draw.is_valid().then_some((draw, p.pointer))
        });
        self.screen_plane.plane = plane;
        let crosshair = screen.is_some()
            && self
                .screen_plane
                .plane
                .as_ref()
                .is_some_and(|(_, pointer)| *pointer == ScreenPlanePointer::Crosshair);
        if crosshair {
            if !self.captured && self.focused {
                self.capture(true);
            }
            self.screen_plane.grabbed = self.captured;
        } else {
            self.release_screen_plane_pointer();
        }
        if screen.is_some() {
            self.move_cursor_onto_plane(size, &camera);
        }
    }

    /// Frees the pointer a crosshair plane held, for a screen still open.
    fn release_screen_plane_pointer(&mut self) {
        if std::mem::take(&mut self.screen_plane.grabbed)
            && self.screen != Screen::Playing
            && self.captured
        {
            self.capture(false);
        }
    }

    /// Where the pointer points at the plane, in the screen's GUI pixels.
    fn move_cursor_onto_plane(&mut self, size: [u32; 2], camera: &mod_api::Camera) {
        let Some((plane, pointer)) = &self.screen_plane.plane else {
            return;
        };
        let [w, h] = size.map(|s| f64::from(s.max(1)));
        let (x, y) = match pointer {
            ScreenPlanePointer::Crosshair => (w / 2.0, h / 2.0),
            _ => match self.screen_plane.window_cursor {
                Some(at) => at,
                None => return,
            },
        };
        if let Some(gui) = screen_plane_cursor(plane, camera, [w, h], [x, y]).map(|[u, v]| {
            let b = Self::gui_metrics(size, self.settings.gui_scale_inputs());
            (u * b.width, v * b.height)
        }) {
            self.cursor = gui;
        }
    }

    /// The window cursor moved to `at` (window pixels): with a plane, it is cast onto it.
    /// Whether the plane took it.
    pub(in crate::game) fn screen_plane_cursor_moved(&mut self, at: (f64, f64)) -> bool {
        self.screen_plane.window_cursor = Some(at);
        if self.screen_plane_screen().is_none() || self.screen_plane.plane.is_none() {
            return false;
        }
        if let (Some(camera), Some(renderer)) =
            (self.native_camera_frame.clone(), self.renderer.as_ref())
        {
            let size = [renderer.config.width, renderer.config.height];
            self.move_cursor_onto_plane(size, &camera);
        }
        true
    }

    /// The plane for the frame's HUD batch, with the open screen's vertices `screen` (drawn
    /// into the plane's picture); none when no screen drew.
    pub(in crate::game) fn screen_plane_draw(
        &self,
        screen: std::ops::Range<u32>,
    ) -> Option<ScreenPlaneDraw> {
        let (plane, _) = self.screen_plane.plane.as_ref()?;
        let mut draw = plane.clone();
        draw.capture = self.screen_plane_screen().map(|_| screen);
        Some(draw)
    }
}

/// Where the ray from `camera` through window pixel `at` meets `plane`, as `[u, v]` across its
/// picture; `None` when it misses.
fn screen_plane_cursor(
    plane: &ScreenPlaneDraw,
    camera: &mod_api::Camera,
    window: [f64; 2],
    at: [f64; 2],
) -> Option<[f32; 2]> {
    let view = glam::Mat4::from_cols_array(&camera.view);
    let projection = glam::Mat4::from_cols_array(&camera.projection);
    let inverse = (projection * view).as_dmat4().inverse();
    let ndc = glam::DVec4::new(
        at[0] / window[0] * 2.0 - 1.0,
        1.0 - at[1] / window[1] * 2.0,
        0.5,
        1.0,
    );
    let p = inverse * ndc;
    if p.w.abs() < 1e-12 {
        return None;
    }
    let dir = p.truncate() / p.w;
    plane.pick(glam::DVec3::from_array(camera.position), dir)
}
