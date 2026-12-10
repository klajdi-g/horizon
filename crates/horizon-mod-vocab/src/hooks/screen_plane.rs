//! The `screen_plane` hook: declarations the mod API generator reads (see `hooks/mod.rs`).

pub trait Hooks {
    /// Shows the open screen on a plane in the world instead of over the window, for this
    /// frame. Asked once a world frame, after the camera is posed (`camera_pose`) and before the
    /// HUD and the screen are drawn; `event.input.screen` is the open screen's id, or `None`
    /// with none open. Return a [`ScreenPlane`] to draw the screen there: it is laid out and
    /// drawn at the window's size and GUI scale into a picture of its own, which is shown in
    /// the world after the hand and the post effects, before the HUD, unhidden by blocks. The
    /// pointer is cast from the camera through the window cursor (or its centre, with
    /// [`ScreenPlanePointer::Crosshair`]) onto the plane and becomes the screen's cursor, so
    /// hover, clicks, drags and scrolling act where the player sees them; off the plane it
    /// stays at the nearest edge. Answered with no screen open, the last screen drawn on a
    /// plane is shown frozen, for a closing animation. Return `None` for the stock screen.
    /// A plane with a value that isn't finite counts as `None`.
    ///
    /// The screen's own backdrop (the dark fill behind containers, `screen_transparent_background`,
    /// and the menu blur, `menu_background`) is unchanged: cancel those for a clear world.
    ///
    /// Not on wasm: the plane holds the pointer and changes where every screen input lands.
    #[hook(
        side = "client",
        contract = "replace",
        out = "plane",
        neoforge = "none (Spatial GUI and similar mods redirect GuiRenderer with mixins)",
        cancellable = false
    )]
    fn screen_plane();
}
