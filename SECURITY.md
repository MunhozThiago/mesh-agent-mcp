# Security policy

`meshctl-mcp` is intentionally read-only. It can read mesh topology, packet
metadata, retained routes, and live events from a `meshctld` instance. It does
not send messages, change configuration, administer nodes, or connect to a
radio directly.

Keep `MESHCTL_TOKEN` out of source files, shell history, shared MCP
configuration, and logs. Run the bridge locally or behind a trusted network
boundary. Only connect it to a meshctl instance you trust.

Report security issues privately to the repository maintainer rather than
opening a public issue with credentials or mesh data.
