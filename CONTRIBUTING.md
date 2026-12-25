# Contributing to Stream Tube

Thanks for wanting to help. Bug fixes, small improvements and translations are
always welcome. For anything bigger, please open an issue first so we can agree
on the approach before you spend time on it.

## Building

See [Building](README.md#building) in the README. In short: Rust 1.92 or newer,
`libmpv-2.dll` in `third_party/mpv/` on Windows (or libmpv from your package
manager on Linux), then:

```sh
cargo build --release
cargo test --release
```

## Making a change

- **One change per pull request.** A bug fix and an unrelated feature are two PRs.
  Small PRs get reviewed and merged much faster.
- **Run the app and try your change.** Builds and tests passing isn't enough for
  UI or playback changes.
- **Include screenshots** (or a short clip) for anything you can see.
- **Follow the existing style.** Run `cargo fmt`, keep comments short and about
  *why* rather than *what*, and reuse the helpers in `src/ui/widgets.rs` and
  `src/ui/mod.rs` instead of adding new ones that do the same thing.
- **Avoid new dependencies** unless there's no reasonable alternative. If you add
  one, say why in the PR.
- **Keep `Cargo.lock` in the PR** if you changed dependencies; CI builds with `--locked`.

## Translations

The interface text lives in `src/i18n/locales/`, one JSON file per language. Each
key is the English text and each value is its translation. Keep placeholders such
as `{0}` or `{title}` as they are. Text that has no translation shows in English.

To add a language, copy one of the files, translate it, and add the language to
`src/i18n.rs` the way the others are (search it for `Vietnamese` to see each place).
Translators are credited next to their language in the picker (`app_language` in
`src/ui/pages/settings.rs`). Check the result in *Settings → General → App language*.

### Android app language

Android uses native string resources, not the desktop JSON or YouTube's content
language setting. Put the default English strings directly in `res/values/` and
translations in sibling directories such as `res/values-ru/`, not `res/values/ru/`.
Files may be grouped by feature (for example, `settings_strings.xml`): Android
matches translations by resource name, not by XML filename.

To add a locale (for example `de`), from the repository root:

1. Run `python3 tools/android_i18n/locales.py template de`. Edit the printed
   `values-de/strings.xml`, replacing the English text with your translation
   and removing the generated template marker comment. The template collects
   `<string>` and `<plurals>` entries from every default `values/*.xml` except
   `translatable="false"` (e.g. the app name). It won't overwrite an existing
   locale directory. Keep names, XML markup, escapes and format arguments
   intact; indexed arguments like `%1$s` and `%2$d` may be reordered or
   repeated. Adapt plural quantities for your language and keep the `other` form.
2. In `Android/StreamTube-Android/app/src/main/res/xml/locales_config.xml`, add
   `<locale android:name="de" />` so Android's app language picker offers it.
   Use the same language tag you passed to `template` (e.g. `pt-BR` generates
   `values-pt-rBR`). English comes from `values/`. The app's `build.gradle.kts`
   currently has no locale resource filter; if one is introduced, include the
   new locale there too or it won't ship in the APK.
3. Run `python3 tools/android_i18n/locales.py check --base origin/main` with
   Python 3.9+ and Git 2.24+ (stage new Kotlin files first). The check rejects
   unregistered locale directories and `values-en` overrides, and compares each
   locale's catalog keys and format arguments. It requires `other` for plurals
   but does not check whether every CLDR category for the language is present.
   Verify translation quality and Gradle packaging separately.
   Added Kotlin lines are checked for direct literals in `Text` labels,
   `PrefItem` titles, named `contentDescription` and positional `Icon` descriptions. Use `stringResource`
   in composables or `context.getString` elsewhere. This is a same-line guard,
   not a Kotlin parser: for example, it misses a `Text(` call whose literal is
   on the next line. Review multiline calls manually; untouched UI need not be migrated.
   When adding a translatable string or plural to `values/`, add its key to every
   registered translation in the same PR, or the catalog check will fail.
4. Try the locale in **Settings → General → App language** on Android 13+.

## Things that won't be merged

- Telemetry, analytics, crash reporting or anything else that sends data
  somewhere new
- Code that's minified, obfuscated or generated without being readable
- Changes to sign-in, cookies or watch-history reporting that send account data
  anywhere other than YouTube
- Large rewrites or reformatting of code you aren't otherwise changing

## Pull request checks

Every pull request is built on Windows and Linux, and the tests run on Windows. The
Linux check also builds the `.deb`, `.rpm` and AppImage and checks that the `.deb`
installs. A PR needs both checks to pass before it can be merged.

## Reporting bugs

Open an issue with the app version (*Settings → About*), your OS, what you did,
what happened and what you expected. For playback problems, the video link and
the *Stats for nerds* panel (*Shift+I*) help a lot.

## License

By contributing, you agree that your contribution is licensed under the
project's [MIT License](LICENSE).
