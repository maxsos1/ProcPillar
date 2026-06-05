# Changelog

All notable changes to ProcPillar are documented here.

## [0.1.0] - 2026-06-05

First public release.

- Menu-bar popover that lists running processes, refreshed every two seconds.
- Source attribution: walks each process's ancestry to credit the AI agent, editor or terminal that launched it (Claude Code, Codex, Cursor, VS Code, iTerm, Warp and others), shown with brand icons.
- Tool detection for ~50 dev tools and runtimes (Vite, Next.js, SvelteKit, Django, FastAPI, Rails, Cargo, Go, Spring Boot, Docker Compose, ngrok and more) plus common services (Postgres, Redis, nginx).
- Listening TCP ports per process, with one click to open `localhost`.
- Log capture by restarting a process under a pseudo-terminal; read logs in-app or in Terminal.app.
- Stop and force-stop, with a confirmation guard for system and service processes.
- Optional notifications when a process starts listening on a new port.
- Dev / Apps / All scope filter and search. Localised in 12 languages.

[0.1.0]: https://github.com/maxsos1/ProcPillar/releases/tag/v0.1.0
