# Contributing

Bug reports, ideas and pull requests are welcome.

## Setting up

Follow "Run from source" in the [Python README](python/README.md). Run its commands from `python\`.

## Before a pull request

```powershell
.venv\Scripts\python -m unittest discover tests
```

- The `python\tests\manual\` scripts open a real window for checks that need eyes. `ui.py` and `monkey.py` work on a copy of
  your settings and send nothing to VRChat.
- Tests must never play sounds, use your real `data\` folder or send anything to VRChat.
- Anything that calls VRChat's web API goes through `vrchat.Pacer`, following VRChat's
  [API usage rules](https://hello.vrchat.com/creator-guidelines).
- Add a line to `python/CHANGELOG.md`. If users will notice the change, add it to "What's new" in `python/ui/guide.js` too.

## Keep private data out

Never commit `data\`, VRChat avatar files, or account and avatar IDs. In tests, use made-up names and IDs such as
`avtr_00000000-0000-0000-0000-000000000001`. CI fails on real-looking IDs.

## License

Contributions are accepted under the [GNU GPL v3](LICENSE).
