# Spatial GUI for Horizon

Inventories and containers on a screen floating in the world, with the camera pulled behind the player (or kept
at the eyes with crosshair aiming). It is a native-mod port of [Spatial GUI](https://github.com/tastytrash/Spatial-GUI)
by tastytrash (MIT, see LICENSE.txt).

It needs Horizon's `screen_plane` hook, which is on the `spatial-gui` branch (commit pinned in `horizon-mod.toml`)
and in no published build yet. On the machine that plays:

1. Check out that commit and install it as a developer base (docs/modding/src/how-to/native-mods/07-local-developer-builds.md):
   ```sh
   cargo build -p horizon-client -p horizon-prepare -p horizon-server
   cargo build -p horizon-client-lib --bin horizon-ctl
   cargo run --locked -p cargo-horizon-mod -- wasm-std target/debug/horizon-wasm-std.wasm
   # exporters: horizon-prepare compile-exporters --root . , then copy into exporters/
   horizon-launcher developer-install . --program target/debug/horizon-client --trust-unsigned
   python3 tools/prebuilt_game.py build ../sdk
   ```
2. Build the mod into an instance pinned to the returned `developer-…` tag:
   ```sh
   HORIZON_LAUNCHER_DEVELOPER_SDK=../sdk horizon-launcher native-build . --version developer-… --trust-native-code
   ```

Settings are in `config/spatial_gui-client.toml`, written on first run (see `src/config.rs` for every key).

These original features are not ported: the in-game editor, profiles and presets, the screen manager, avatar body
turning, world effects (dim, grayscale, pixelate), recipe-viewer and FOV auto-scaling.
