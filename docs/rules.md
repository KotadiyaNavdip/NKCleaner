# Writing NKCleaner rules

NKCleaner only cleans what a rule describes. Rules are TOML. The built-in rules
are in `engine/nkc-core/rules/`. Your own rules go in
`~/.config/nkcleaner/rules/*.toml`. A rule in your folder with the same `id` as
a built-in rule replaces it.

## Project artifacts

```toml
[[project]]
id = "flutter"                  # unique id, also the ecosystem name
name = "Flutter / Dart"
markers = ["pubspec.yaml"]      # any one of these must be in the project folder

  [[project.artifact]]
  target = "build"              # relative to the project folder; may contain "/"
  label = "Build output"
  risk = "safe"                 # safe | caution | review
  regen = "flutter build / flutter run"
```

A marker can be:

- an exact name, such as `pubspec.yaml`
- a suffix, such as `*.xcodeproj`
- a relative path, such as `ProjectSettings/ProjectVersion.txt`

A `target` must be a plain relative path. Its last name can have one `*` after at
least three letters, such as `cmake-build-*`. Absolute paths and `.` or `..`
components are rejected when the rules load.

What the risk levels mean:

| risk      | meaning                                       | in the app                |
|-----------|-----------------------------------------------|---------------------------|
| `safe`    | rebuilt automatically by the next build       | selected by default       |
| `caution` | can be rebuilt, but needs a download or install step | listed, not selected |
| `review`  | listed for information only                   | never selected for you    |

## Global caches

```toml
[[cache]]
id = "xcode.derived_data"
name = "Xcode DerivedData"
os = ["macos"]                  # omit for all; values: macos, linux, windows
paths = ["~/Library/Developer/Xcode/DerivedData"]
risk = "safe"
regen = "Rebuilt by Xcode on next build"
# command = ["xcrun", "simctl", "delete", "unavailable"]   # run this instead of trashing
# quit_first = ["Cursor"]                                  # skip while this app runs
# inside = ["caches", "index"]                             # clean only these folders in each path
# keep_newest = 2                                          # keep the 2 folders changed last
# files = true                                             # the paths can be single files too
# older_than_days = 30                                     # clean only what is old in the folder
# group = "system"                                         # list it on the System junk page
# report_only = true                                       # show its size, never clean it
```

A path can have a `*` in each name after the first, such as
`{cache}/copilot/pkg/*/*`.

`inside` is for a folder that also holds something to keep. JetBrains IDEs, for
example, keep earlier versions of your files next to their caches.

`keep_newest` is for old versions. It needs a `*` at the end of every path, and
counts separately in each folder. A version that a link next to it or in
`~/.local/bin` points to is kept as well, and so is one that is running.

`older_than_days` is for folders such as `Temp`. The folder stays, and each thing
directly in it goes only if nothing in it was changed or put there for that many
days, and no running program uses it.

`group = "system"` lists the rule on the System junk page. There, `regen` is shown
as it is, and the first part of the `id` picks the section: `browser`, `app`,
`system` or `storage`.

`report_only` is for things that take a lot of space but must be removed in
another way, such as Android emulators. `regen` then says how. It works for
project artifacts too.

A `command` is looked for in your `PATH` and in the usual folders for developer
tools. If it is not installed, the item is listed but cannot be cleaned. A rule
with a `command` can leave out `paths` if the tool has no folder for it. Only
Docker's `builder prune` and `image prune` can be measured this way.

`quit_first` lists apps that must be closed. Use the name of the app, or
`{ app = "VS Code", process = "Code" }` when its program has another name. The
process is the program's file name without `.exe`. On macOS it can also be the
name of the `.app`, without `.app`. For a program with a common name, give the
end of its path, such as `jbr/bin/java`. If NKCleaner cannot tell which programs
are running, it skips these items.

If one of your rule files has an error, NKCleaner names it and cleans nothing
until you fix it.

Each path must start with one of these:

| token      | macOS                           | Windows          | Linux            |
|------------|---------------------------------|------------------|------------------|
| `~`        | home folder                     | `%USERPROFILE%`  | home folder      |
| `{cache}`  | `~/Library/Caches`              | `%LOCALAPPDATA%` | `~/.cache`       |
| `{local}`  | `~/Library/Application Support` | `%LOCALAPPDATA%` | `~/.local/share` |
| `{config}` | `~/Library/Application Support` | `%APPDATA%`      | `~/.config`      |

Only a `report_only` rule can also start with `/` or a drive such as `C:/`.

Electron apps such as VS Code and Cursor keep their data in `{config}`. The last
part of a path can contain one `*`, such as `{cache}/Google/AndroidStudio*`.
Write paths with `/` on every OS.

On Windows, a tool's folder in `%LOCALAPPDATA%` often holds installed programs
or settings as well as its cache. Name the cache folder itself: for example
`{local}/Yarn/Cache`, because `Yarn\Data` holds globally installed packages.

## AI tools

```toml
[[tool]]
id = "claude_code"              # unique id
name = "Claude Code"
# os = ["macos"]                # omit for all
data = ["~/.claude", "{cache}/claude-cli-nodejs"]

[[cache]]
id = "claude_code.debug"
tool = "claude_code"            # shows this cache on the AI tools page
name = "Claude Code debug logs"
paths = ["~/.claude/debug"]
risk = "safe"
regen = "Recreated by Claude Code"
```

A `[[tool]]` rule lists the folders an AI tool keeps its data in. The scan
adds up their size to show how much disk the tool uses. These folders are
never cleaned because of the tool rule. A folder listed inside another listed
folder is counted once. `data` paths follow the same format as cache paths.

A cache rule with `tool = "<id>"` is a cleanable folder of that tool. It
appears on the AI tools page instead of the Caches page. The `tool` must name
an existing `[[tool]]` rule.

Chat history, session transcripts and downloaded models use `risk = "review"`,
so they are never selected for you.

Built-in AI tool rules are in `engine/nkc-core/rules/ai_tools.toml`. A tool
that is not installed is not shown. To add another tool, put a `[[tool]]` rule
and its caches in `~/.config/nkcleaner/rules/`.

## Skips

```toml
[[skip]]
contains = "bin/flutter"        # or: name = ".git"   or: suffix = ".app"
                                # or: prefix = ".Trash-"
reason = "Flutter SDK checkout"
```

The project scan never goes into a skipped folder.

## What rules cannot override

Even when a rule matches, the guard in `engine/nkc-core/src/guard.rs` refuses
to remove these:

- symlinks and mount points
- folders you protected in Settings, and folders that contain one
- the home folder and standard folders such as `~/Documents` and `~/Library`
- AI tool folders themselves, such as `~/.claude` and `~/.gemini` (folders
  inside them can be cleaned)
- system locations
- iCloud, Mail, Messages, Keychains and app containers
- apps in the Applications folders (only the Apps page can remove one)
- on Linux: Snap and Flatpak app data, `~/.local/bin`, keyrings, browser
  profiles, JetBrains Toolbox, and any folder with a mount point inside it
- on Windows: OneDrive folders, network drives, `AppData\Local\Packages`,
  `AppData\Local\Programs`, Microsoft's folders in `AppData`, and JetBrains
  Toolbox
- anything inside `.git`, `.ssh` or a Photos library

Right before it removes anything, the cleaner checks these things again:

- the rule still produces exactly this path
- the project's marker file is still there
- git does not track any file inside the folder (letter case is ignored)
- the project was not edited since the scan
- none of the rule's `quit_first` apps is running
