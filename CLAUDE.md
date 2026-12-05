# Project Instructions

arcade-plugin-sicompass holds games for [sicompass](https://github.com/friendlyflow/sicompass),
starting with meteor lanes. Work on it is usually driven from a sicompass
checkout next to this one (`../sicompass`), whose `/commit-and-push`,
`/release`, `/sync` and `/update-cargo` take this repo's name as their first
argument and then follow the skills in this repo's `.claude/skills/`.

It is a sicompass **plugin process**: a program (`src/main.rs`) built with the
SDK's `plugin` feature, which sicompass starts and talks to over its stdin and
stdout. It draws on a **canvas** (`sicompass_sdk::canvas`, plugin protocol 1.6):
the app asks for its spec once a visit and for a frame every frame, and mixes
its sounds. The Store installs it from this repo's GitHub releases, one build
per platform. It needs no permissions: its only data are its own `assets/`. The
plugin platform is described in `../sicompass/docs/plugin-platform.md`, and the
canvas in `../sicompass/docs/process-plugins.md`.

- `plugin.json` is the manifest. Its `name` (`arcade`) is also the `asset:`
  namespace and the install folder, and its `version` must equal the release tag.
- `locales/<lang>.ftl`, every id prefixed `arcade-`, in all four languages, with
  no em dashes and no semicolons (a test holds that). `arcade-tutorial` is the
  line the sicompass tutorial shows for it.
- `Game` is the game, a pure function of the controls and the time in fixed
  ticks, tested with `cargo test`. `Arcade` implements
  `sicompass_sdk::plugin::Plugin` on top of it, and `src/main.rs` makes it the
  program.
- **Played by ear.** Every change keeps the game playable without the screen:
  what matters is heard (panned to its lane) or said (`announce`), and the
  canvas's `description` says where the player is. Reduce motion holds the
  decoration still, never the game.

## Environment (Nix)

The toolchain comes from the flake dev shell in [flake.nix](flake.nix): Rust
from rust-overlay with this computer's plugin target (static musl on Linux,
which nixpkgs' rustc has no `std` for) and `jq`. Nothing is installed
system-wide.

- **Check once per session**, then stick with the answer: `command -v cargo`.
  - Non-empty: the shell is inside `nix develop`, so run `cargo ...` directly.
  - Empty: prefix every toolchain command with `nix develop -c`.
- `nix develop -c <cmd>` prints a `warning: Git tree ... is dirty` line on
  stderr first. That warning is noise, not a failure.
- Evaluate the flake through `git+file://$PWD`, never a plain path (a plain path
  copies `target/` into the store and hangs), and always under `timeout`.
- The version lives in `plugin.json` and in `[package] version` in `Cargo.toml`.
  Bump both together.

## Generated files that are committed

- `assets/*`: `python3 scripts/gen-assets.py`. Deterministic, standard library
  only. Rerun it after editing the script and commit what it writes.
- `THIRD-PARTY-LICENSES.html`: `cargo about generate about.hbs -o
  THIRD-PARTY-LICENSES.html` (cargo-about 0.9.2, the version the `licenses.yml`
  workflow pins). Regenerate and commit it with any dependency change. The
  workflow fails if it drifts.

## Code Style

Follow standard Rust idioms. Use `#[allow(...)]` sparingly and only when
justified. In `README.md`, do not use em dashes or semicolons. Use commas
instead, or split into separate sentences.

## Testing

- After implementing changes, always run the tests before finishing:
  `cargo test`, and `./scripts/release-plugin.sh --dry-run`, which also builds
  this computer's release and verifies it the way the Store will.
- When adding new code, write or update tests.
- If tests fail, fix the code. Never leave a task with failing tests.

## Test Integrity

- Never remove or weaken test assertions to make a failing test pass. Fix the
  code instead.
- If a test itself is genuinely wrong and needs changing, **ask the user
  first** before modifying it.

## Releasing

A release is a `vX.Y.Z` tag on `main`, equal to `plugin.json`'s version. See
`.claude/skills/release/SKILL.md`. Before tagging, run
`nix develop -c ./scripts/release-plugin.sh --dry-run` (needs the
`sicompass-plugin` tool: `cargo install --git
https://github.com/friendlyflow/sicompass-plugin-sdk sicompass-plugin`). The
release workflow signs with the `PLUGIN_SIGNING_KEY` secret and checks it
against the `PLUGIN_PUBLIC_KEY` variable, the key the sicompass store list
names. The secret key file is `~/.config/sicompass/plugin-keys/arcade.key`
on the maintainer's machine. Never print, copy or commit it.

`minAppVersion` in `plugin.json` is raised to the first sicompass release with
the canvas when this plugin is first released, after that app release.

The SDK comes from crates.io (the source is `../sicompass-plugin-sdk`). The
`[patch]` in `Cargo.toml` is for working on them together, and is commented
out on main.

A release has one archive per platform. The release workflow builds them on
five runners (Linux x86_64 and arm64 as static musl, macOS arm64 and x86_64,
Windows x86_64), then packs, signs and verifies them in one job.
