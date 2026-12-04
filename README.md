# mesh-agent-mcp

`mesh-agent-mcp` is a [Model Context Protocol](https://modelcontextprotocol.io/)
toolset for agents working with connected mesh systems. It exposes explicit
providers for meshctl's HTTP API and, when configured separately, the official
Meshtastic CLI. Writes are default-deny and explicitly allowlisted; providers
never accept arbitrary shell commands.

## Run

Start the provider you want to use, then register this command with an MCP
client. For a meshctl provider:

```text
mesh-agent-mcp --url http://127.0.0.1:7434
```

Example local MCP configuration:

```json
{
  "mcpServers": {
    "meshctl": {
      "command": "mesh-agent-mcp",
      "env": { "MESHCTL_URL": "http://127.0.0.1:7434" }
    }
  }
}
```

If meshctl is protected, provide the token through the environment rather than
putting it in a client configuration file:

```powershell
$env:MESHCTL_TOKEN = "..."
mesh-agent-mcp --url http://127.0.0.1:7434
```

The URL and token can also be set with `MESHCTL_URL` and `MESHCTL_TOKEN`.

### Optional Meshtastic provider

The direct provider is disabled unless a Meshtastic host or serial port is
explicitly configured. Use it only for a device that is not already owned by
`meshctld`; the MCP does not arbitrate two clients connected to the same radio.

```powershell
$env:MESHTASTIC_HOST = "192.168.1.162"
mesh-agent-mcp --url http://127.0.0.1:7434
```

This adds bounded `meshtastic_info`, `meshtastic_nodes`, and
`meshtastic_get` tools. With `--allow-write`, it also adds
`meshtastic_send_text` and `meshtastic_request_telemetry`. The provider invokes
the official `meshtastic` executable with an argument allowlist; it never
accepts arbitrary shell commands.

## Distribution and companion clients

The public landing page is hosted at
<https://munhozthiago.github.io/mesh-agent-mcp/>. Treat this repository as the
default companion toolset for meshctl: install `meshctl`/`meshctld` first, then
register `mesh-agent-mcp` in an MCP-capable client using the configuration above.
The legacy `meshctl-mcp` binary remains available as a compatibility alias.
The repository page, README, releases, and the site should all point to the
same tested release and describe the project as a provider-neutral agent
toolset. meshctl and Meshtastic are supported providers, not the product's
identity.

For `v0.3.0` and later, use the platform binary from
<https://github.com/MunhozThiago/mesh-agent-mcp/releases> and verify it with the
published `SHA256SUMS` file. The tagged release workflow runs the test suite
before building Linux, macOS, and Windows artifacts.

The planned TUI belongs in this repository initially. It can share the API
client, compatibility checks, write policy, and configuration with the MCP
binary while shipping as a separate `meshctl-tui` binary. Splitting it into a
new repository only becomes worthwhile if its release cadence, dependencies,
or maintainership diverge significantly.

The bridge uses a 15-second request timeout by default. Change it with
`--timeout-ms` or `MESHCTL_TIMEOUT_MS`; event watches are always capped at one
minute. Never put `MESHCTL_TOKEN` in a checked-in MCP configuration file.

### Read-only terminal monitor

The release also includes `meshctl-tui`, a small read-only terminal UI for
checking configured radios without granting write access:

```text
meshctl-tui --url http://127.0.0.1:7434
```

Use `r` to refresh, the arrow keys to select a radio, and `q` or `Esc` to quit.
The TUI uses the shared authenticated `/api/v1/radios` client and does not open
a radio connection or expose mutation controls. The MCP initialization response
also reports provider capabilities so clients can distinguish the meshctl
control plane from the optional direct Meshtastic provider.

See the [TUI guide](docs/tui.md) for screenshots, controls, troubleshooting,
and the distinction between the human monitor and the agent-facing MCP tools.

## Tools

The initial surface is intentionally read-only:

- `list_radios`
- `get_radio`
- `get_radio_status`
- `list_channels`
- `list_nodes`
- `list_packets`
- `list_routes`
- `check_compatibility`
- `watch_events`

The bridge returns the daemon's JSON as both MCP structured content and a
human-readable text content block. HTTP errors are returned as tool errors and
include the daemon's status and error body.

`check_compatibility` validates the required paths in the meshctl provider's
published `/api/openapi.json`. `watch_events` authenticates to `/api/v1/events`, collects
events for a bounded interval, and returns them; it never sends a radio or
administration request.

Use `list_channels` before a channel write. The MCP deliberately does not
assume that channel 0 is a test channel: an agent or operator must inspect the
returned names, roles, and indexes and explicitly select the intended channel.

## Write operations

Write tools are hidden and disabled by default. To expose the initial
allowlisted operations, explicitly set `MESHCTL_MCP_ALLOW_WRITE=true` or pass
`--allow-write`:

- `send_text` — requires exactly one channel or node and limits text to 200
  UTF-8 bytes.
- `request_node` — allows only documented request kinds and validates the node
  number.

Writes are rate-limited, logged to stderr as audit records, and still subject
to meshctl authentication and validation. Configuration changes, node
administration, reboot, factory reset, and firmware operations are not exposed.

## Development

```text
cargo fmt --all -- --check
cargo test -p mesh-agent-mcp
cargo clippy -p mesh-agent-mcp --all-targets -- -D warnings
```

The adapter targets meshctl API v1 and is tested against the current API
contract. It has been checked against meshctl `0.16.1`; request-kind aliases
from older meshctl versions are translated to the current snake_case names.
It does not require a meshctl checkout or a direct radio connection.

### Live meshctld smoke test

For a live compatibility check, start `meshctld` on its local default
listener, then point the built bridge at it:

```text
meshctld --data ./data --listen 127.0.0.1:7434
mesh-agent-mcp --url http://127.0.0.1:7434
```

From an MCP client, call `check_compatibility`, `list_radios`, and
`watch_events`. A daemon with no configured radios should return an empty
radio list; this still verifies the real HTTP API, MCP stdio protocol, and
WebSocket event path. Write tools should return a policy error unless the
bridge was explicitly started with `--allow-write`.
