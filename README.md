# NKCleaner

A cleanup tool for developers, for macOS, Windows and Ubuntu. It finds old build
output and caches, shows how much space you can get back, and removes only what
you approve.

![The NKCleaner dashboard after a scan, with 31.4 GB ready to clean](docs/images/dashboard.png)

**[Download](#download)** · **[How to use](#how-to-use)** · **[Full guide](docs/how-to-use.md)**

> This is an early version. Windows and Ubuntu support is new and has not been
> tested on a real PC yet, so check the list carefully before you clean there.

## What it finds

- **Project build output:** Flutter `build/`, `node_modules`, Cargo `target/`,
  Gradle, Xcode, Python, .NET, Unity and more.
- **Developer caches:** Xcode DerivedData, Gradle, pub, npm, Cargo, CocoaPods,
  Homebrew, VS Code, JetBrains and others.
- **AI tools:** how much disk Claude Code, Claude, ChatGPT, Codex, Gemini,
  Cursor, Antigravity, Ollama and others use, and which of their caches you can
  clean.
- **System junk:** caches of browsers and apps such as Slack and Discord, old logs
  and temporary files. Passwords, history, cookies and open tabs are never
  touched. It also shows the size of your Trash and can empty it.
- **Installers:** `.dmg`, `.pkg`, `.msi`, `.deb` and other setup files left in
  Downloads and similar places, and downloads that were never finished.

It also has a few tools:

- **Disk** shows what takes up space in any folder, as a list or a map, and
  finds old large files and duplicates. It can move files you pick to the Trash.
- **Apps** removes an app together with the data it leaves behind. On Windows it
  starts the app's own uninstaller; on Ubuntu it removes deb packages, Snaps,
  Flatpaks and AppImages.
- **Startup** lists what starts by itself when you sign in. You can switch your own
  items off and on again.
- **Status** shows how your computer is doing: a health score with its reasons,
  battery, heat, graphics, processor, memory, network, disk and the busiest
  processes.

NKCleaner can also stay in the menu bar or the notification area and scan every day
or week. It tells you what it found and never cleans by itself. This is off until you
turn it on in Settings.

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

## How to use

The pictures are from macOS and show sample projects.

### 1. Scan

Open NKCleaner and click **Scan**. It looks through your home folder. Scanning
never removes anything.

![The dashboard before the first scan, with the Scan button](docs/images/start.png)

### 2. Check what it found

Open **Projects**, **Caches**, **AI tools**, **System junk** and **Installers**
in the menu. Click a project to see its folders, and tick or untick what you want to clean. Each item has a
label:

| Label | Meaning | Selected for you |
|---|---|---|
| **Safe** | Your tools rebuild it by themselves | Yes |
| **Caution** | It comes back, but needs a download or a reinstall | No |
| **Review** | It may not come back, such as Xcode archives, chat history or a file you downloaded | No |
| **Recent** | You edited this project in the last 7 days. You can still pick it | No |
| **Kept** | NKCleaner won't clean it: git tracks files in it, a program is using it, or you protected the folder | Can't be selected |
| **Info** | Only shown, because it takes a lot of space. The line under it says how to make it smaller | Can't be selected |

![The Projects page with one project open and one recent project](docs/images/projects.png)

### 3. Review and clean

Open **Review** to see everything you selected. Leave **Move to Trash** on,
click **Clean** and confirm.

![The Review page with the list of selected items and the Clean button](docs/images/review.png)

### 4. Empty the Trash

The disk space comes back when you empty the Trash or Recycle Bin. Before you
do, open your projects and check that they still build. Until then you can
restore anything. **History** lists every item and where it was.

The [full guide](docs/how-to-use.md) explains every page, the settings, how to
restore items, and common questions.

## Is it safe?

- **You decide.** Nothing is removed until you review the list and confirm.
- **Trash first.** Items go to the Trash or Recycle Bin, unless you choose
  **Delete permanently**.
- **Your code stays.** In projects, only folders that a rule names, such as `build` or
  `node_modules`, can be cleaned, and only inside a real project. A folder that
  has git-tracked files in it is kept.
- **Checked twice.** Every item is checked again right before it is removed.
- **Your own list.** Nothing in a folder you add to **Protected folders** in
  Settings is ever cleaned.
- **Protected places.** System folders, keychains, SSH keys, mail and photo
  libraries can't be cleaned, even by a custom rule.

[How it works](docs/development.md#how-it-works) has the details.

## Known limits

- It checks if browsers, AI apps, Xcode, VS Code and JetBrains IDEs are open
  before it cleans their caches. Close other editors and simulators yourself.
- Caches of Safari, Microsoft Teams and Spotify are not covered. Neither is
  anything that needs an administrator; for some of that, such as old packages
  on Ubuntu, it shows the size and what to do.
- Apps on Windows and Ubuntu are removed for good, not moved to the Trash. You
  can install them again.
- For Docker, only the build cache and images without a name can be cleaned, and
  only while Docker is running on your computer.

Planned: scheduled scans and a menu-bar icon, signed macOS and Windows apps, and a
Windows ARM64 build.

## For developers

- [Development](docs/development.md): code layout, command-line tool, building,
  packaging, releases and tests
- [Writing rules](docs/rules.md): teach NKCleaner about new folders

## License

NKCleaner is available under the [MIT License](LICENSE).
