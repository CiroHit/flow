# PROGRESS.md — `pi-flow` v2

## Current State
- **Plan**: `PLAN.md` (Fase 1–5, 17 micro-task: `T1.1` → `T5.2`)
- **Next task**: `T1.1` (Archiviazione v1 in `legacy/` & Scaffold Cargo)
- **Toolchain verificata**: Mac `rustc 1.99.0` / `cargo 1.99.0`; su `platone` Rust non ancora installato (`rustup` da installare o cross-build release).

## Session Log
- **2026-12-13**: Definita architettura `pi-flow` v2 (Rust single binary, CLI + Daemon `axum`/SQLite/SSE, Harriet policy gate, runner ibrido `pi-dev` + `NativeOpenAiRunner` verso `parmenide`, Selective Skills + Context Packer, PicoT/ph-Sapiens/Cato/Deploy). Architettura pubblicata su PicoT (`http://platone:3030/document/261eb791-c6db-4b93-8c8a-5379ba698aba`). Pronto per implementazione da parte di Hydrogen a partire da `T1.1`.
