# Security policy

`mesh-agent-mcp` is read-only by default. It can read mesh topology, packet
metadata, retained routes, and live events from a `meshctld` instance. Optional
write tools require explicit `--allow-write` enablement, input validation, and
rate limiting.

The direct Meshtastic provider is disabled unless `MESHTASTIC_HOST` or
`MESHTASTIC_PORT` is configured. It invokes only bounded, built-in operations
of the official CLI; it does not execute arbitrary shell input. Never point it
at a radio already owned by `meshctld`, because this project does not arbitrate
multiple clients for one radio.

Keep `MESHCTL_TOKEN` out of source files, shell history, shared MCP
configuration, and logs. Run the bridge locally or behind a trusted network
boundary. meshctld remains responsible for its API authentication and radio
ownership; only connect this project to a meshctl instance you trust.

Report security issues privately to the repository maintainer rather than
opening a public issue with credentials or mesh data.
