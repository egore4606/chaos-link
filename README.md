<p align="center">
  <img src="docs/assets/hero.png" width="100%" alt="Chaos Link: a phone with effect buttons next to a CS2-style scene where the WASD keys are blocked">
</p>

<h1 align="center">Chaos Link</h1>

<p align="center"><b>Your friends press buttons on their phones and mess with your CS2 game.</b></p>

<p align="center">
  <a href="https://github.com/egore4606/chaos-link/actions/workflows/app.yml"><img src="https://github.com/egore4606/chaos-link/actions/workflows/app.yml/badge.svg?branch=main" alt="Build status"></a>
  <a href="https://github.com/egore4606/chaos-link/releases/latest"><img src="https://img.shields.io/github/v/release/egore4606/chaos-link?color=456aa6" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-8dbb9b" alt="License: MIT"></a>
</p>

<p align="center"><b>English</b> · <a href="README.ru.md">Русский</a> · <a href="README.uk.md">Українська</a></p>

<p align="center">
  <a href="https://github.com/egore4606/chaos-link/releases/latest/download/ChaosLink-Setup.exe"><img src="https://img.shields.io/badge/Download_for_Windows-b5493c?style=for-the-badge" alt="Download for Windows"></a>
  <a href="https://chaos.egore4606.eu/demo"><img src="https://img.shields.io/badge/Try_the_demo-456aa6?style=for-the-badge" alt="Try the demo"></a>
</p>

## What it does

You open a room on your PC and send the link to your friends. They open it on their phones, with nothing to install, and get a pad of 22 buttons: block your WASD, throw away your weapon, drop a grenade at your feet, let a cockroach loose on your screen. Every button has a break shared by all friends, so they have to agree on the best moment to ruin.

<table>
  <tr>
    <td width="50%"><img src="docs/assets/app-room.png" alt="Room tab: room code, password, connected friends and recent events"></td>
    <td width="50%"><img src="docs/assets/app-effects.png" alt="Effects tab: all buttons with their breaks and a preview of the selected effect"></td>
  </tr>
  <tr>
    <td align="center">The room: who is in and what they pressed</td>
    <td align="center">The effects: tune each one and try it on yourself</td>
  </tr>
</table>

## Getting started

1. Download [ChaosLink-Setup.exe](https://github.com/egore4606/chaos-link/releases/latest/download/ChaosLink-Setup.exe) and install it. No administrator rights needed.
2. Press **Open the room**, then **Copy the link**, and send it to your friends.
3. In the CS2 video settings choose **Fullscreen Windowed**, then play.

> [!TIP]
> Too much fun? <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>F12</kbd> releases every key, clears the screen and pauses the room. It works on top of the game, and you can change the shortcut.

> [!IMPORTANT]
> The app presses keys, moves the mouse, plays sounds and draws over the game. Install it only on your own computer and give the link only to people you know.

> [!WARNING]
> The white flash and the jumpscares can be dangerous for people with photosensitive epilepsy or sensitivity to sudden loud sounds. Turn them off on the Effects tab before you open the room.

## What friends can do

| Group | Effects |
| --- | --- |
| **Movement** | Jump, crouch, block WASD, drunk legs |
| **Weapon** | Reload, silent reload, pull out the knife, pull out the pistol, drop the weapon, random buy, special buy, hold left click, spam left click, spam right click, grenade at your feet |
| **Screen and jokes** | Jerk the aim, white flash, jumpscare, ad, cockroach, keyhole, message, footsteps behind you |

- **You set the rules.** Turn any effect off, change its break and duration, choose what random buy may purchase.
- **Your own media.** Seven jumpscares are included; add your own pictures and sounds to the folder.
- **Control from your phone.** Press **Control from your phone** and scan the code to pause the room or block a guest without leaving the game.
- **Guests stay in line.** Mute someone for 30 seconds, block them for good, or change the password to disconnect everybody.
- **Three languages.** The app and the installer speak English, Russian and Ukrainian.
- **Updates in one click.** The app installs new versions itself and brings the open room back.

## Requirements

- 64-bit Windows 10 or 11 and an internet connection on the gaming PC
- Any modern browser on the friends' phones or computers

In exclusive fullscreen Windows draws nothing over a game. The flash, jumpscare, ad and message then minimize CS2 for a moment, and the cockroach and keyhole do not work. That is why **Fullscreen Windowed** is recommended.

## How it works

```mermaid
flowchart LR
    P["Friend's phone"] -->|page and room address| W["chaos.egore4606.eu"]
    P -->|button presses, WebSocket| T["Cloudflare Tunnel"]
    T --> A["Chaos Link on your PC"]
    A -->|keys, mouse, screen| G["CS2"]
    A -->|tunnel address| W
```

The room runs on your computer. The website only tells a phone where to find it: the password and the button presses go through the tunnel, not through the website. The tunnel address changes every time, the link for friends stays the same. Details are in the [protocol description](docs/protocol.md) (in Russian).

## Security and privacy

- The room listens on `127.0.0.1` only. Friends can trigger the listed effects and nothing else: there is no remote shell and no file access.
- The room key and passwords are encrypted by Windows and cut out of logs and support reports.
- There is no service and no firewall change. The app starts with Windows only if you turn that on.
- The installer has no code signature yet, so Windows may warn about an unknown publisher. Do not turn off any protection for it. Download it only from this repository and [compare its SHA-256](docs/TRUST_AND_SIGNING.md).

> [!NOTE]
> The app reads your key bindings from the CS2 settings. It does not change the game's files, does not touch its memory and injects nothing into it. Still, the anti-cheat decides, and nobody can promise for it: play private matches, follow the platform's rules and keep Trusted Mode on. This is an independent project, not affiliated with Valve.

Please report vulnerabilities [privately](SECURITY.md).

<details>
<summary><b>Where the files are</b></summary>

| Folder | Contents |
| --- | --- |
| `%LOCALAPPDATA%\Chaos Link` | The app itself |
| `%APPDATA%\ChaosLink` | Settings, room key and passwords (encrypted by Windows), jumpscare files |
| `%LOCALAPPDATA%\ChaosLink-data` | Logs and temporary files |

Remove the app in Windows Settings like any other. The uninstaller can also delete your settings.

</details>

## Development

You need [Rust](https://rustup.rs) and [Node.js 22](https://nodejs.org).

```text
app/core/        Room, protocol, effects, settings. Runs and is tested on any system
app/src-tauri/   The Windows app: window, input, tunnel, installer
app/ui/          Interface: React and TypeScript
app/scripts/     Protocol and installer checks
docs/            Protocol, interface contract, trust in builds
```

```sh
cd app
cargo test -p chaos-link-core     # room and effects, no Windows needed
npm --prefix ui ci
npm --prefix ui run dev           # interface in a browser with ready-made states
```

The installer is built on Windows, from the repository root:

```powershell
./app/scripts/prepare-cloudflared.ps1
npm --prefix app/ui ci
cd app; npm --prefix ui exec -- tauri build --bundles nsis
```

## Contributing and support

Read [CONTRIBUTING.md](CONTRIBUTING.md) before a pull request and [SUPPORT.md](SUPPORT.md) if something does not work. Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## License

The code is available under the [MIT License](LICENSE). It does not cover some jumpscares and sounds, which belong to their authors. They are listed in [THIRD_PARTY_NOTICES.md](app/src-tauri/resources/THIRD_PARTY_NOTICES.md).
