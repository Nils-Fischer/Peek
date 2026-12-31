# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [2.1.0] - 2026-10-02

### Added
- `--json` output for the `status` command.
- Support for **TOML** configuration files, next to YAML.

### Fixed
- Paths with spaces failed on Windows (#412).
- A race when two workers renamed the same file.

## [2.0.0] - 2026-06-18

### Changed
- Minimum Python version is now 3.11.
- The `sync` command no longer deletes files unless `--delete` is given:

  ```console
  $ tool sync src/ dest/ --delete
  ```

| Version | Supported |
|---------|-----------|
| 2.x     | yes       |
| 1.x     | security fixes only |

[2.1.0]: https://example.com/compare/v2.0.0...v2.1.0

```diff
-old_flag = true
+new_flag = false
