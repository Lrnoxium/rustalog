# Rustalog

A plain desktop store that installs Rust programs from GitHub in one click. It's written in Rust itself: a single `.exe`, no setup needed.

[Türkçe](README.tr.md)

![Rustalog's main screen](assets/screen.png)

## Download

**[Download the latest version](https://github.com/Lrnoxium/rustalog/releases/latest)**

1. Under **Assets**, download the file for your system: `…-windows-msvc.zip` or `…-linux-gnu.tar.gz`.
2. Extract it and open `rustalog.exe` (on Linux, `rustalog`).
3. Windows may say **"Windows protected your PC"** the first time, because the app isn't signed. Click **More info**, then **Run anyway**.

Needs 64-bit Windows 10 or 11, or a 64-bit Linux desktop.

## What it does

- **Finds.** Sorts GitHub's Rust repositories into 38 shelves and searches them. You can also paste a repository link into the search box.
- **Installs.** Picks the file that fits your computer from the developer's release, then downloads, verifies and unpacks it.
- **Builds.** When there's no ready-made package, it builds the program from source. If Rust isn't installed, it offers to download it into its own folder.
- **Runs.** Terminal tools work by name in every terminal; windowed programs go into the Start menu.
- **Updates and removes.** Tells you when a new version is out, and deletes the files it installed when you uninstall. Programs with their own setup window are removed from Windows settings.
- **Speaks four languages.** It starts in English; Turkish, Azerbaijani and Russian are in the settings, and your choice is remembered.

## Good to know

- **Not every Rust repository is a program.** Repositories like `serde` or `tokio` are libraries. Rustalog says so instead of installing them.
- **Rustalog doesn't review packages.** Files come straight from the developer's GitHub page. Each download is checked against GitHub's SHA-256 digest when there is one, which shows the file arrived intact, not that it's safe. For repositories with fewer than 50 stars, or created in the last 30 days, Rustalog asks once before installing.
- **Building from source won't work for every project.** Projects that need a C compiler, CMake or system libraries may not build with the tools Rustalog downloads.
- **GitHub limits requests.** Without an account that's 60 installs an hour and 10 searches a minute. The first page of every shelf ships with the app, so browsing shelves doesn't use up that limit. Set the `GITHUB_TOKEN` environment variable to raise it.
- **No tracking.** Rustalog talks only to GitHub, and to rust-lang.org if you let it download the Rust tools.

## Where files go

| | Windows | Linux |
| --- | --- | --- |
| Programs | `%LOCALAPPDATA%\Rustalog\apps` | `~/.local/share/rustalog/apps` |
| Terminal commands | `%LOCALAPPDATA%\Rustalog\bin` | `~/.local/bin` |
| Rustalog's own Rust tools | `%LOCALAPPDATA%\Rustalog\rust` | `~/.local/share/rustalog/rust` |

To remove Rustalog, uninstall your programs first, then delete the `Rustalog` folder and `rustalog.exe`.

## Building

```
cargo run --release
cargo test
```

Needs Rust 1.95 or newer. The tests don't need the internet; they use a small server that imitates GitHub. Pushing a tag such as `v0.4.0` makes GitHub Actions build the Windows and Linux packages and publish a release.

## Contributing

Code comments are in Turkish; issues and pull requests are welcome in any of the app's languages.

- **Wrong file picked?** Add that release's file names to `tests/veri/surum-listeleri.txt` and fix the scoring in `src/pick.rs`.
- **Translation off?** Edit the table in `src/lang.rs`. `cargo test` tells you if a text has no translation.
- **New shelf?** Put a GitHub topic in the `SHELVES` list in `src/shelves.rs`, then run `cargo run --example raflar` to refresh the bundled lists.

## License

[MIT](LICENSE). The typefaces are distributed under the SIL Open Font License: [Barlow](assets/fonts/OFL-Barlow.txt) and, for Russian, [Sofia Sans](assets/fonts/OFL-SofiaSans.txt). The Sofia Sans files are cut down to Cyrillic letters, with the Russian letter forms made the default.

Rustalog is an independent project and isn't affiliated with or endorsed by GitHub or the Rust Foundation.
