# Changelog

## 0.4.0

- Add the read-only `meshctl-tui` terminal monitor for configured radios.
- Bound direct-provider subprocess runtime and output size.
- Reject unsafe Meshtastic sections, destinations, and channel indexes.
- Publish the primary, compatibility, and TUI binaries for every release target.

## 0.3.0

- Rename the project to `mesh-agent-mcp` as the generic multi-provider agent
  toolset.
- Keep the `meshctl-mcp` binary as a compatibility alias.
- Update release artifacts, documentation, and the project website.

## 0.2.1

- Avoid including write arguments or message content in Meshtastic audit logs.
- Clarify direct-provider radio ownership and security boundaries.

## Unreleased

- Added read-only radio, node, packet, route, compatibility, and live-event
  MCP tools.
- Added opt-in, allowlisted `send_text` and `request_node` write tools.
- Added request timeouts, write rate limiting, stderr audit records, API
  compatibility checks, security guidance, cross-platform CI, and tagged
  binary release automation.
## 0.2.0

- Add an opt-in Meshtastic CLI provider with bounded read tools and audited
  write tools.
- Add explicit provider configuration through `MESHTASTIC_HOST` or
  `MESHTASTIC_PORT`.
- Add release artifacts with checksums.
