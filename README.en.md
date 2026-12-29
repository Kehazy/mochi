<p align="center">
  <img src="docs/images/banner.png" alt="MOCHI: a team of AI agents that works on your PC, with your approval." width="100%">
</p>

<p align="center">
  <a href="https://github.com/Kehazy/mochi/releases/latest"><img src="https://img.shields.io/github/v/release/Kehazy/mochi?label=version&color=f4b0b2&labelColor=19171a" alt="Latest version"></a>
  <img src="https://img.shields.io/badge/Windows-11%20x64-8fc7e8?labelColor=19171a" alt="Windows 11 x64">
  <img src="https://img.shields.io/badge/engine-Rust-f39a84?labelColor=19171a" alt="Rust engine">
  <img src="https://img.shields.io/badge/interface-Tauri%202%20%2B%20React-a9d18e?labelColor=19171a" alt="Tauri 2 and React interface">
</p>

<p align="center">
  <a href="https://github.com/Kehazy/mochi/releases/latest"><b>Download for Windows</b></a>
  &nbsp;·&nbsp; <a href="https://mochi-ia.vercel.app/en">Website</a>
  &nbsp;·&nbsp; <a href="#getting-started">Getting started</a>
  &nbsp;·&nbsp; <a href="docs/ARCHITECTURE.md">Architecture (French)</a>
  &nbsp;·&nbsp; <a href="docs/SECURITE.md">Security (French)</a>
</p>

<p align="center"><a href="README.md">Français</a> &nbsp;·&nbsp; <b>English</b></p>

MOCHI is an autonomous AI agent for Windows. It plans, acts with real tools (files, commands, web), corrects its mistakes and reports back. For bigger jobs, it hands the mission to a team of agents that talk to each other directly.

![The Team page and its seven agents](docs/images/team.en.png)

## The team

| | Agent | Role |
| :-: | --- | --- |
| <img src="docs/images/agents/crown.svg" width="56" alt=""> | **Manager** | Puts the team together, distributes the work and concludes the mission |
| <img src="docs/images/agents/glasses.svg" width="56" alt=""> | **Research** | Information research and analysis |
| <img src="docs/images/agents/headset.svg" width="56" alt=""> | **Developer** | Software development |
| <img src="docs/images/agents/beret.svg" width="56" alt=""> | **Designer** | Interfaces and user experience |
| <img src="docs/images/agents/magnifier.svg" width="56" alt=""> | **Tester** | Testing and bug detection |
| <img src="docs/images/agents/tie.svg" width="56" alt=""> | **Analyst** | Result analysis and improvements |
| <img src="docs/images/agents/shield.svg" width="56" alt=""> | **Security** | Security risk review |

You can also create your own agents. Each one can have its own provider, model, tools and permissions. Agents work at the same time when their tasks are independent, and you can follow their messages, dependencies, shared files and token usage.

## You stay in control

![MOCHI asks for approval before running a command](docs/images/approval.en.png)

- **Approval before acting.** By default, MOCHI asks before any sensitive action and shows the exact details: diff, command or request.
- **Told in time.** A Windows notification signals a pending approval or a finished task when MOCHI is in the background.
- **Immediate stop.** The red button stops the task and kills its processes.
- **Protected keys.** They are stored in Windows Credential Manager, never in the code or the database.
- **Everything is logged.** The action log keeps track of what was done.

> [!IMPORTANT]
> Commands you allow keep your Windows permissions: they do not run in a sandbox. They can read and modify files outside the working folder and access the network. Read them before accepting. What an agent reads is sent to the provider you chose; with Ollama, it stays on your machine.

<sub>Screenshots taken during the application's automated test, with AI responses prepared in advance.</sub>

## Install

Download `MOCHI_0.4.0_x64-setup.exe` from the [Releases](https://github.com/Kehazy/mochi/releases/latest) page, then run it. It installs for the current user, without administrator rights.

> [!NOTE]
> The installer is not signed: Windows SmartScreen may show a warning.

Afterwards, MOCHI reports new versions itself and installs them when you ask.

## Getting started

1. Paste an Anthropic, OpenAI, xAI, OpenRouter or Groq key: MOCHI recognizes it and loads its models. For Ollama, which needs no key, open **Settings > AI models**.
2. Choose a working folder below the input box.
3. Describe the result you want. Type `/` for shortcuts. An image can be pasted, dropped or chosen, if the model can read them.

For a team mission, open **Team** and choose a shared folder. A stopped or interrupted mission restarts with **Resume mission**, without redoing what is completed. **Limits** caps the tokens, the duration and the number of simultaneous agents: a mission uses noticeably more than a conversation, because each agent sends its own history.

**Languages:** English and French. MOCHI follows the Windows language; you can change it in **Settings > General**.

**Providers:** Anthropic, OpenAI, xAI, OpenRouter, Groq, and Ollama locally, without a key, with a model that supports tools.

**Mochi Brain:** on Windows, MOCHI runs a model on your PC, with no key and nothing sent, thanks to llama.cpp. The model is separate: open the model list below the message, add its folder, and it loads by itself. The format is described in [Mochi Brain](docs/MOCHI-BRAIN.md) (in French).

**Learning:** MOCHI keeps your corrections, reviews difficult work and studies your documents (PDF, .docx, text). The **Learning** page shows what it suggests: nothing applies before you approve it, and it never touches its own code without asking you.

**Screen control:** turn it on in **Settings > Plugins**. MOCHI looks at a window, clicks and types in it for you, with your approval for each application and each text. **Ctrl+Alt+S** stops everything. It needs a model that reads images.

**MCP servers:** in **Settings > MCP servers**, add a program or an address to give MOCHI new tools. For a team, tick the server in the profile of each agent that should use it. Anything sent requires approval.

## Development

Requirements: Rust, Node.js 22 or later, Visual Studio Build Tools (C++).

```
npm install
npm run tauri dev
```

Checks:

```
cd src-tauri && cargo test       # engine, protocols, tools
cargo test -- --ignored          # real web access
npm test                         # interface state
```

End-to-end tests are described in the [French README](README.md#développer). Build the installer with `npm run release`. With the signing key (`~/.tauri/mochi.key`), `latest.json` is created too: attach **both files** from `release/` to the GitHub release, otherwise installed versions do not see the update.

The website (`site/`) is built with `npm install && npm run build` in that folder.

The code comments and the documents in `docs/` are in French.
