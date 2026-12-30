# Chandan Labs Desktop

Native Windows x64 software and game library by B D Chandan Behera, published by Chandan Labs.

![Chandan Labs Desktop home screen](docs/screenshots/overview.png)

The application uses Tauri 2, Rust, React, TypeScript, Tokio, and SQLite. Public catalog data comes from the [Chandan Labs catalog](https://github.com/usernotfound444/ChandanLabs). Discovery uses the automatically maintained published catalog. Package availability is checked for the selected project before download. GitHub sign-in is unnecessary.

Project previews for the eleven existing products are bundled as public images and work offline. New projects can show their published owner-controlled screenshot when available. Endless Descent currently uses original game artwork; a gameplay screenshot has not been published.

## Build

Install the Windows MSVC C++ build tools and Windows SDK, Rust stable, Node.js 22, and Microsoft Edge WebView2. From PowerShell

~~~powershell
npm ci
npm run tauri -- dev
npm run tauri -- build --target x86_64-pc-windows-msvc
~~~

The NSIS installer is produced under src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis. The Windows workflow collects the named installer and SHA-256 manifest. A version tag triggers publication of a prerelease after the workflow passes.

## Checks

~~~powershell
npm run lint
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
cargo test --manifest-path src-tauri/Cargo.toml
~~~

See [User guide](USER_GUIDE.md), [Architecture](ARCHITECTURE.md), [Security](SECURITY.md), and [Build status](BUILD_STATUS.md).
