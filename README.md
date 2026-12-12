# Fishy Client

A lightweight, open-source launcher for your Epic Games library, written in Rust with a fish-themed pixel-art UI.

It signs you in, shows your games, installs them, updates them (downloading only what changed) and starts them. Windows 10/11 only.

![Fishy Client's Library: game cards with Install, Play and Update buttons, on a dark sea-themed background](docs/images/library.png)

*The Library, shown in demo mode with made-up games.*

## How light is it?

**These numbers are from version 1.0.0** and haven't been measured again since. Later versions added the Store, achievements, the Manage box and more, so today's numbers may differ.

Measured on one Windows 11 PC (16 cores) on 2026-11-22, each launcher started from fully closed and left idle:

| | Fishy Client 1.0.0 | Epic Games Launcher |
|---|---|---|
| Program on disk | **9 MB** | 869 MB |
| Memory in use | **429 MB** | 1,449 MB |
| Processor use while idle | **0.3 %** | 1.7 % |
| Processes | **7** | 10 |
| Windows services added | **none** | 2 |

Most of Fishy Client's memory is Microsoft WebView2, which draws the window. Numbers vary a little between PCs and runs.

## Install

Download `Fishy Client_<version>_x64_en-US.msi` and double-click it. It installs to `C:\Program Files\Fishy Client\` with a Start menu shortcut.

**"Windows protected your PC":** Windows (SmartScreen) will probably show this when you open the installer. It appears because the installer isn't code-signed yet: that needs a certificate this free hobby project doesn't have, and Windows warns about any new program it hasn't seen many people run. It doesn't mean a virus was found. If you downloaded the file from this project's [Releases page](https://github.com/Gnammahh/fishy-client/releases), click **More info**, then **Run anyway**. If you got it anywhere else, don't run it.

Updates don't show this prompt again: Fishy Client checks each update's signature itself (see [Privacy](#privacy)).

Uninstalling (Settings → Apps → Installed apps) removes the program but keeps your games, settings and sign-in. To remove those too, use **Settings → Delete all my data** in Fishy Client first.

### Games already on your PC, and moving games
- **Locate:** a game is already on this PC but not in Epic's launcher (a copy on another drive, or after reinstalling Windows)? In its Install box press **Locate its folder** and pick the game's folder. Fishy Client checks every file against Epic's newest file list: if all are there, the game is installed at once; if some are missing or older, **Download them** fetches only those.
- **Move:** a game's Manage box has **Move…**. Pick a folder and the game goes into it. On the same drive it's instant; to another drive every file is copied (with a progress bar and **Stop**), then the old folder is deleted. Until the copy is complete the game stays where it was. A game shared with Epic's launcher can be moved too, but Epic's launcher won't find it in the new place.
- **Remove from Fishy Client:** in the Manage box, under Uninstall. Fishy Client forgets the game but keeps its files; add it back any time with **Locate**.

### Games you already installed with Epic's launcher
If Epic's launcher already installed some of your games, the Library shows "3 games installed by Epic's launcher can be added." This works with both Epic's old launcher and its new one (from December 2026). Press **Add them**: each game's files are checked (a few seconds) and the game shows as Installed, with nothing downloaded. If some files are missing or damaged, press **Download them** to fetch only those.

- The game stays in Epic's folder, so both launchers see it. Uninstalling it in Fishy Client deletes its files, and Epic's launcher then shows it as broken. To stop using it in Fishy Client only, press **Remove from Fishy Client** in its Manage box instead: the files stay and Epic's launcher keeps it. Updating it in one launcher can make the other ask for an update or a repair.
- A game you uninstall with Epic's launcher (or whose folder you delete) disappears from Fishy Client's installed games by itself the next time it starts. A game on a USB drive that's just unplugged stays.
- **Games with optional parts (Fortnite):** they're added with the parts Epic installed, which Fishy Client reads from the files on disk. Fortnite comes with its pieces (Save the World, LEGO Fortnite). Updates in Fishy Client download only the parts you have, plus any brand-new part. Don't want Save the World or LEGO Fortnite? Remove them in **Epic's launcher** (Library, Fortnite's ⋯, **Manage**, **Optional content**): Fishy Client then forgets them and stops updating them. Fishy Client can't remove them itself while Epic's launcher still lists them, because Fortnite would keep looking for their files and refuse to start ("Pak not found"). A game with optional parts that isn't installed yet must be installed with Epic's launcher first: Fishy Client can't show which parts to pick.
- **It only works one way.** Games you install with Fishy Client don't show in Epic's launcher: Epic only accepts games it downloaded itself, and its Install box won't use a folder that already has files in it. If you want a game in both launchers, install it with Epic's launcher and then press **Add them** in Fishy Client.
- New games can go into `C:\Program Files\Epic Games` too (**Use Epic's folder** in the Install box or Settings). Windows asks for permission once per game, the way Epic's launcher does: only that one game folder is created with administrator rights, and everything else (downloads, Play) runs without them.
- Games another store installs (EA app games such as STAR WARS Battlefront II) show in your Library with "Installs through the EA app": Fishy Client can't install or start those. Use Epic's launcher or the EA app.

## Warnings: please read before using Fishy Client

**Use it at your own risk.** Fishy Client is a free hobby project. It is provided "as is", with no warranty (see the GPL licence).

### Your Epic account could be restricted
- **Fishy Client is not made, approved or supported by Epic Games.** It is not affiliated with Epic Games in any way. "Epic Games" and "Epic Games Store" are Epic's trademarks.
- **Epic doesn't officially allow third-party launchers.** To work, Fishy Client identifies itself to Epic as the Epic Games Launcher, the same way the open-source launchers [Legendary](https://github.com/derrod/legendary) and [Heroic](https://heroicgameslauncher.com/) do.
- Those launchers have been used for years, and we know of **no bans for normal use** (signing in, installing and playing games you own). But **the risk is not zero**: Epic could decide to suspend or restrict accounts that use unofficial launchers, at any time and without warning.
- **If losing your Epic account would hurt** (many games, money spent, Fortnite items), think twice. The zero-risk option is a second Epic account that only holds free games.
- Only use it with **your own account** and **games you own**. Don't share your sign-in.

### Some games won't work
- **Fortnite: not tested with Fishy Client.** Tools built on Legendary report that it starts on Windows (the "doesn't work" reports are mostly from Linux, where its anti-cheat can't run). It's the game Epic watches most closely, so if you want to try it, use a second account first.
- **Online games with anti-cheat** (Easy Anti-Cheat, BattlEye) may refuse to start or go online without Epic's own launcher. **Don't try to force them** (for example by changing their files): that's the kind of thing anti-cheat systems ban for.
- Games that start through **Ubisoft Connect, the EA app or Rockstar's launcher** aren't supported yet.
- There's **no Epic overlay**: no in-game friends list or achievement pop-ups.
- **The Store is Epic's own website** in a Fishy Client window: Fishy Client shows this week's free games and opens Epic's pages, but buying, getting free games, refunds and gifts are things you do yourself on Epic's page. Fishy Client never clicks anything there for you.

### It can stop working
- Epic can change how its sign-in or downloads work at any time. Signing in, downloading or starting games may then **break until Fishy Client is updated**, and there's no promise when that will be.
- When that happens, Fishy Client says **"Epic changed something. Update Fishy Client, or check back later."** instead of guessing. Your games and sign-in are kept. Fishy Client offers its own fix as soon as one is released. (For contributors: [docs/EPIC-CHANGES.md](docs/EPIC-CHANGES.md).)

### Your files and PC
- **Uninstall** on a game's card, and **Delete all my data** when you also tick your games, **permanently delete those game folders.** Double-check before confirming. (Uninstalling Fishy Client itself keeps your games.)
- The installer **isn't code-signed**, so Windows shows "Windows protected your PC". Only download Fishy Client from this GitHub page: a copy from anywhere else could be changed to steal your account.
- While a game starts, **other programs on your PC can read the one-time sign-in code** Fishy Client gives it (Epic's own launcher and Legendary have the same limit). Only use Fishy Client on a PC you trust.

This page is not legal advice. If you're unsure, read [Epic's terms](https://www.epicgames.com/site/en-US/tos) or don't use unofficial launchers.

## Privacy

**In short:** Fishy Client talks only to **Epic** (to sign you in, list, download and start your games) and to **GitHub** (to check for its own updates). It has **no telemetry, analytics or tracking**, and no server of its own. Nothing about you is sent to the people who make it.

### Signing in
- You sign in on **Epic's own login page**, in a private app window. Your password goes to Epic only; Fishy Client never sees it.
- Fishy Client never reads or copies browser cookies, and the login window has no access to the app.
- The sign-in (Epic's access and refresh tokens, your display name and account ID) is stored in **Windows Credential Manager**, in entries named `FishyClient`. Never in a file. **Log out** removes it and ends the session at Epic.

### What is sent, and to whom
Fishy Client itself only talks to Epic (and to GitHub for its own updates), always over HTTPS with normal certificate checks:

| Address | Why |
|---|---|
| `www.epicgames.com` | the login page |
| `account-public-service-prod03.ol.epicgames.com` | signing in, keeping you signed in, logging out, the one-time code a game needs to start |
| `library-service.live.use1a.on.epicgames.com`, `catalog-public-service-prod06.ol.epicgames.com` | your list of games, their titles and cover art |
| `launcher-public-service-prod06.ol.epicgames.com` | where to download a game and its newest version |
| `ecommerceintegration-public-service-ecomprod02.ol.epicgames.com` | an ownership token, only for the few games that need one to start |
| Epic's download servers (addresses Epic gives for each game) | the game files themselves |
| `store-site-backend-static-ipv4.ak.epicgames.com` | the list of this week's free games on the Store page (nothing about you is sent) |
| `launcher.store.epicgames.com` | a game's achievements and which ones you unlocked, when you open its page (your sign-in and account ID are sent) |
| `store.epicgames.com` and Epic's image servers | the Store window is Epic's own website, so Epic sees what you do there, as in any browser. Your sign-in there is remembered until you **Log out** in Fishy Client |
| `github.com` | checking at start-up whether a newer Fishy Client exists, and downloading it after you press **Update now**. Only a normal download request is sent: no account details, no game list. Turn it off in **Settings → Check for Fishy Client updates** |

**Pop-ups from the Store window:** when you buy something or sign in on Epic's store page, Epic's page can open pop-up windows, for example a payment provider's checkout (such as PayPal). Fishy Client lets them open so buying works, but it doesn't choose or check where they go: they come from Epic's website, and whatever you type there goes to that provider, as in any browser. Pop-ups have no address bar, and no access to Fishy Client itself or to the sign-in it keeps in Windows Credential Manager.

Each downloaded piece is checked against Epic's file list, so a changed file is never installed. Fishy Client updates itself only after you press **Update now**, and only installs updates signed with the maintainer's private key, so a changed or fake update is refused.

When a game starts, Fishy Client passes it your Epic display name, account ID, language and a one-time code, the same as Epic's launcher does. While the game is starting, other programs on your PC could read these from its command line (the same limit Epic's launcher and Legendary have).

### What is stored on your PC
| Where | What |
|---|---|
| Windows Credential Manager, `FishyClient` | your sign-in (see above) |
| `%APPDATA%\FishyClient\settings.json` | your settings |
| `%APPDATA%\FishyClient\library.json` | your list of games, so the Library shows at once |
| `%APPDATA%\FishyClient\installed.json` | your installed games: folder, version, size, install date, when you last pressed Play (for the "Recently played" sort), time played through Fishy Client, and each game's Manage box choices (auto update, priority download, launch options, which shortcuts Fishy Client made) |
| your Desktop, and Start menu → `Fishy Client` | game shortcuts, only the ones you make with **Create** in a game's Manage box. **Remove**, uninstalling the game and **Delete all my data** delete them (only shortcuts that still start that game through Fishy Client; anything else you put there stays) |
| `%APPDATA%\FishyClient\manifests\`, `downloads\` | file lists for installed games, and downloads in progress |
| `.fishy-update\` inside a game's folder | an update while it downloads: new files wait there and move into the game only at the end, so **Cancel** leaves the game as it was. Deleted when the update finishes or is cancelled, on Uninstall and by **Delete all my data** |
| `%APPDATA%\FishyClient\logs\` | logs, kept for 7 days |
| `%TEMP%\FishyClient\` | an ownership token file for the few games that need one; deleted when Fishy Client starts |
| `%LOCALAPPDATA%\com.fishyclient.app\` | the app window's own browser cache (for example cover images), made by Microsoft WebView2 |
| the Registry `Run` key | only if you turn on **Start with Windows** |

**Logs** never contain your tokens, sign-in codes, Epic's error messages, account ID, email or name, and a filter masks anything secret-looking as a second safety net. They do contain file paths, but your user folder is written as `%USERPROFILE%` (for example `%USERPROFILE%\Games\…` instead of `C:\Users\you\Games\…`), so your Windows user name isn't in them. Logs never leave your PC.

**Running games:** after you press Play, Fishy Client checks every 5 seconds which programs are open, so it can show "Running". It only compares their file paths with the game's folder, in memory. They are never logged, saved or sent. The check stops when the game closes.

**Games from Epic's launcher:** when the Library opens, Fishy Client **reads** (never changes) Epic's list of installed games in `C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests\`, and, when you press **Add them**, each game's own `.egstore` file list and file sizes. Those files hold no account details. The log only says how many games were found and which game IDs were added, never folder paths.

**Your files:** Fishy Client only reads and writes the folders you pick for games, plus the places above. It doesn't scan your drives, read save files or browser profiles, or collect hardware details.

### Deleting everything
**Settings → Delete all my data** logs you out, removes your sign-in from Credential Manager, deletes everything in `%APPDATA%\FishyClient`, empties the app window's browser cache and turns off Start with Windows. You choose whether your installed games are deleted too. (The empty WebView2 folder `%LOCALAPPDATA%\com.fishyclient.app\` stays while Fishy Client is installed; uninstalling doesn't remove it, so delete it by hand afterwards if you like.)

## Develop

Requirements: Rust (rustup), Microsoft C++ Build Tools, Node.js. In PowerShell, use `npm.cmd` (PowerShell blocks plain `npm` on some PCs).

```powershell
cd app
npm.cmd install
npm.cmd run tauri dev     # opens the app window
npm.cmd test              # UI unit tests
npm.cmd run dev           # UI only, in a browser: add ?mock=signedout, signedin or offline
npm.cmd run tauri build   # builds the .msi into target\release\bundle\msi\
```

```powershell
cargo test --workspace   # Rust tests (from the repo root)
```

Every push and pull request is checked on GitHub Actions (`.github/workflows/ci.yml`): build, both test suites, `svelte-check`, and a scan of Rust and npm dependencies for known vulnerabilities. Releases are still built and signed on the maintainer's PC ([docs/RELEASING.md](docs/RELEASING.md)).

The full design and progress log is in [docs/superpowers/specs/2026-11-20-fishy-client-design.md](docs/superpowers/specs/2026-11-20-fishy-client-design.md).

## Plans

- **A Linux version is planned** (no date yet). First signing in, the Library and downloads; then starting games through Proton or Wine, which you install yourself. Help testing on Linux or a Steam Deck is welcome: open an issue.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
