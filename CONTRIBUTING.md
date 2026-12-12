# Contributing

Thanks for helping! Bug reports, protocol findings from other AULA boards, and pull requests are all welcome.

## Before you start

- For anything bigger than a small fix, open an issue first so we can agree on the approach.
- Changes that send new or different bytes to the keyboard must say how they were verified
  (which keyboard, firmware version, and what you observed). Untested protocol changes can brick
  or confuse hardware, so they're marked as unverified in `docs/PROTOCOL.md` until someone confirms them.
- Never add vendor binaries (drivers, firmware images, installers) to the repo. Document what you
  learned from them instead.

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace            # no keyboard needed
cargo doc --workspace --no-deps
```

CI runs the same checks on Linux, macOS and Windows, plus `cargo deny check`. A pull request can only
be merged when CI passes and a maintainer has approved it.

### Code style

- Follow the existing structure: pure byte builders in each module, device I/O only through
  `Device`/`Transport`, and errors as `nova75::Error` (no panics, prints or exits in the library).
- New public items need doc comments; fallible functions need an `# Errors` section.
- Add a test with the exact expected bytes for any packet you add or change.

## Pull requests

- Keep each pull request focused on one change, and describe what and why.
- Write commit messages in the imperative ("Add Fn-layer test", not "Added …").
- By contributing you agree that your work is licensed under the project's MIT licence.

## Code of conduct

This project follows the [Code of Conduct](CODE_OF_CONDUCT.md).
