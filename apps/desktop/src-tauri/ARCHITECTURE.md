# QuestPilot v3 Backend Architecture

The [workspace architecture baseline](../../../docs/architecture/target-architecture-v3.md) covers the desktop product. This note describes the Rust host and its integration points.

## Dependencies and assembly

```mermaid
flowchart TD
    Tauri["Tauri IPC"] --> Commands["Shared command handlers"]
    Browser["Development HTTP bridge"] --> Commands
    Commands --> App["qp-app services and ports"]
    MCP["qp-mcp"] --> App
    State["AppState"] --> Store["qp-store repositories"]
    Store -.->|"Implement ports"| App
    Store --> SQLite[("SQLite")]
    Store --> Keyring["OS keyring"]
    App --> Domain["qp-domain policies"]
    Store --> Domain
```

The host assembles the concrete repositories in [state.rs](src/state.rs). Commands use the current application services. The browser bridge and Tauri use the same handlers for settings, migration, media and question operations. The registered command list also generates the development bridge enum. Adding a command without a dispatch branch fails a build with `dev-bridge` enabled.

## Runtime invariants

1. **Database lifetime.** Each open database has a pool and a matching set of services. The host rebuilds them together after a database replacement or recovery. A stored `ServicesProvider` resolves the current set on each call. Services already returned to a caller retain their original pool, so long-lived tasks must request a fresh handle before starting new work.
2. **Configuration writes.** Profile updates share a lock across command and provider calls. The settings repository applies a batch in one SQLite transaction. Keyring operations occur outside that transaction and use compensation on failure. A fresh database cannot adopt credentials solely because the OS has a global key. Host unit tests inject an in-memory secret store.
3. **Typed IPC.** Run `pnpm run bindings:check` to regenerate [the TypeScript bindings](../../../packages/bindings/src/index.ts) and check for a diff. Run `pnpm run test:api-contract` to check that exported API functions call the generated commands and that error messages cover the exported codes.
4. **Files and network.** [security.rs](src/security.rs) checks authorized paths and network targets. The collector shares the same public URL policy for navigation and image redirects. [http_client.rs](src/http_client.rs) owns the clients and their timeout and redirect policies. The AI proxy sends authenticated requests only to the configured origin.
5. **Changes and recovery.** Repositories record changes for subscribed tables in the write transaction and publish after commit. [ChangeFeed](src/change_feed.rs) replays a known cursor up to a fixed watermark. An expired cursor or database replacement triggers a full refresh. Event-only listeners also receive a refresh on lag. Deleting questions uses `deleted_at` and preserves revisions.
6. **AI streaming.** The proxy awaits capacity in the development bridge's bounded queue. Closing the receiver or aborting the request drops the upstream response. The browser rejects a malformed or prematurely terminated stream.

## Verification

Run from the repository root with the workspace toolchain and frontend dependencies installed.

```pwsh
pnpm run arch:check
pnpm run arch:check:rust
pnpm run test:arch
cargo test --locked --workspace
cargo test --locked -p questpilot-tauri --features dev-bridge dev_bridge
pnpm run bindings:check
pnpm run test:api-contract
```
