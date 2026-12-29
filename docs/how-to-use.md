# How to use NKCleaner

This guide explains every page of the app. To install it, see
[Download](../README.md#download). The pictures are from macOS and show sample
projects. On Windows, the Trash is called the Recycle Bin.

- [Your first cleanup](#your-first-cleanup)
- [What the labels mean](#what-the-labels-mean)
- [The pages](#the-pages)
- [Restore something](#restore-something)
- [Full Disk Access on macOS](#full-disk-access-on-macos)
- [Common questions](#common-questions)

## Your first cleanup

1. Close your editors, simulators, browsers and AI apps, so none of their files are
   in use.
2. Open NKCleaner and click **Scan** on the Dashboard.
3. Look through **Projects**, **Caches**, **AI tools** and **System junk**. Safe
   items are already ticked. Untick anything you want to keep.
4. Open **Review**, leave **Move to Trash** on, and click **Clean**.
5. Confirm with **Move to Trash**.
6. Open a project or two and check that they still build. Then empty the Trash.
   The disk space comes back only after that.

The next build of a cleaned project takes longer, because its files have to be
made or downloaded again.

## What the labels mean

| Label | Meaning | Selected for you |
|---|---|---|
| **Safe** | Your tools rebuild it by themselves | Yes |
| **Caution** | It comes back, but needs a download or a reinstall, such as `npm install` | No |
| **Review** | It may not come back, such as Xcode archives, chat history or a file you downloaded. Read the line under the name first | No |
| **Recent** | You edited this project in the last 7 days. You can still pick it | No |
| **Kept** | NKCleaner won't clean it. The line under it says why | Can't be selected |
| **Info** | Only shown, because it takes a lot of space. The line under it says how to make it smaller | Can't be selected |

You can change the number of days for **Recent** in Settings.

A project folder is **kept** when git tracks files inside it, when git could not
be asked, or when a running program uses it, such as a dev server. It is also
kept when it is a git repository of its own or holds Solana program keys, which
no build can make again. Anything in a folder you protected in
Settings is kept too, and so is a folder that has a protected folder in it.

## The pages

### Dashboard

![The Dashboard before the first scan](images/start.png)

Click **Scan** to start. You can cancel at any time, and scanning never removes
anything.

![The Dashboard after a scan](images/dashboard.png)

After the scan, the large number is the space you can get back. **Safe**,
**+ Caution** and **All** change which items it counts, not what is selected.
The green part of the ring is the space your selection takes up. **Review** at
the bottom opens the list of selected items.

### Projects

![The Projects page](images/projects.png)

Every project with build output, largest first. Worktrees that Claude Code made
are shown as well. Click a project to see its folders. **Comes back with** tells
you how to get a folder back. Use the search box, **Hide kept** and the size
buttons to shorten the list. The folder button at the end of a row shows the
item in Finder, Explorer or your file manager.

### Caches

![The Developer caches page](images/caches.png)

Folders that tools such as Xcode, Gradle, npm, Go, uv and Homebrew share between
projects. While Docker is running on your computer, its build cache and images
without a name are listed too. Containers and volumes are not touched.

Cleaning a **Caution** cache means your tools download it again.
**Select all** also ticks Caution and Review items, so read the list if you use
it.

### AI tools

![The AI tools page](images/ai-tools.png)

How much disk each AI tool uses, and the parts you can clean, such as old versions
of Claude Code. The newest version and the one in use always stay. Chat and session
history is marked **Review** and is never selected for you: once it is gone, you
can't open those sessions again.

### System junk

![The System junk page](images/system-junk.png)

What browsers, other apps and the system leave behind.

- **Browsers and apps:** only the cache, which they download again. Passwords,
  history, cookies, extensions and open tabs are never touched. Close the app
  first; while it is running, its items are skipped.
- **Logs and temporary files:** only what did not change for a while: 30 days for
  logs, 7 days for temporary files and crash reports on Windows. Newer files
  stay.
- **Large items to clean up yourself:** only shown, such as iPhone backups, the
  previous version of Windows or packages Ubuntu downloaded. The line under the
  name says how to remove them.

The card at the top shows how much is in your Trash. **Empty Trash** removes
everything in it for good, also what you put there yourself. It is never part of
a cleanup and always asks first. On macOS it needs
[Full Disk Access](#full-disk-access-on-macos). On Windows it empties the Recycle
Bin of every drive. On Ubuntu it leaves the Trash of other disks alone.

### Installers

![The Installers page](images/installers.png)

Setup files and disk images in Downloads, in Documents and on your Desktop, in the
folders directly inside them, and in your home folder itself: `.dmg`, `.pkg`,
`.iso`, `.msi`, `.deb` and similar. An `.exe` is listed only if its name contains
"setup" or "install", but not "uninstall". A `.zip` is listed only if there is
nothing but an app or an installer in it.

Downloads that a browser never finished, such as `.crdownload` and `.part` files,
are listed once nothing was added to them for 7 days.

The buttons at the top show only older files.
None are selected for you, because a file you downloaded may not be available
any more. Apps you installed keep working without them.

A disk image that is open is kept. Eject it first.

### Review

![The Review page](images/review.png)

Everything you selected, from all pages. This is the last place to untick
something.

- **Move to Trash** lets you restore items until you empty the Trash.
- **Delete permanently** frees the space at once and can't be undone.
- **Quick select** picks all safe items, or all safe and caution items.

![The question before cleaning](images/confirm.png)

NKCleaner always asks before it cleans. Some items are cleaned with a tool's own
command instead of the Trash, for example old iOS simulators. The question then
shows the command. These can't be restored.

If an app must be closed first, the question names it. While that app is still
running, its items are skipped. The same happens if NKCleaner can't tell which
apps are running.

### History

![The History page](images/history.png)

Every item you cleaned, with its original place, date and size, and anything
that failed or was skipped.

### Disk

![The Disk page](images/disk.png)

See what takes up space in your home folder, a whole disk or any other folder.
Click a folder to open it. The button next to **Folders** switches between a list
and a map, where a larger area means more space.

![The map on the Disk page](images/disk-map.png)

**Largest files** lists the 100 largest files from all folders, or only those you
did not change for 6 months, a year or two years.

You can tick files and folders and move them to the Trash. NKCleaner can't judge
these for you, because they are your own files and no tool makes them again. So
it asks first, and it never deletes them permanently.

- Items with a lock can only be viewed, for example system folders, your
  Documents folder itself and folders you protected in Settings.
- Items under 1 MB are counted together as "smaller items".
- "Not measured" means NKCleaner may not open the folder. On macOS, Full Disk
  Access lets it measure most of them.
- Moving a file may free less than its size, because macOS can share the space
  between copies of a file.

![The Duplicates view](images/duplicates.png)

**Duplicates** finds files with the same contents, whatever they are called. It
reads files of the same size to compare them, which can take a few minutes. Tick
the copies you don't need. One copy of each file always stays, and NKCleaner
checks right before moving that this copy is still there and did not change.

Some files are left out:

- Files in projects, hidden folders and app data. Copies there have a reason.
- Files under 1 MB, and files that are only in the cloud, such as in iCloud or
  OneDrive.
- On macOS, copies that share their space, because removing them frees nothing.
  Copies made in Finder usually do.

### Apps

![The Apps page](images/apps.png)

Remove an app together with the data it leaves behind. Click **Remove** to see
exactly what would go:

![The question before an app is removed](images/remove-app.png)

- **Leaves behind** lists files named by the app's own ID, so they are certainly
  its. Caches are ticked for you. What can hold settings or documents is not.
- **Has the same name** can belong to another program too, so these are not
  ticked.
- The app goes first. If that fails, its data stays.
- Everything you tick goes to the Trash.

An app that is running, or that the system needs, can't be removed.

**On macOS** the app goes to the Trash too. Apple's own apps are not listed.
Apps that need an administrator, such as most from the App Store, must be removed in
Finder. NKCleaner leaves files in the shared `/Library` folder alone and keeps the
data if another copy of the app is installed. If macOS blocks a removal, allow
NKCleaner in System Settings > Privacy & Security > App Management.

**On Windows** NKCleaner opens the app's own uninstaller. Follow its steps; Windows
may ask for an administrator. Your ticked files move to the Recycle Bin once the
app is gone from Windows' list of installed apps. Apps from the Microsoft Store
are removed directly, and Windows removes their data too. Drivers and parts that
other programs need, such as the Visual C++ runtime, are left to Windows Settings.

**On Ubuntu** it lists deb packages with a menu entry that you installed, Snaps,
Flatpaks, and AppImages in your home folder, Applications, AppImages, Downloads
and Desktop folders.

- **deb:** the question lists other packages that go along, because they need this
  one. If the system needs one of them, nothing is removed. The system then asks
  for your password.
- **Snap** removes the app's data as well, and usually keeps a copy for a while. You
  can see it with `snap saved`.
- **AppImage:** the file goes to the Trash.

On Windows and Ubuntu, only AppImages can be restored. Install other apps again if
you need them.

### Startup

![The Startup page](images/startup.png)

Programs that start by themselves, most of them when you sign in. Switch off what
you don't need. Nothing is removed, so you can switch it on again. A change counts
from the next time you sign in; a program that is running now keeps running.

- **Yours** are the items of your own account.
- **Can only be viewed** are items for everyone who uses this computer. Changing
  them needs an administrator.
- **Program is gone** means the item points to a program that is not there any more,
  often because the app was removed. It is safe to switch off.

Not everything is in this list:

- **macOS:** apps under **Open at Login** are only in System Settings > General >
  Login Items & Extensions. **System settings** opens it.
- **Windows:** apps from the Microsoft Store are only in Windows Settings > Apps >
  Startup, and scheduled tasks only in Task Scheduler.
- **Ubuntu:** system services are not listed.

### Status

![The Status page](images/status.png)

How your computer is doing. **Health** starts at 100 and loses points for each thing
to look at: little free disk space, little free memory, heat, a worn battery,
updates that wait for a restart, or a long time without one. The reasons are listed
with their points. Below them are the battery, the heat of the processor and how
busy the graphics are. You see only what your computer reports. On macOS, NKCleaner
can't tell if an update waits for a restart.

The rest shows processor, memory, network, disk and the busiest processes. It updates every two seconds while the page is open. The
small charts show the last two minutes. Point at one to see the value at that
moment. This page only shows numbers and can't stop or change anything.

- A process can use more than 100%, because 100% is one processor core.
- Network traffic through a VPN is counted once.

### Settings

![The Settings page](images/settings.png)

Changes are saved and apply to the next scan. Protected folders count at once.
**Delete permanently** on the Review page is not saved: each time you open the
app, it is back on **Move to Trash**.

- **Scan folders:** where to look for projects. Your home folder is the default.
  To add another place, such as an external drive, click the folder button and
  choose it, or type its path and click **+**.
- **Protected folders:** nothing in these folders is ever cleaned, caches
  included.
- **Not searched for projects:** places where NKCleaner doesn't look for projects. Caches
  inside them, such as those in `~/Library`, are still listed under **Caches**.
- **Safety:** how many days a project counts as recent after an edit, and the git check.
  Leave the git check on.
- **What to scan:** projects, caches, system junk and installers.
- **In the background:** see below.
- **Custom rules:** teach NKCleaner about new folders. See
  [Writing rules](rules.md).

#### In the background

![In the background, on the Settings page](images/background.png)

All of this is off until you turn it on.

- **Keep running when the window is closed:** NKCleaner stays as an icon in the menu
  bar (macOS), the notification area of the taskbar (Windows) or the top bar (Ubuntu).
  Its menu opens the window, starts a scan, says when the last scan was, and quits the
  app. Without this, closing the window ends the app.
- **Start when you sign in:** only the icon appears, without the window. NKCleaner is
  then on the **Startup** page too. If you move the app, open it once so that it can
  correct its entry.
- **Scan by itself:** every day or every week, while NKCleaner is running. Such a scan
  only looks. **It never cleans anything.** You get a message if there is 1 GB or more
  that is safe to clean. The first scan is always one you start yourself, and
  NKCleaner doesn't scan by itself while you are looking at results.

On macOS, the system asks once whether NKCleaner may show notifications. On Windows,
the icon can be behind the small arrow of the taskbar. If you use a Linux desktop that
has no place for such icons, open NKCleaner again from the list of apps to get its
window back.

## Restore something

Open the Trash or Recycle Bin and restore the item. On Windows and Ubuntu,
right-click it and choose **Restore**. On macOS, right-click it and choose
**Put Back**. If macOS doesn't show **Put Back**, drag the item out to its old
place, which you can find in **History**.

If you already emptied the Trash, use the command that **Comes back with** showed
for the item, for example `flutter pub get` or `npm install`.

## Full Disk Access on macOS

macOS hides some folders from apps. NKCleaner works without Full Disk Access, but
it may miss some caches. To turn it on, click **Full Disk Access** at the bottom
of the menu, turn on NKCleaner in System Settings, then open NKCleaner again.
NKCleaner measures files and does not read what is in your documents or code, with
one exception: when you look for duplicates, it reads files of the same size to
compare them. In a `.zip` in the folders it searches for installers, it reads only
the names of the files.

## Common questions

**Why did my free space not change?** The items are still in the Trash. Empty it
to get the space back.

**Will my code be deleted?** In your projects, NKCleaner cleans only folders that a
rule names, such as `build`, `target` or `node_modules`, and keeps any project folder that
has git-tracked files in it. If you keep your own files in such a folder and
don't track them with git, untick it.

**Why is a project missing from the list?** It has no build output, it is smaller
than the size button you chose, or it is outside your scan folders.

**Why is a project not selected?** You edited it in the last 7 days. Tick it
yourself if you want to clean it.

**Why is a project kept?** Often git tracks files in the folder, or a program is
using it. The line under its name says which.

**Why does it say that cleaning is off?** NKCleaner could not read your settings
or one of your own rule files, and those can list things to keep. The message
names the file. Fix or remove it, then click **Try again**.

**Something failed or was skipped. What now?** The Review page shows the reason.
Often an app is still using the files: close it, scan again and clean again.

**Why does it say that a disk has no Trash?** On Ubuntu, another drive may not
let you keep a Trash on it. NKCleaner does not copy the items to your home disk
instead. Choose **Delete permanently** if you are sure.

**Can I run it with `sudo`?** No. It would clean the wrong home folder, or fill
the Trash with files you can't restore. Start it as yourself.

**Does NKCleaner send anything to the internet?** No. It works only on your
computer.
