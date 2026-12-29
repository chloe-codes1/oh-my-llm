# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.1.2](https://github.com/chloe-codes1/oh-my-llm/compare/v0.1.1...v0.1.2) - 2026-12-29

### Added

- show the agents and the server on one page with `oml app`, and go to an agent with a click ([#4](https://github.com/chloe-codes1/oh-my-llm/pull/4))

### Fixed

- make `oml doctor` fail when Claude Code or Codex does not start ([#2](https://github.com/chloe-codes1/oh-my-llm/pull/2))

## [0.1.1] - 2026-12-29

### Added

- `oml claude`, `oml codex` and `oml doctor` work without SSH. Leave `ssh` and `[services]` out of the config.

## [0.1.0] - 2026-12-28

### Added

- `oml status`, `watch`, `logs`, `free`, `restart`, `claude`, `codex` and `doctor`.
