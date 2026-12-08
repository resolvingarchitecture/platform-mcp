# platform-mcp (installed as `vitruvai-mcp`)

One MCP connector for the whole product line. It serves the platform's tools, Meridian's and Rickover's from a single
binary, built per operating system and CPU.

| Tools         | From                                                        | Examples                                                   |
|---------------|-------------------------------------------------------------|------------------------------------------------------------|
| `platform_*`  | this repo, calling the platform API                         | `platform_contexts` (list, select, create, rename), `platform_account` |
| `meridian_*`  | the `meridian-mcp` library                                  | `meridian_next`, `meridian_submit`, `meridian_evaluate`    |
| `rickover_*`  | the `rickover-mcp` library                                  | `rickover_alerts`, `rickover_oncall`, `rickover_qualification` |

The user chooses a context for a working folder with `platform_contexts`; it is remembered per folder, and the Meridian
tools use it. Meridian's own `meridian_contexts` is not offered here.

## Use

```bash
vitruvai-mcp install            # add it to Claude Code, Claude Desktop, Cursor and VS Code
vitruvai-mcp install --remove
vitruvai-mcp serve              # the default
```

| Variable            | Meaning                                                              |
|---------------------|----------------------------------------------------------------------|
| `PLATFORM_API_KEY`  | the user's API key; else `MERIDIAN_API_KEY`, else the file `~/.config/meridian/api-key` (`MERIDIAN_API_KEY_FILE`), else the one saved by `meridian_setup` |
| `PLATFORM_API_URL`  | default `https://resolvingarchitecture.io/apps/platform/api`         |
| `RICKOVER_API_URL`  | default `https://resolvingarchitecture.io/apps/rickover/api`         |
| `MERIDIAN_API_URL`  | default `https://resolvingarchitecture.io/apps/meridian/api`         |

## Build

The app libraries are path dependencies (`../../meridian/meridian-mcp`, `../../rickover/rickover-mcp`), so build from a
workspace where those folders sit beside this one. Each app owns its tools; adding an app is one library and one line in
`src/host.rs`.

```bash
cargo test
./package.sh   # a release archive for this machine in dist/
```

## Not yet

- Creating a context here makes only the platform context. Meridian's encrypted model, which needs the Architecture
  Passphrase, is created the first time Meridian's tools are used for it.
- Windows and macOS packages (`meridian-mcp`'s release workflow builds them on real runners).
