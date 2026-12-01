# mesh-agent-mcp website plan

## Goal

Create a small, trustworthy landing page with the same calm, practical tone as
the meshctl site, but focused on a provider-neutral agent toolset rather than a
single radio control panel.

The page should answer three questions quickly:

1. What is this?
2. Is it safe and what can it do?
3. How do I run it with meshctl?

## Positioning

Suggested headline:

> One safe surface for connected meshes

Suggested subtitle:

> Observe radios, nodes, packets, routes, and live events through the Model
> Context Protocol. Optional write actions are explicit, allowlisted, and
> disabled by default.

Avoid suggesting that the project replaces meshctl, connects directly to
radios, or gives an AI unrestricted control of a mesh.

## Page structure

### 1. Hero

- Project name and short description
- GitHub button
- Installation button
- Small status line: read-only by default
- Terminal-style quick start:

```text
mesh-agent-mcp --url http://127.0.0.1:7434
```

### 2. What it does

Use three compact cards:

- Observe — radios, nodes, packets, routes, and status
- Follow — live meshctl events over the WebSocket stream
- Operate carefully — optional text and node-request actions

### 3. How it fits

Show a simple diagram:

```text
AI client / TUI / automation
              |
        mesh-agent-mcp
              |
          meshctld API
              |
       Meshtastic radios
```

Emphasize that the bridge does not open a second radio connection.

### 4. Safety model

This should be a prominent section, not a footnote:

- Read tools are available by default
- Write tools are hidden unless explicitly enabled
- Writes are allowlisted and validated
- Writes are rate-limited
- Write operations produce audit records on stderr
- meshctl authentication still applies
- meshctld's token authentication and endpoint validation remain the server-side boundary

Include a short warning that an MCP server should only be connected to a
meshctl instance the operator trusts.

### 5. Tool table

Group tools by effect rather than alphabetically.

| Group | Tools |
| --- | --- |
| Observe | `list_radios`, `get_radio`, `get_radio_status` |
| Mesh state | `list_nodes`, `list_packets`, `list_routes` |
| Live | `watch_events` |
| Compatibility | `check_compatibility` |
| Optional writes | `send_text`, `request_node` |

Mark optional writes with a visible “disabled by default” label.

### 6. Install and configure

Show platform-neutral installation first:

```text
cargo install --git https://github.com/MunhozThiago/mesh-agent-mcp
```

Then show the MCP client configuration and environment variables:

```text
MESHCTL_URL
MESHCTL_TOKEN
MESHCTL_TIMEOUT_MS
MESHCTL_MCP_ALLOW_WRITE
MESHCTL_MCP_WRITE_MIN_INTERVAL_MS
```

Never put a real token in examples.

### 7. Examples

Use short, concrete examples:

- “Which radios are connected?”
- “Show nodes heard by radio 1 in the last session.”
- “Watch events for five seconds.”
- “Send this text only after I confirm the channel and recipient.”

The final example should demonstrate the confirmation boundary, not make
transmission look automatic.

### 8. Compatibility and trust

- Supported meshctl API: `/api/v1`
- Link to meshctl's external-client documentation
- Link to the security policy
- Link to the changelog and releases
- Explain that `check_compatibility` validates the published OpenAPI contract

### 9. Footer

- GitHub repository
- License
- Releases
- Security reporting
- meshctl project link

## Visual direction

Reuse the meshctl site's restrained technical style:

- Dark-first interface with a light theme if the existing site supports it
- Monospace terminal snippets
- Sparse diagrams and generous whitespace
- Real command output instead of decorative AI imagery
- Accent colors for safe/read-only versus write-enabled states

Do not copy meshctl branding so closely that the project appears to be an
official bundled component. Present it as an independent, provider-neutral
agent toolset that can integrate with meshctl and Meshtastic.

## Implementation options

Preferred first version:

- Static site in a `website/` directory
- Generated from the README where practical
- Hosted on GitHub Pages or the project's preferred static host
- No backend and no token handling in the site

Suggested pages:

- `/` — landing page
- `/install` — installation and client configuration
- `/safety` — permissions, write policy, and threat model
- `/reference` — tool and environment-variable reference

## Delivery phases

### Phase 1 — Content

- Approve positioning and safety language
- Turn README sections into reusable content blocks
- Add screenshots or terminal captures only after the interface stabilizes

### Phase 2 — Static implementation

- Build the landing page
- Add responsive mobile layout
- Add accessible keyboard navigation and reduced-motion support
- Add links to releases and security policy

### Phase 3 — Verification

- Check every command against the current binary
- Test links in CI
- Render desktop, tablet, and mobile screenshots
- Confirm no credentials appear in examples or generated assets

### Phase 4 — Publish

- Add a deployment workflow
- Publish from tagged or protected main-branch builds
- Add the site URL to the repository metadata
- Announce the site only after the safety and compatibility pages are complete
