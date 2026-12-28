# Contributing

Bug reports, ideas and pull requests are welcome.

## Setting up

Follow "Run the app" in the [README](README.md).

## Before a pull request

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node --test tests/*.mjs
```

- `tests\migration.ps1` runs the real app on a temporary profile and sends nothing to VRChat. See the README.
- Tests must never play sounds, use your real settings or send anything to VRChat.
- Follow VRChat's [API usage rules](https://hello.vrchat.com/creator-guidelines) for anything that calls its web API.
- If users will notice the change, add it to "What's new" in `web/guide.js`.

## Keep private data out

Never commit settings, VRChat avatar files, or account and avatar IDs. In tests, use made-up names and IDs such as
`avtr_00000000-0000-0000-0000-000000000001`. CI fails on real-looking IDs.

## License

Contributions are accepted under the [GNU GPL v3](LICENSE).
