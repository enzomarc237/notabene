# notabene

Projects drafter + notes hub with AI-integrated planning, built as a native Rust desktop app for macOS.

## What this app includes

- **Offline-first architecture** with local JSON persistence (`directories` crate)
- **Native desktop UI** built with `eframe/egui` (no JS/TS frontend, no Tauri)
- **Markdown notes editor** with live HTML preview
- **AI brainstorming assistant (local heuristic engine)** that:
  - preserves conversation history per project/ungrouped workspace
  - generates markdown project documentation packs:
    - PRD
    - Technical architecture document
    - Design specification
    - Detailed spec
    - Task breakdown
    - Implementation plan
- **Flexible organization model**:
  - group notes/tasks/chat by project
  - or keep content ungrouped
- **Tasks view** with:
  - interactive checkboxes and status dropdowns
  - completion timestamps
  - real-time progress bar
  - activity logging for task/document/project actions
- **Export + sharing**:
  - export selected document to `.md`, `.html`, `.pdf`
  - quick share by copying markdown to clipboard

## Run locally

```bash
cargo run
```

## Test

```bash
cargo test
```

## CI/CD release pipeline

A GitHub Actions workflow is included at:

- `.github/workflows/macos-release.yml`

It triggers on pushes to `main`, builds a **macOS x64** binary, uploads it as an artifact, and creates a **draft release** containing the binary.
