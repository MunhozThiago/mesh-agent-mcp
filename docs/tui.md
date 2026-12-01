# meshctl-tui

`meshctl-tui` is the read-only terminal monitor shipped with Mesh Agent MCP.
It gives an operator a quick view of the radios configured in `meshctld` while
leaving discovery, writes, and radio ownership in the existing provider boundary.

![meshctl-tui configured radios view](../website/images/meshctl-tui-overview.svg)

*Representative view of the configured-radios screen. The screenshot uses the
same labels and layout as the released TUI; values depend on the connected
meshctld instance.*

## Start it

From a release download or a local build:

```text
meshctl-tui --url http://127.0.0.1:7434
```

For an authenticated meshctld instance, keep the token out of command history:

```powershell
$env:MESHCTL_TOKEN = "..."
meshctl-tui --url http://127.0.0.1:7434
```

The refresh interval can be changed with `--refresh-seconds` or the environment
variable exposed by the binary's help output. The TUI uses the authenticated
`GET /api/v1/radios` endpoint and does not connect directly to a radio.

## Controls

| Key | Action |
| --- | --- |
| `r` | Refresh the radio list immediately |
| `↑` / `↓` | Move the current selection |
| `q` / `Esc` | Quit and restore the terminal |

The selected row is for navigation context only. There are no write controls in
the TUI, and a failed request is shown in the footer rather than treated as a
radio command.

![meshctl-tui request error view](../website/images/meshctl-tui-error.svg)

*Representative error state. This is useful when checking authentication,
connectivity, or whether `meshctld` is listening at the configured URL.*

## When to use it

- Use the TUI for a human-friendly live overview of configured radios.
- Use MCP tools when an agent needs nodes, packets, routes, compatibility
  checks, or bounded event watching.
- Use `meshctl`/`meshctld` itself for provider administration and policy.

The TUI is intentionally read-only and shares the tested meshctl HTTP client
with the MCP binary.

Download the latest platform binary from the
[release page](https://github.com/MunhozThiago/mesh-agent-mcp/releases).
