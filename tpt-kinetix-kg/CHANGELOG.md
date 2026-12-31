# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.1](https://github.com/tpt-solutions/tpt-kinetix/compare/v0.3.0...v0.3.1) - 2026-12-31

### Other

- update Cargo.lock dependencies

## [0.3.0](https://github.com/tpt-solutions/tpt-kinetix/compare/v0.2.1...v0.3.0) - 2026-11-22

### Changed

- Removed the unused `byteorder`, `thiserror` and `nom` dependencies.
- The FFmpeg source cache (`.cache/`) is ignored at any depth. It is no longer tracked.

## [0.2.1](https://github.com/tpt-solutions/tpt-kinetix/compare/v0.2.0...v0.2.1) - 2026-11-20

### Other

- update Cargo.lock dependencies

### Changed

- Version set to 0.2.0 with the rest of the workspace (2026-11-08). No code change in this crate.

## [0.1.3](https://github.com/tpt-solutions/tpt-kinetix/compare/v0.1.2...v0.1.3) - 2026-11-07

### Other

- update Cargo.lock dependencies

## [0.1.2](https://github.com/tpt-solutions/tpt-kinetix/releases/tag/v0.1.2) - 2026-11-04

## [0.1.1](https://github.com/tpt-solutions/tpt-kinetix/releases/tag/v0.1.1) - 2026-10-07

### Added

- *(stream)* RTMP AMF connect/publish + FLV depacketization, MPEG-TS HLS muxing

### Other

- bump all crates to 0.1.1 and fix crates.io publishing
- Tidy repo root: move H.264 oracle sources and tools, drop debug artifacts
- *(deps)* bump tree-sitter from 0.26.13 to 0.27.0
- Fix decoder bitstream-desync and dequant bugs in AV1, H.264, and AAC
- Merge pull request #18 from tpt-solutions/dependabot/cargo/ureq-3.4.0
- *(deps)* bump tree-sitter from 0.24.7 to 0.26.12
- Merge branch 'master' of https://github.com/tpt-solutions/tpt-kinetix
- Merge branch 'master' into release-plz-2026-07-18T10-34-58Z
- release v0.1.0
- rename kinetix-* crates to tpt-kinetix-*, add probe subcommand and CI jobs

## [0.1.0](https://github.com/tpt-solutions/tpt-kinetix/releases/tag/v0.1.0) - 2026-07-19

### Added

- *(stream)* RTMP AMF connect/publish + FLV depacketization, MPEG-TS HLS muxing

### Other

- rename kinetix-* crates to tpt-kinetix-*, add probe subcommand and CI jobs
