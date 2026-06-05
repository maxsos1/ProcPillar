<div align="center">

<img src="src-tauri/icons/128x128.png" width="96" alt="ProcPillar" />

# ProcPillar

**See every dev process running on your Mac, and the tool that started it, from the menu bar.**

[![Latest release](https://img.shields.io/github/v/release/maxsos1/ProcPillar?sort=semver)](https://github.com/maxsos1/ProcPillar/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/maxsos1/ProcPillar/total)](https://github.com/maxsos1/ProcPillar/releases)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

<img src="docs/screenshot-main.png" width="400" alt="ProcPillar main window" />

</div>

`lsof -i :3000` tells you a PID is sitting on a port. It doesn't tell you that the PID is a Vite server your editor started, or a stray API an AI agent spun up an hour ago and never cleaned up. ProcPillar lives in your menu bar and answers the question you actually have: *what is this, who started it, and how do I stop it?*

It refreshes the process table every couple of seconds, attributes each process to the tool that launched it, shows the ports it's listening on, and lets you stop it, capture its logs, or hand it off to a terminal, without leaving the menu bar.

## What it does

- **Attributes processes to their source.** ProcPillar walks each process's ancestry to find what launched it: an AI coding agent (Claude Code, Codex, Aider, OpenCode, Gemini CLI, Cline / Cursor Agent), an editor (Cursor, VS Code, Zed, JetBrains, Windsurf, Sublime), or a terminal (iTerm, Warp, Ghostty, Alacritty, kitty, WezTerm, tmux). Each source shows up with its real icon, so you can tell at a glance that the thing on `:5173` came from Claude Code and the one on `:8000` came from your terminal.
- **Recognises the tool, not just the binary.** Instead of a wall of `node` and `python`, you get Vite, Next.js, Nuxt, Astro, SvelteKit, Django, FastAPI, Flask, Rails, Cargo, Go, Spring Boot, .NET, Docker Compose, ngrok and ~50 others, plus services like Postgres, Redis and nginx.
- **Shows listening ports.** Every TCP port a process is listening on, with one click to open `http://localhost:<port>`.
- **Captures logs from processes you didn't start.** Pick a running process and ProcPillar restarts it under a pseudo-terminal with its original command, so you get its live output even though it wasn't launched with logging. Read the logs in the popover or send them to Terminal.app.
- **Stops processes.** A graceful stop, or a force kill when something won't go quietly. System and service processes ask for confirmation first.
- **Notifies you about new ports.** Switch it on and ProcPillar pings you whenever something starts listening. Handy for catching the servers an agent or a script opens behind your back.
- **Stays out of the way.** No Dock icon, no window chrome, just a popover that drops down from the menu-bar icon and dismisses when you click away. Localised in 12 languages.

## The new-port notification

When a process starts listening on a port, ProcPillar can post a native notification with the port number and the source that opened it. Click the notification to jump straight to that process in the app.

<div align="center">
<img src="docs/screenshot-notification.png" width="360" alt="New-port notification" />
</div>

## Install

Download the latest `.dmg` from the [Releases](https://github.com/maxsos1/ProcPillar/releases) page, open it and drag **ProcPillar** into your Applications folder. macOS 10.13 or later.

ProcPillar isn't notarised (it's an open-source side project and I don't have a paid Apple Developer account), so Gatekeeper will block it the first time you open it. To get past that, do one of these once:

- **Right-click** the app in Applications, choose **Open**, then **Open** again in the dialog; or
- open **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to the ProcPillar warning; or
- run, from a terminal:
  ```sh
  xattr -dr com.apple.quarantine /Applications/ProcPillar.app
  ```

## Build from source

You'll need [Rust](https://www.rust-lang.org/tools/install), [Node.js](https://nodejs.org/) 18+ and the Xcode Command Line Tools (`xcode-select --install`).

```sh
npm install
npm run tauri dev      # run it locally
npm run tauri build    # build a .app and .dmg into src-tauri/target/release/bundle
```

## How it works

A background thread refreshes the process table ([sysinfo](https://crates.io/crates/sysinfo)) and the list of TCP listeners ([netstat2](https://crates.io/crates/netstat2)) every two seconds and pushes a snapshot to the UI. For each process it walks the parent chain until it hits a known launcher or the enclosing `.app` bundle, and matches the command line against a small registry of dev tools and runtimes. Log capture works by stopping the target and re-spawning it under a [portable-pty](https://crates.io/crates/portable-pty) with the same arguments. That's the only reliable way to read the output of a process you didn't start yourself.

The front end is SvelteKit; the shell is [Tauri](https://tauri.app/) v2. The menu-bar icon is a small caterpillar drawn in code: *Proc* + cater*pillar*, which is where the name comes from.

## Limitations

- **macOS only.** It relies on macOS menu-bar behaviour and a few platform-specific calls.
- **Unsigned builds.** See [Install](#install) for the one-time Gatekeeper step.
- **Capturing logs restarts the process.** It has to stop and re-launch the target to attach to its output, so anything in flight is interrupted. ProcPillar warns you before doing this to a system or service process.

## License

[MIT](LICENSE) © maxsos1. Issues and pull requests are welcome.
