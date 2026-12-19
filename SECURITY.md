# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| `0.7.x` (Active RC) | Yes |
| `< 0.7.0` | No |

## Security Architecture Highlights

Aether enforces defense-in-depth across desktop widgets and daemon IPC:

- **Named Pipe IPC (`core_engine::ipc_server`):** Configured with owner-only SDDL (`D:(A;;GA;;;OW)(A;;GA;;;BA)(A;;GA;;;SY)`), `reject_remote_clients(true)`, client PID verification via `GetNamedPipeClientProcessId`, and a `1 MiB` frame size cap.
- **Lua 5.4 Sandbox (`lua_runtime`):** Restricted to `BASE | TABLE | STRING | MATH | UTF8` stdlibs (`io`, `os`, `package`, `debug`, `dofile`, `loadfile`, `require`, and `collectgarbage` removed), default `16 MB` memory cap, and instruction-count abort hooks.
- **Package & Plugin Isolation:** AppContainer SID derivation, JobObject caps, Ed25519 `.cwp` signature verification, BLAKE3 integrity checks, and `NetworkPolicyFirewall` domain/rate limits.
- **Auto-Updater:** Async HTTP transport with timeouts, atomic `.tmp` write + rename, and strict 64-hex-character SHA-256 verification.

See the full documentation in [`docs/Security/SECURITY_ARCHITECTURE.md`](docs/Security/SECURITY_ARCHITECTURE.md), [`docs/Security/THREAT_MODEL.md`](docs/Security/THREAT_MODEL.md), and [`docs/Security/SANDBOX.md`](docs/Security/SANDBOX.md).

## Reporting a Vulnerability

Please **do not** disclose security vulnerabilities in public issues.

1. Report privately via GitHub Security Advisories for this repository.
2. Include a clear description, affected crate/file, reproduction steps, and potential impact.
3. Maintainers will acknowledge the report, reproduce the issue, and coordinate a fix before public disclosure.
