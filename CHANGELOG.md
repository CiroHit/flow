# Changelog

All notable changes to `pi-flow` are documented in this file using [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] (2026-12-13)

- **Rust Orchestrator & Daemon (`pi-flowd`)**: Single binary replacing Bash v1 scripts (preserved in `legacy/`).
- **Hierarchical TOML Config**: `~/.config/pi-flow/config.toml` + `.pi-flow.toml` with strict `deny_unknown_fields`, `pi-flow init`, `pi-flow config show`, `pi-flow doctor`.
- **Hybrid Execution & Context Diet**: `PiDevAdapter` (NDJSON + isolated `--no-skills --skill`), `NativeOpenAiRunner` (5 safe tools), `GenericCliAdapter` (`opencode`, `codex`, `lens`), `SkillSelector` (1–3 skills), `ContextPacker` (token budget).
- **Harriet & Ecosystem**: `HarrietPolicyGate` (`enforce`/`observe`), native PicoT publisher with SHA-256 verification, `ph`/Sapiens memory integration, `CatoGate`, Git/Deploy pipeline.
- **Daemon & Web UI**: `axum` HTTP/SSE + SQLite WAL `RunStore`, `status`/`attach`/`approve`/`cancel`, lightweight dashboard at `/`, `systemd`/`launchd` service files.
