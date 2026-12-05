# arcade-plugin-sicompass

*Games for Sicompass that you can play by ear.*

This plugin is part of [Sicompass](https://github.com/friendlyflow/sicompass), a
keyboard-first, accessibility-first way to use your entire computer.

Its first game is meteor lanes. Meteors fall down three lanes towards your ship.
Left and Right change lane. Hold Space to charge the shield and let go to fire it
up your lane, which breaks the first meteor in it. Every meteor is heard in its
lane, on the left, in the middle or on the right, two seconds before it arrives,
so you can play with your eyes shut. The game says your score every five points.
Escape pauses, and Enter starts again when the game is over. Ctrl+C twice in a
row leaves the game.

It draws on the Sicompass canvas, with sound. A Sicompass from before the canvas
shows a message asking for a newer one instead. It asks for no access at all: it
reads only the files it ships with.

## Install

In Sicompass, open store, then programs, and press Enter on install next to
arcade. The Store checks the release's signature before installing it, and
keeps it up to date.

To install a build of your own instead, copy `plugin.json`, the built
`plugin` program (`plugin.exe` on Windows), `assets/` and `locales/` into a
folder named `arcade` in the Sicompass plugins folder
(`~/.config/sicompass/plugins/` on Linux, `~/Library/Application
Support/sicompass/plugins/` on macOS) and restart Sicompass.

## Building from source

```bash
nix develop          # the toolchain
cargo test           # the game
cargo build --release
cp target/release/arcade-plugin plugin
```

`./scripts/release-plugin.sh --dry-run` builds this computer's release, packs
it, and signs and verifies it with a throwaway key, the way a release is made.

The pictures and sounds in `assets/` are made by `scripts/gen-assets.py`, which
needs only Python. Run it again after changing it, and commit what it writes.

## Related repositories

- [sicompass](https://github.com/friendlyflow/sicompass), the application
- [sicompass-plugin-sdk](https://github.com/friendlyflow/sicompass-plugin-sdk),
  the SDK and the plugin kit, whose `canvas` module this game draws with

## Community

Join the conversation on
[Discord](https://discord.com/channels/1464152138753249313/1464152139231137894).

## License

#### Open source license

If you are creating an open source application under a license compatible with
the GNU GPL license v3, you may use this project under the terms of the GPLv3.
See [LICENSE](LICENSE).

## Contributing

Contributions are welcome. Whether it is code, documentation, or feedback, your
input helps make computing more accessible for everyone.
