# Build status

Version 1.0.0 is a release candidate. The Windows workflow is the authority for the MSVC production build and automated Rust checks. Clean-machine installation, uninstallation, and native resource benchmarks require a Windows test run.

The local frontend production build and Vitest suite passed. The local host lacks the standard Microsoft C++ build tools. The GNU toolchain attempt failed because the installed MinGW compiler is 32-bit. Review the latest Windows workflow results before distributing an installer.

No installer signature or desktop screenshots have been verified yet.
