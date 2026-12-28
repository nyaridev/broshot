# ADR-0005: An installer with everything in it, and signed updates

**Status:** Accepted
**Date:** 2026-12-28
**Deciders:** nyaridev

## Decision

- **As PrepKit does it:** an NSIS wizard for one user, without an administrator, and GitHub releases whose list of files is
  signed with the owner's Ed25519 key. The app checks the signature before it offers an update and the installer's hash
  before it runs it.
- **The engine and the model are inside.** Broshot reads without ever downloading anything. That makes each update as
  large as the first install, about 30 MB.
- **They stay out of Git.** `scripts/get-engine.py` gets both at one commit each, and keeps only files with the right
  SHA-256. The builder, GitHub and developers all use it.
- **An update waits** while a screenshot is being saved, one is lost or the editor holds unsaved marks.
- **Both the engine and the model are under the Apache License 2.0.** The installer ships its text and says where each is
  from (`engine/README.txt`). The model's page names the license without a file of its own.

## Consequences

- **There's no key yet, so this build never looks for updates.** Once the owner made one, its public half goes in
  `crates/broshot/src/release.rs` (`AGENTS.md`, Releasing). Losing the key strands every installed copy.
- The installer has no Windows certificate, so SmartScreen may warn.
