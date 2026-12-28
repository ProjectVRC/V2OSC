# Contributing

Bug reports, ideas and pull requests are welcome.

## Setting up

Follow "Run the app" in the [README](README.md).

## Before a pull request

```powershell
pnpm --dir web install
pnpm --dir web format:check
pnpm --dir web lint
pnpm --dir web check
pnpm --dir web test
pnpm --dir web build
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
node --test "scripts/*.test.mjs"
node scripts/licenses.mjs
```

- Cargo embeds `web/build`, so build the pages before running any cargo command on a fresh clone.
- Rust does the work: listening, matching, sending, saving. The pages in `web/` only show what it reports and hold what you are editing. Rules without IO go in `crates/core`, which builds and tests in seconds.

- `tests\migration.ps1` runs the real app on a temporary profile and sends nothing to VRChat. See the README.
- Tests must never play sounds, use your real settings or send anything to VRChat.
- Anything that calls VRChat's web API goes through the queue in `src/pictures.rs`, following VRChat's
  [API usage rules](https://hello.vrchat.com/creator-guidelines).
- `scripts/licenses.mjs` fails when a new dependency has no license text. Read the license in its repository, save it
  unchanged in `scripts/licenses/` and add the package to `reviewed` in the script. Never write a copyright line yourself.
- If users will notice the change, add it to "What's new" in `web/src/lib/constants/changes.ts`.

## Keep private data out

Never commit settings, VRChat avatar files, or account and avatar IDs. In tests, use made-up names and IDs such as
`avtr_00000000-0000-0000-0000-000000000001`. CI fails on real-looking IDs.

## License

Contributions are accepted under the [GNU GPL v3](LICENSE).
