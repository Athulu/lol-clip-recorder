# <img src="src-tauri/icons/ikona.svg" width="36" align="top" alt=""> LoL Clip Recorder

A lightweight Windows app that records your League of Legends matches, finds the action, and turns it into clips. No Overwolf, no OBS, no account.

**[Download the latest installer](https://github.com/Athulu/lol-clip-recorder/releases/latest)** (Windows, 64-bit)

![Match view with the video, timeline and list of detected actions](docs/screenshots/player.png)

## Features

- **Automatic recording.** Leave the app running and play. Recording starts and stops with the match. Closing the window hides the app to the system tray, so it keeps recording.
- **Action detection.** Kills, assists, deaths, turrets, dragons, Elder, Baron, and stolen objectives. Events close together are merged into one action window.
- **Actions only or full match.** Keep just the replays of the action to save disk space, or the whole recording. You choose which kinds of action are worth keeping.
- **Instant replay shortcut.** Press `Ctrl + F3` during a match to save the last 15 seconds. Both the shortcut and the length can be changed.
- **Timeline and clip export.** Jump between actions, drag the handles around the part you want, and export it as MP4 without re-encoding.
- **Automatic hardware encoding.** The app tests your graphics cards on first start and picks the lightest method that works. You can also choose H.264 or HEVC on NVIDIA (NVENC), AMD (AMF) or Intel (Quick Sync) yourself.
- **Updates from Settings**, checked only when you press the button.
- **Your voice together with the game sound**, plus separate audio tracks for system sound and microphone.
- **English and Polish interface.**

## Screenshots

| Matches | Settings |
| --- | --- |
| ![List of recorded matches](docs/screenshots/matches.png) | ![Settings](docs/screenshots/settings.png) |

## Installation

1. Download the `.exe` installer from [Releases](https://github.com/Athulu/lol-clip-recorder/releases/latest) and run it. FFmpeg is included.
2. The installer is not code-signed, so Windows SmartScreen may show a warning. Choose **More info → Run anyway** if you trust the source.
3. Keep the app running and start a match. The encoder is picked automatically.

Recordings are saved to `Videos\LoLClips` by default, in one folder per day and match. Clips you cut or save with the shortcut go to a separate folder, `Videos\LoLClips - moje klipy`, so you can delete recordings in bulk without losing them. Everything stays on your computer.

## How it works

The app reads match events from Riot's official [Live Client Data API](https://developer.riotgames.com/docs/lol#game-client-api), which the game serves locally at `127.0.0.1:2999`. It does not read the game's memory, inject code or modify game files, and it needs no API key. The screen is captured and encoded by FFmpeg. Champion icons are downloaded from Riot's Data Dragon.

Ultimate tracking works only if the game exposes the ability's cooldown.

## Building from source

Requirements: Windows, [Node.js](https://nodejs.org) 22.18 or newer, [Rust](https://rustup.rs) with the MSVC toolchain, and a shared build of [FFmpeg](https://github.com/BtbN/FFmpeg-Builds/releases) (`win64-gpl-shared`) with its `bin` folder in `PATH`.

```powershell
npm install
npm run tauri dev      # run the app in development
npm test               # frontend tests
npm run installer      # build the installer
```

Pushing a `v*` tag builds the installer on GitHub and publishes it as a release with the notes from `docs/release-notes.md`.

Backend tests run with `cargo test` inside `src-tauri`.

Built with [Tauri 2](https://tauri.app), Rust, React, TypeScript and Tailwind CSS. The [specification](docs/SPECYFIKACJA.md), other documents in [`docs`](docs) and code comments are in Polish.

## License

The source code is available under the [MIT License](LICENSE). The installer bundles FFmpeg, a separate program licensed under the GPLv3. Its license text is installed next to it, and its source code is available at [ffmpeg.org](https://ffmpeg.org).

LoL Clip Recorder isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
