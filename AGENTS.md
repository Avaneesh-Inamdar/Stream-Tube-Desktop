# Stream Tube Desktop

- Native Rust/GPUI YouTube client; the video engine loads libmpv at runtime.
- `windows-legacy` targets Windows 7 SP1–8.1 x64 and keeps a separate profile. Do not publish legacy packages as upstream Windows 10/11 updates.
- Use `patches/` for the portable diffs and their provenance. Keep Stream Tube's existing RTL and touch changes when updating the vendored backend.
- Standard checks: `cargo test --locked`, `git diff --check`. The legacy build and test commands are in `.github/workflows/windows-legacy.yml`.
- A successful CI build does not prove old-OS support: check the executable and libmpv on the target Windows versions.