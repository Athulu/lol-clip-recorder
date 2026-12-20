- **Updates from the app.** Settings now show the app version and a button that checks for a newer release on GitHub. If there is one, the app downloads it, checks its checksum, installs it and restarts. The app contacts GitHub only when you press the button. Updating is blocked while a match is being recorded.
- **Replays no longer miss the action.** Recording started on the loading screen, so replays were cut too early, by up to over two minutes after a long loading. Kills near the end of a window or match could be missing. Pausing the game no longer shifts replays either. Matches recorded with older versions are not corrected.
- This version still has to be installed manually. Later ones can be installed from Settings.

**Installation:** download the `.exe` below and run it. It also updates an existing installation. The installer is not code-signed, so Windows SmartScreen may show a warning. FFmpeg (GPLv3) is included.
