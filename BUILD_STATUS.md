# Build status

Version 1.0.0 is a Windows x64 prerelease. The GitHub Windows workflow runs formatting, Clippy, Rust tests, TypeScript, ESLint, Vitest, and the NSIS production build. The workflow also publishes the installer and checksums for version tags.

## Windows QA

The first published candidate was extracted into a disposable directory and launched on Windows build 26300, x64. The native interface loaded its catalog, searched for Endless Descent, downloaded its real release ZIP, verified SHA-256, extracted the game into the test library, and launched the executable through the library. The game process remained responsive during the five-second observation. A disposable older-version fixture displayed an available update.

The test used the extracted application executable. The interactive NSIS installation and uninstallation flow remains unverified. No unrelated installed applications were changed. The installer was reported as NotSigned by Authenticode.

## Measurements

The published candidate reached a window handle in 1,085 ms on a warm launch. A ten-second idle sample of the launcher and six child processes reported 475,971,584 bytes of summed working set and 191,057,920 bytes of summed private memory. The sampled CPU delta was 0.000 seconds at the available timer resolution. Summed working sets can count shared pages more than once. These measurements describe one machine and one run.

## Follow-up

Desktop QA exposed a catalog refresh failure after GitHub rate limiting. The current source preserves the last successful snapshot on transient failures and labels cached information. The Windows workflow verifies and packages this correction.

The native screenshot in docs/screenshots/overview.png was captured from the Windows application with prerelease visibility enabled. The public website discovers releases through its existing scheduled catalog workflow.
