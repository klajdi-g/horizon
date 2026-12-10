use super::*;

/// The hook points. Each does nothing in Horizon.
impl Game<'_> {
    /// Shows the open screen on a plane in the world instead of over the window, for this
    /// frame: `plane` starts as `None` (the stock screen). Asked once a world frame, after the
    /// camera is posed and before the HUD and the screen are drawn.
    pub(in crate::game) fn native_screen_plane(
        &self,
        input: &mod_api::ScreenPlaneInput,
        plane: &mut Option<mod_api::ScreenPlane>,
    ) {
        self.fire_screen_plane(input, plane);
    }
}
