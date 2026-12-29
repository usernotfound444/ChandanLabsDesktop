# Architecture

The React interface invokes a narrow set of Tauri commands. Rust owns network requests, file operations, process launches, registry access, and SQLite persistence. The database lives in the application data directory and uses WAL mode and a versioned migration.

Catalog refresh combines the curated schema with public topic discovery. Repository ownership and visibility are checked through GitHub. Release assets are filtered to authorized GitHub download URLs. Cached data remains available offline.

Two asynchronous transfer slots process persistent jobs. Partial files can resume with an ETag and HTTP range support. The downloader checks published size and available SHA-256 values before marking a file complete. Installation requires a separate user action.

ZIP extraction uses a new directory, rejects unsafe paths and links, limits expansion, and checks available space. Windows registry entries require matching product names and publisher metadata. Imported executables require user confirmation.
