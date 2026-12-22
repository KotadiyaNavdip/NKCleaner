# NKCleaner

A developer cleanup and storage tool for macOS, Windows and Ubuntu.
Windows and Ubuntu support is new and has not been tested on a real PC yet.
It finds development projects and their build output (Flutter `build/`,
`node_modules`, Cargo `target/`, Gradle, Xcode and more) and developer caches
(Xcode DerivedData, Gradle, pub, npm, Cargo, CocoaPods and others). It also
shows how much disk AI tools use (Claude Code, Claude, Antigravity, ChatGPT,
Codex, Gemini, Cursor and others) and which of their caches can be cleaned. It
shows how much space you can get back before anything is removed.

## Download

Get the file for your system from the
[Releases page](https://github.com/KotadiyaNavdip/NKCleaner/releases). You don't
need Flutter, Rust or this source code to use it.

| System | File |
|---|---|
| macOS 12 or later (Apple silicon and Intel) | `NKCleaner-<version>-macos.dmg` |
| Windows 10 or 11 (x64) | `NKCleaner-<version>-windows-x64-setup.exe`, or the `.zip` to run it without installing |
| Ubuntu | `nkcleaner_<version>_amd64.deb` (`arm64` for ARM) |

The apps are not signed with a paid certificate yet, so macOS and Windows warn
you the first time:

- **macOS:** open the `.dmg`, drag NKCleaner to Applications and open it. When
  macOS blocks it, click Done, go to System Settings > Privacy & Security,
  scroll down and click Open Anyway. If you gave NKCleaner Full Disk Access,
  you may have to give it again after each update.
- **Windows:** if SmartScreen appears, click More info, then Run anyway. To use
  the `.zip`, extract all of it first, then open `nkcleaner.exe`.
- **Ubuntu:** in the folder you downloaded it to, run
  `sudo apt install ./nkcleaner_*.deb`, then open NKCleaner from the app menu.

There are no automatic updates. To update, download and install the new version.

## Layout

```
engine/                 Rust workspace
  nkc-core/             scanner, rules, sizing, safety guard, cleaner
    rules/*.toml        built-in rules (embedded into the binary);
                        ai_tools.toml has the AI tool rules
  nkc-cli/              `nkc` command-line tool
app/                    Flutter desktop app (macOS / Windows / Linux)
  rust/                 flutter_rust_bridge crate wrapping nkc-core
  lib/                  UI: dashboard, projects, caches, AI tools, review,
                        history, settings
  assets/icon/          app icon source (app_icon.svg)
docs/rules.md           how to write rules
scripts/run-macos.sh    run the app with the toolchain it needs
scripts/run-windows.ps1 the same on Windows
scripts/run-linux.sh    the same on Ubuntu
scripts/ci.sh           local CI (GitHub Actions is off); ci.ps1 on Windows
scripts/package-macos.sh  build the macOS .dmg
scripts/package-windows.ps1  build the Windows zip and installer
packaging/windows/      Inno Setup installer script
scripts/package-linux.sh  build the Ubuntu .deb package
packaging/linux/        menu entry and icons for the .deb
scripts/release.sh      test, build and upload to a draft release;
                        release.ps1 on Windows
packaging/release-notes.md  text of a new release
scripts/make-icons.sh   rebuild the app icons from the SVG
.githooks/pre-push      runs local CI before each push
```

## How it works

1. **Discover.** It walks the scan folders in parallel. A folder counts as a
   project only if it has a marker file (such as `pubspec.yaml` or
   `Cargo.toml`). Only that ecosystem's listed targets under the folder can be
   candidates. The walk never follows symlinks and never leaves the starting
   file system. It skips `~/Library` (on Windows: `AppData`, `scoop`, OneDrive
   and system folders; on Ubuntu: `~/snap` and system folders), dot-folders in your home folder, and SDK checkouts.
2. **Check.** It keeps a target if git tracks any file inside it, or if the
   project was changed in the last 7 days (you can change this).
3. **Size.** It measures space used on disk. A hard-linked file is counted
   once, and counts as reclaimable only when no link to it remains outside the
   folder. pnpm stores rely on this.
4. **Review.** Safe items are selected for you. Caution and review items are
   not.
5. **Clean.** For every item it checks again that the rule still matches, the
   marker is still there, git tracks nothing inside, and the guard allows it.
   Then it moves the item to the Trash or Recycle Bin (the default) or deletes
   it. Every action is added to
   `~/Library/Application Support/NKCleaner/audit.jsonl` (Windows:
   `%APPDATA%\NKCleaner\audit.jsonl`, Ubuntu:
   `~/.local/share/NKCleaner/audit.jsonl`).

See [docs/rules.md](docs/rules.md) for the rule format and the guard's limits.

## CLI

```sh
cd engine
cargo run --release -p nkc-cli -- scan                      # whole home folder
cargo run --release -p nkc-cli -- scan ~/Documents --no-caches
cargo run --release -p nkc-cli -- clean ~/Documents         # dry run
cargo run --release -p nkc-cli -- clean ~/Documents --max-risk caution --only flutter,node --yes
cargo run --release -p nkc-cli -- volumes
cargo run --release -p nkc-cli -- rules
```

`clean` is a dry run unless you pass `--yes`. With `--yes` it moves items to
the Trash. Add `--delete` to remove them permanently.

## App

You need Flutter, plus rustup for the Rust build step (cargokit). On macOS with
Homebrew:

```sh
brew install rustup                                      # keg-only; leaves Homebrew rust alone
/opt/homebrew/opt/rustup/bin/rustup default stable
cargo install flutter_rust_bridge_codegen --version 2.13.0 --locked

./scripts/run-macos.sh                                    # run the app
```

On Windows 10 or 11 (x64), install Git, Flutter, rustup, and Visual Studio with
the "Desktop development with C++" workload. Turn on Developer Mode in Windows
settings, which Flutter plugins need. Then, in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\run-windows.ps1
```

On Ubuntu 22.04 or later, install [Flutter](https://docs.flutter.dev/get-started),
[rustup](https://rustup.rs) and the build tools:

```sh
sudo apt install git curl unzip xz-utils clang lld cmake ninja-build \
  pkg-config libgtk-3-dev libstdc++-12-dev dpkg-dev xvfb
./scripts/run-linux.sh
```

After you change `app/rust/src/api/*.rs`, regenerate the bindings:

```sh
cd app && flutter_rust_bridge_codegen generate
```

The macOS app is not sandboxed. It's meant for direct distribution: Developer
ID signing plus notarization. If it has Full Disk Access it can measure every
cache. The dashboard shows a banner with a link to the setting when access is
missing.

### macOS package

```sh
scripts/package-macos.sh
```

This writes a `.dmg` for Apple silicon and Intel Macs to `dist/`. It is not
notarized yet, so macOS blocks it until the user allows it.

### Windows packages

```powershell
winget install JRSoftware.InnoSetup                       # once
powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1
```

This writes a portable zip and an installer to `dist\`. The installer needs no
administrator rights. Neither is code-signed yet, so SmartScreen shows a warning.

### Good to know on Windows

- Projects inside OneDrive are not scanned or cleaned: deleting a file there
  deletes it from the cloud too.
- Network drives are never cleaned, because they have no Recycle Bin.
- Only your user folder is scanned by default. Add other places, such as
  `D:\code`, in Settings.

### Ubuntu package

```sh
scripts/package-linux.sh
sudo apt install ./dist/nkcleaner_*.deb                   # remove: sudo apt remove nkcleaner
```

The package runs on the Ubuntu release it was built on and newer ones, so build
it on 22.04 to cover them all. It is for the processor type of the machine that
built it (x64 or ARM).

### Good to know on Ubuntu

- Only your home folder is scanned by default. Add other drives in Settings.
- The app never asks for administrator rights, so apt and Snap system caches
  are not covered.
- A folder with another file system mounted inside it is never cleaned.

## Making a release

Each system's file has to be built on that system. The release scripts run all
the tests, build the file and upload it to a draft release on GitHub. If a test
fails, nothing is uploaded.

1. Raise `version` in `app/pubspec.yaml` and merge it to `main`. Skip this for
   the first release.
2. On a Mac, a Windows PC and an Ubuntu machine, check out the same commit of
   `main` and run the script. The first run creates the draft, so wait for one
   to finish before you start the next.

   ```sh
   scripts/release.sh                                             # macOS, Ubuntu
   powershell -ExecutionPolicy Bypass -File scripts\release.ps1   # Windows
   ```

3. Download the files from the draft, try each one, then publish the draft on
   GitHub. New releases are marked as pre-release; clear that box when all
   three systems are well tested.

You need the [GitHub CLI](https://cli.github.com), signed in to an account that
can write to this repo.

## Tests and CI

CI runs locally. GitHub Actions is turned off for this repo.

```sh
scripts/ci.sh                  # format, clippy, tests for engine and app (~1 min)
scripts/ci.sh --integration    # also the app's integration tests (macOS, Ubuntu)
```

On Windows, use `scripts\ci.ps1` and `scripts\ci.ps1 -Integration`. On a Mac,
`ci.sh` also lints the engine for Windows and Linux if the rustup targets
`x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu` are installed. That finds compile errors,
not wrong behaviour.

A pre-push hook runs `scripts/ci.sh` before every push. Turn it on once per
clone with `git config core.hooksPath .githooks`. To skip it for one push, use
`git push --no-verify`.

Individual suites:

```sh
cd engine && cargo test                                   # guard, rules, sizing, scan+clean fixtures
cd app && flutter test                                     # unit tests
cd app && flutter test integration_test -d macos           # app + real Rust engine, scan → clean
```

The integration test removes a fixture `build/` folder in a temp directory and
writes one entry to the real audit log.

## Status

Milestone 1 (dev cleanup) is in place. Still to do:

- Settings are not saved between launches.
- No folder picker yet. Paths are typed in.
- The busy-file check (`lsof` or Restart Manager) is not implemented.
- Docker is not covered.
- Milestone 2: full-disk analyzer (treemap, large files, duplicates).
- Milestone 3: scheduled scans, menu-bar icon.
- macOS: sign with a Developer ID and notarize.
- Ubuntu: test on a real PC.
- Windows: test on a real PC, sign the installer, ARM64 build.

## License

NKCleaner is available under the [MIT License](LICENSE).
