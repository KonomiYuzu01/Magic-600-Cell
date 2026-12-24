---
id: codex-mcp-isolation
type: evidence
status: verified
visibility: public
summary: Signed in with ChatGPT, codex-cli 0.159.0 starts the MCP servers of the plugins installed on the account and connects the hosted ChatGPT connector endpoint in every wrapper call, despite --ignore-user-config. In a local harness, --disable plugins and --disable apps stop both and the review still succeeds. The wrapper passes them, with remote_plugin and skill_mcp_dependency_install, and since codex-cli 0.180.0 also disables the browser, computer-use and hooks features.
related: [development-loop, owner-decisions-2026-09-30]
supersedes: []
claims:
  - {id: harness-results, evidence_kind: fixture, path: work/experiments/codex-mcp-isolation/results/summary.json, sha256: 58057406e7649bc34a4ebd3897f0a32559e2d64e3ce535cd8ce6b30d2ce6e077, checked_at: 2026-10-20}
  - {id: harness-method, evidence_kind: fixture, path: work/experiments/codex-mcp-isolation/README.md, sha256: f7dc1f476fdef6d73ca0cc82674b8d691cbed2c1af05d66059aec14bb8832a09, checked_at: 2026-10-20}
  - {id: wrapper-disables-features, evidence_kind: source, path: tools/agents/codex_review.py, line: 88, sha256: f34a45d4230347d0654a8d19f9964526e4af0b5331965b9dbeb5294f894ed5f9, checked_at: 2026-12-23}
  - {id: tests-require-the-flags, evidence_kind: fixture, path: tests/test_codex_review.py, sha256: 328cbe609e934dee181c6906557a92a60a2ebc0bbe84a0d9a2a10b53ce17ba65, checked_at: 2026-12-23}
---

# Codex MCP isolation

The review wrapper (`tools/agents/codex_review.py`) passes `--ignore-user-config` to every Codex call. The aim was that MCP servers and plugins from the user config never load. In a cloud session on 20 October 2026, each wrapper review call still had a child process: the MCP server of the curated codex-security plugin.

## Why it happens

codex-cli 0.159.0 turns four features on by default: `plugins`, `remote_plugin`, `apps` and `skill_mcp_dependency_install` (see `codex features list`). `--ignore-user-config` skips only `config.toml`.

With a ChatGPT sign-in, Codex first asks the ChatGPT backend which plugins are installed on the account. That includes plugins installed in other Codex clients, such as the Codex app. Codex then:

- downloads their bundles into `CODEX_HOME/plugins/cache/`;
- loads them as enabled, from the account state rather than any config file;
- starts their MCP servers outside the sandbox, also in calls made with `--sandbox read-only`;
- connects the hosted ChatGPT connector endpoint (`/backend-api/ps/mcp`), with the `apps` feature.

The [isolation harness](../../../work/experiments/codex-mcp-isolation/README.md) reproduces both behaviours with the unmodified wrapper, the real Codex binary and a local stand-in for the ChatGPT backend. Its results are in [summary.json](../../../work/experiments/codex-mcp-isolation/results/summary.json):

- `--disable plugins` stops the plugin download and the plugin MCP server.
- `--disable apps` stops the connector endpoint.
- With both disabled, the review still succeeds.
- `--disable remote_plugin` alone does not stop the plugin server.

## What codex-security can do

This comes from a static read of its public bundle (openai/plugins 0722921d, plugin version 0.1.32); nothing was executed.

- **Tools:** it registers 47 tools, 22 of them visible to the model.
- **Rights:** most tools start Python or git with the user's full rights and environment, and write under `CODEX_HOME/state/plugins/codex-security/`.
- **Model spend:** a deep-scan tool starts its own `codex exec` workers. They do not ignore the user config, and they spend the subscription or an API key.
- **Sign-in access:** the server is passed `CODEX_HOME`, so it can read the sign-in file. It also asks for API-key and AWS variables; the wrapper already removes names containing KEY, SECRET or TOKEN.
- **Network:** the server itself uses no network.

Other curated plugins, such as figma, github, gmail and linear, declare remote HTTP MCP servers. When enabled on the account, they would connect from the machine without any local process.

## Wrapper change

Every `codex exec` call of the wrapper (plan, review, implement) passes `--disable` for four features: `plugins`, `apps`, `remote_plugin` and `skill_mcp_dependency_install` (`MCP_ISOLATION` in `tools/agents/codex_review.py`). Since 23 December 2026 it also disables `browser_use`, `browser_use_external`, `in_app_browser`, `computer_use` and `hooks`, which codex-cli 0.180.0 turns on by default and which would act on the desktop, the network or configured commands. The harness never exercised those five; disabling them is a precaution. The tests in `tests/test_codex_review.py` and `tests/test_codex_implement.py` fail if any of the nine flags is missing. `--disable` rejects an unknown feature name, so a renamed feature makes the call fail instead of being skipped silently.

The owner waived the Codex plan check and review for this change on 20 October 2026 (owner exception). A check before each call, that Codex reports these features off and lists no enabled MCP server, was planned but not implemented.

The flags isolate wrapper calls only. Codex sessions started outside the wrapper, such as the Codex app or a plain `codex` command, still load the plugins enabled on the account.

## Rechecking

Run the harness again after any Codex upgrade. A new default or a new MCP source shows up in three ways:

- the stand-in plugin server starts;
- `codex exec` gets a new child process;
- the mock backend receives a new request.

On 26 November 2026 the pin moved to codex-cli 0.171.0, because the server refuses the gpt-6.2 models to 0.159.0 on a ChatGPT sign-in. The harness has not been rerun on 0.171.0, so the result above applies to 0.159.0 only, and a rerun is still owed. Checked on 0.171.0 so far: `codex features list` still names the four features, all on by default, and `--disable` accepts them; during the first wrapper call on Windows, `codex exec` had one child process, `codex-code-mode-host.exe` (Codex's own code-mode host, on stdio), and no MCP server. That names the process but does not show what it can reach. The gpt-6.2 models select Code Mode, and the harness returns a fixed review response, so it never exercises Code Mode: whether operations the model directs through the host stay inside the sandbox is untested on any version.

On 23 December 2026 the pin moved to codex-cli 0.180.0, because gpt-6.3-astra is reported to need 0.177.1 or later. The harness needs Linux and has not been rerun, so the rerun is still owed. Checked on 0.180.0 on Windows: `codex features list` names all nine features as stable and on by default, two wrapper calls on `gpt-6.3-astra` at `xhigh` accepted the nine `--disable` flags and returned valid results, and in a snapshot taken while they ran each `codex exec` had one child process, `codex-code-mode-host.exe`, and no MCP server. The limits of the 0.171.0 check above apply here too.
