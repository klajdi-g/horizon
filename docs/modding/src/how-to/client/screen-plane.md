# Show a screen in the world

The client hook `screen_plane` draws the open screen on a plane in the world instead of over the window, as
Spatial GUI does on NeoForge. It is native only.

The game asks the hook once per world frame. The call comes after `camera_pose` and before the HUD is drawn.
`event.input` carries:

- the open screen's id (`None` with no screen open);
- the server's menu type;
- the window's size and cursor;
- the mouse options;
- with a crosshair plane, the raw pointer motion since the last frame.

Return a `ScreenPlane` to move the screen, or `None` to leave it where it is:

```rust,ignore
fn screen_plane(&self, host: &dyn ClientHost, event: &mut ScreenPlaneEvent<'_>) -> Option<ScreenPlane> {
    event.input.screen.filter(|s| *s == "inventory")?;
    let camera = host.camera()?;
    let [x, y, z] = camera.position;
    // 2 blocks south of the camera, facing north, 16:9 and 1.5 blocks tall.
    let mut plane = ScreenPlane::new([x, y, z + 2.0], [-1.333, 0.0, 0.0], [0.0, 0.75, 0.0]);
    plane.arc_degrees = 30.0; // bend it around its vertical axis
    plane.shadow_offset = [0.01, -0.015, 0.0];
    plane.shadow_alpha = 0.5;
    Some(plane)
}
```

- The screen is laid out and drawn as usual, at the window's size and GUI scale, into a picture of its own.
  That picture is drawn at `center`:
  - it spans `2 * right` across and `2 * up` from bottom to top;
  - its front faces `right × up`;
  - it is tinted by `color` (ARGB, so alpha fades it).
  It appears after the hand and post effects and before the HUD, and blocks don't hide it.
- The pointer is cast from the camera onto the plane and becomes the screen's cursor, so hover, clicks, drags
  and scrolling land where the player sees them. Off the plane, the pointer stays at the nearest edge.
- `ScreenPlanePointer::Crosshair` casts from the window's centre instead, and holds the pointer as the world
  does. Turn the camera with `input.look`, in `camera_pose`.
- Answer with no screen open to keep showing the last screen, frozen, for a closing animation.
- The screen's dark backdrop (`screen_transparent_background`) and the menu blur (`menu_background`) still draw.
  Cancel them for a clear view of the world.
