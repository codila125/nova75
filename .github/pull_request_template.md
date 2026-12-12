## What and why

<!-- What does this change, and why? Link the issue if there is one. -->

## Hardware verification

<!-- Required if this changes bytes sent to the keyboard. Otherwise write "not applicable". -->
- Keyboard and firmware version:
- What you ran and what you observed:

## Checklist

- [ ] `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass
- [ ] New or changed packets have tests with the exact expected bytes
- [ ] Docs (`README.md`, `docs/PROTOCOL.md`) are updated if behaviour changed
- [ ] No vendor binaries or personal data are included
