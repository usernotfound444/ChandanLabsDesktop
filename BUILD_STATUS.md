# Build status

Version 1.0.0 is a Windows x64 prerelease. The [Windows release workflow](https://github.com/usernotfound444/ChandanLabsDesktop/actions/runs/52429980055) passed formatting, Clippy, 12 Rust tests, TypeScript, ESLint, 3 Vitest tests, and the NSIS production build. It published the installer and checksums for the version tag.

## Windows QA

The first published candidate was extracted into a disposable directory and launched on Windows build 26300, x64. The native interface loaded its catalog, searched for Endless Descent, downloaded its real release ZIP, verified SHA-256, extracted the game into the test library, and launched the executable through the library. The game process remained responsive during the five-second observation. A disposable older-version fixture displayed an available update.

The test used the extracted application executable. The interactive NSIS installation and uninstallation flow remains unverified. The game launch wrote a normal Godot log in its existing game data directory. The installer was reported as NotSigned by Authenticode.

## Measurements

The preceding candidate reached a window handle in 1,085 ms on a warm launch. A ten-second idle sample of the launcher and six child processes reported 475,971,584 bytes of summed working set and 191,057,920 bytes of summed private memory. The sampled CPU delta was 0.000 seconds at the available timer resolution. Summed working sets can count shared pages more than once. These measurements describe one machine and one run.

## Follow-up

Desktop QA exposed a catalog refresh failure after GitHub rate limiting. The published correction preserved the catalog timestamp and displayed the cached-information warning during a subsequent native test. The self-update handoff remains untested interactively.

The native screenshot in docs/screenshots/overview.png was captured from the Windows application with prerelease visibility enabled. The existing Chandan Labs catalog workflow successfully discovered version 1.0.0, its installer, and the screenshot. The GitHub Pages address returned HTTP 200.

## Version 1.0.1

The image update bundles verified public artwork and screenshots for the nine existing projects. Image-source selection tests cover all bundled projects, new public screenshot URLs, invalid metadata and artwork labeling. The existing Windows CI builds the updated version. Interactive native validation of the new layout and upgrade remains pending.

## Version 1.0.2

Catalog browsing is separated from per-project live verification. AppPilot and DocForge are bundled with real public screenshots. The current catalog snapshot seeds missing entries in upgraded installations without deleting local records. Windows CI and interactive upgrade verification are pending at the time of this change.
