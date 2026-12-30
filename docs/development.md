# Developing NKCleaner

How the code is laid out, and how to build, test, package and release it. To
use the app, see the [README](../README.md) and the
[guide](how-to-use.md).

## Layout

```
engine/                 Rust workspace
  nkc-core/             scanner, rules, sizing, safety guard, cleaner
    rules/*.toml        built-in rules (embedded into the binary);
                        ai_tools.toml has the AI tool rules and
                        system.toml the System junk page
  nkc-cli/              `nkc` command-line tool
app/                    Flutter desktop app (macOS / Windows / Linux)
  rust/                 flutter_rust_bridge crate wrapping nkc-core
  lib/                  UI: one file per page in features/
  assets/icon/          app icon source (app_icon.svg)
docs/how-to-use.md      guide for users
docs/development.md     this page
docs/rules.md           how to write rules
docs/images/            screenshots, made by scripts/make-screenshots.sh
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
scripts/make-screenshots.sh  take the screenshots again (macOS)
.githooks/pre-push      runs local CI before each push
```

## How it works

1. **Discover.** It walks the scan folders in parallel. A folder counts as a
   project only if it has a marker file (such as `pubspec.yaml` or
   `Cargo.toml`). Only that ecosystem's listed targets under the folder can be
   candidates. The walk never follows symlinks and never leaves the starting
   file system. It skips `~/Library` (on Windows: `AppData`, `scoop`, OneDrive
   and system folders; on Ubuntu: `~/snap` and system folders), dot-folders in your home folder, and SDK checkouts.
2. **Check.** It keeps a target if git tracks any file inside it, if a running
   program uses it (`running.rs`), or if it holds something no build makes
   (`contents.rs`). It marks a project as recent if it was changed in the last 7
   days (you can change this); the user can still pick those. A change is an
   edited, added or removed source file at any depth, or a commit or checkout.
   Build output does not count. It also keeps folders the user protected.
3. **Size.** It measures space used on disk. A hard-linked file is counted
   once, and counts as reclaimable only when no link to it remains outside the
   folder. pnpm stores rely on this.
4. **Installers.** It lists installer files and unfinished downloads in
   Downloads and similar folders (`installers.rs`). These are not rules: they are
   single files, always marked for review, and removed only if the file is still
   the one the scan saw.
5. **Review.** Safe items are selected for you. Caution items, review items
   and recent projects are not.
6. **Clean.** For every item it checks again that the rule still matches, the
   marker is still there, git tracks nothing inside, no program uses it, the
   project was not edited since, no app the rule names is running, and the
   guard allows it. If it cannot find out, it leaves the item alone.
   Then it moves the item to the Trash or Recycle Bin (the default) or deletes
   it. Every action is added to
   `~/Library/Application Support/NKCleaner/audit.jsonl` (Windows:
   `%APPDATA%\NKCleaner\audit.jsonl`, Ubuntu:
   `~/.local/share/NKCleaner/audit.jsonl`).

Settings are in `~/.config/nkcleaner/settings.json` on every system, next to the
user's `rules/` folder. If either cannot be read, nothing is cleaned: they can
list things to keep. The command-line tool uses the protected folders and rules
from there too, but not the other settings.

Browser profiles are off limits. On Windows the cache is inside the profile, so
the guard has a fixed list of cache folders that may go (`CACHES_IN_AREAS`). A
rule cannot add to it.

`trash_can.rs` measures and empties the Trash. It is not part of the scan or of a
cleanup, and only runs after a question of its own.

The Disk page does not use the scan or the rules. `explore.rs` measures one
folder into a tree in memory, and only paths in that tree can be moved to the
Trash, never deleted for good. The guard's `check_any` also refuses a folder that
holds a protected one. Without Full Disk Access, it leaves out folders that make
macOS ask the user a question each.

`duplicates.rs` compares files of that tree: first by length, then by a SHA-256 of
both ends, then of the whole file. It counts only the user's own files, because a
copy in a project or a cache can go away with the next cleanup and must not be the
one that is left. `Found::trash` refuses a file unless another copy, not in the
same request, still has the length and date it had when it was compared.

The Apps page (`apps/`) does not use the rules either. It finds an app's data by
its exact ID or exact name, never by similar names, and looks everything up again
before it removes anything. An app counts as removed only when the system no
longer lists it, whatever its uninstaller answers; until then its data stays.

- **macOS** (`macos.rs`): the guard's `check_app` allows exactly that app in the
  Applications folders, and `check_app_data` exactly its own container. The
  integration test makes a dummy app in `~/Applications` and moves it to the Trash.
- **Windows** (`windows.rs`): the `Uninstall` keys in the registry, and Store apps
  through PowerShell. `registry.rs` decides what an entry means.
- **Linux** (`linux.rs`): `apt-get --simulate` says what goes along, and
  `pkexec dpkg --remove` gets exactly that list. dpkg refuses if another package
  still needs one of them. `packages.rs` reads what the tools print.

`registry.rs` and `packages.rs` only turn text into answers, so their tests run on
every system.

The Startup page (`startup/`) switches only items of the user's own account, and only
the way the system does it, so the system's own settings show the same state. It
never deletes an item. `switch` reads the list again first, refuses an item for all
users, and checks afterwards that the change holds. Arguments of a program are never
shown, because they can hold a password.

- **macOS:** `launchctl enable` and `disable` for the files in
  `~/Library/LaunchAgents`.
- **Windows:** the `StartupApproved` values that Task Manager uses. Microsoft does
  not document them.
- **Linux:** `Hidden` in the user's own autostart file.

The Status page is separate from all this. `status.rs` reads the system through
the `sysinfo` crate, and the app asks for readings only while the page is open.
`health.rs` reads the battery, heat, graphics and pending restarts, and `assess`
turns both into the score. A sensor that is not there costs no points.

### In the background

`app/lib/state/background.dart` decides when to scan and what the icon says. A scan of
its own is the same as one the user starts; nothing in that file can clean.
`schedule.rs` says when a scan is due, from the time of the last one in
`last-scan.json`, next to `audit.jsonl`.

The icon, the notifications and hiding the window are a little native code per system,
with the same methods on the channel `nkcleaner/desktop`:

| System | Files in `app/` | Uses |
|---|---|---|
| macOS | `macos/Runner/MainFlutterWindow.swift`, `AppDelegate.swift` | `NSStatusItem`, `UserNotifications` |
| Windows | `windows/runner/desktop.cpp` | `Shell_NotifyIcon`, on the app's own window |
| Linux | `linux/runner/my_application.cc` | Ayatana AppIndicator, `GNotification` |

While there is an icon, closing the window hides it. `--background` starts the app
without its window; the entry for signing in uses it (`startup::start_itself`). Release
builds run once on Windows and Linux: starting the app again shows the first window.
Debug builds don't, so they can run next to the installed app.

See [rules.md](rules.md) for the rule format and the guard's limits.

## CLI

```sh
cd engine
cargo run --release -p nkc-cli -- scan                      # whole home folder
cargo run --release -p nkc-cli -- scan ~/Documents --no-caches
cargo run --release -p nkc-cli -- clean ~/Documents         # dry run
cargo run --release -p nkc-cli -- clean ~/Documents --max-risk caution --only flutter,node --yes
cargo run --release -p nkc-cli -- clean --only installer --max-risk review   # installer files
cargo run --release -p nkc-cli -- disk ~/Documents          # what takes up space; view only
cargo run --release -p nkc-cli -- disk --older-than 365 --duplicates   # old large files, equal files
cargo run --release -p nkc-cli -- trash                     # what is in it; --empty --yes empties it
cargo run --release -p nkc-cli -- apps                      # with an ID: what removing it means
cargo run --release -p nkc-cli -- startup                   # with an ID: --off or --on
cargo run --release -p nkc-cli -- health
cargo run --release -p nkc-cli -- volumes
cargo run --release -p nkc-cli -- rules
cargo run --release -p nkc-cli -- doctor                    # what it finds on this computer
```

`doctor` changes nothing. It shows your home folder as `~`, so the output can go
into a bug report; read it first, because it lists your disks and open apps.

`clean` is a dry run unless you pass `--yes`. With `--yes` it moves items to
the Trash. Add `--delete` to remove them permanently. It leaves out recent
projects unless you add `--include-recent`.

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
  pkg-config libgtk-3-dev libayatana-appindicator3-dev libstdc++-12-dev \
  dpkg-dev xvfb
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
writes one entry to the real audit log. Keep the screen on and the app window
visible while it runs: macOS stops drawing a window nobody can see, and the test
then waits forever.

## Screenshots

The pictures in `docs/images/` show the real app with a stand-in for the Rust
engine and sample data, so nothing from your computer is in them. After a
design change, take them again on a Mac:

```sh
scripts/make-screenshots.sh
```

The sample data is in `app/integration_test/screenshots.dart`.
