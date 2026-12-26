# Chaos Link

**Your friends press buttons on their phones and mess with your CS2 game.**

[Русский](README.md) · [Website and demo](https://chaos.egore4606.eu) · [Download](https://github.com/egore4606/chaos-link/releases/latest/download/ChaosLink-Setup.exe)

![Chaos Link window with an open room](docs/app-room.en.png)

## Getting started

1. Download [ChaosLink-Setup.exe](https://github.com/egore4606/chaos-link/releases/latest/download/ChaosLink-Setup.exe) and install it. No administrator rights needed.
2. Press "Open the room", then "Copy the link", and send it to your friends. It opens right on their phones, nothing to install.
3. Start CS2.

Too much fun? `Ctrl+Shift+F12` releases every key, clears the screen and pauses the room. It works on top of the game, and you can change the shortcut.

> [!IMPORTANT]
> The app presses keys, moves the mouse and draws over the game. Install it only on your own computer and give the link only to people you know.

> [!CAUTION]
> The installer has no code signature yet, so Windows may warn about an unknown publisher. Do not turn off any protection for it. Download it only from here and [compare its SHA-256](docs/TRUST_AND_SIGNING.md).

## What friends can do

| Group | Effects |
| --- | --- |
| Movement | Jump, crouch, block WASD, drunk legs |
| Weapon | Reload, silent reload, pull out the knife, pull out the pistol, drop the weapon, random buy, hold left click, spam left click, spam right click, grenade at your feet |
| Screen and pranks | Jerk the aim, white flash, jumpscare, ad, cockroach, keyhole, message, footsteps behind you |

Seven jumpscares are included, your own pictures and sounds go into a folder. To pause the room and block friends without leaving the game, press “Control from your phone” and scan the code.

**CS2 setting:** choose “Fullscreen Windowed” in the video settings. In exclusive fullscreen Windows draws nothing on top of the game, so the flash, jumpscare, ad and message minimize it for a few seconds, and the cockroach and the keyhole do not work.

**Administrator rights** are not needed while Steam and CS2 are started normally.

Each effect can be turned off, given its own break and duration, and tried on yourself. Breaks are shared by all friends. Jumpscare pictures and sounds come from your own folders.

![Effects tab](docs/app-effects.en.png)

A guest can be muted for 30 seconds or blocked for good. A new password makes the old link useless and disconnects everybody.

## How it works

The room runs on your computer. The website only tells a phone where to find it: the password and the button presses go through a Cloudflare tunnel, not through the website. The tunnel address changes every time, the link for friends stays the same. See the [protocol](docs/protocol.md) (in Russian).

The app does not touch the game's files or memory and injects nothing into it. Still, the anti-cheat decides, and nobody can promise for it: play private matches, follow the platform's rules and keep Trusted Mode on.

It needs 64-bit Windows 10 or 11 and an internet connection. Remove it in Windows Settings like any other app; the uninstaller can also delete your settings. There is no service, no firewall change, and it starts with Windows only if you turn that on.

Development notes are in the [Russian README](README.md#для-разработки). There is no open-source license yet: the source can be viewed, all rights stay with the owner.
