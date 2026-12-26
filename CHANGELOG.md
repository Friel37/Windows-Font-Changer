# Changelog

All notable changes to Windows Font Changer are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.1.0] - 2026-12-26

### Added

- **Get Google Fonts** in every font picker, with a searchable catalog, style selection, download progress, and installed family/style indicators.
- Per-account Google Fonts installation, so downloaded fonts need no administrator access and appear in the font picker alongside installed fonts.
- Local catalog caching and a **Refresh** action, so the catalog can still be browsed offline after it has been loaded once.
- Documentation for Google Fonts support, cache location, and per-user install paths in the README.

## [1.0.0] - 2026-12-26

### Added

- Initial release: native Rust app for changing Windows element and System UI fonts, with previews, staged edits, System UI elevation, backup and restore, snapshots, and light/dark themes.
