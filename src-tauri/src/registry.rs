//! Data-driven registries used to make raw processes human-meaningful.
//!
//! Two independent classifiers:
//!   * `match_launcher` — *who* started a process (the "source": Claude Code, an
//!     editor, a terminal …). Used by walking a process' ancestry.
//!   * `match_kind`     — *what* a process is (Vite, Uvicorn, Cargo …) across
//!     many language ecosystems.
//!
//! Everything matches on lowercased strings so callers must lowercase first.

/// A recognised dev/runtime process type.
pub struct Kind {
    pub id: &'static str,
    pub label: &'static str,
    pub eco: &'static str,
}

/// Identify the *source* that launched a process from its own exe/name/cmd.
///
/// Ordered most-specific first: AI agents, then editors/IDEs, then terminals,
/// then multiplexers. Returns `(id, label)`.
pub fn match_launcher(exe: &str, name: &str, cmd: &str) -> Option<(&'static str, &'static str)> {
    // ---- AI coding agents (highest priority — this is the headline feature) ----
    if name == "claude"
        || cmd.contains("claude-code")
        || cmd.contains("anthropic-ai/claude")
        || cmd.contains(".claude/local/")
        || cmd.contains("/.claude/")
    {
        return Some(("claude-code", "Claude Code"));
    }
    if name == "codex" || cmd.contains("codex-cli") || cmd.contains("openai/codex") || cmd.contains("/codex ") {
        return Some(("codex", "Codex"));
    }
    if cmd.contains("aider") {
        return Some(("aider", "Aider"));
    }
    if cmd.contains("opencode") {
        return Some(("opencode", "OpenCode"));
    }
    if cmd.contains("gemini") && cmd.contains("cli") {
        return Some(("gemini-cli", "Gemini CLI"));
    }
    if cmd.contains("cursor-agent") || cmd.contains("cline") {
        return Some(("cline", "Cline / Cursor Agent"));
    }

    // ---- Editors / IDEs ----
    if exe.contains("cursor.app") || name == "cursor" || name.contains("cursor helper") {
        return Some(("cursor", "Cursor"));
    }
    if exe.contains("windsurf") {
        return Some(("windsurf", "Windsurf"));
    }
    if exe.contains("visual studio code")
        || exe.contains("code helper")
        || name.contains("code helper")
        || exe.contains("vscodium")
        || exe.contains("code - insiders")
    {
        return Some(("vscode", "VS Code"));
    }
    if exe.contains("zed.app") || name == "zed" || exe.contains("/zed/") {
        return Some(("zed", "Zed"));
    }
    if exe.contains("jetbrains")
        || exe.contains("intellij")
        || exe.contains("pycharm")
        || exe.contains("webstorm")
        || exe.contains("goland")
        || exe.contains("phpstorm")
        || exe.contains("rubymine")
        || exe.contains("clion")
        || exe.contains("rider")
        || exe.contains("datagrip")
        || exe.contains("fleet")
    {
        return Some(("jetbrains", "JetBrains"));
    }
    if exe.contains("sublime text") {
        return Some(("sublime", "Sublime Text"));
    }
    if exe.contains("nova.app") {
        return Some(("nova", "Nova"));
    }

    // ---- Terminals ----
    if exe.contains("iterm.app") || name == "iterm2" {
        return Some(("iterm", "iTerm"));
    }
    if exe.contains("warp.app") || exe.contains("warppreview.app") {
        return Some(("warp", "Warp"));
    }
    if exe.contains("ghostty") {
        return Some(("ghostty", "Ghostty"));
    }
    if exe.contains("alacritty") {
        return Some(("alacritty", "Alacritty"));
    }
    if exe.contains("wezterm") {
        return Some(("wezterm", "WezTerm"));
    }
    if exe.contains("/kitty") || name == "kitty" {
        return Some(("kitty", "kitty"));
    }
    if exe.contains("hyper.app") {
        return Some(("hyper", "Hyper"));
    }
    if exe.contains("tabby.app") {
        return Some(("tabby", "Tabby"));
    }
    if exe.contains("/terminal.app") || name == "terminal" {
        return Some(("apple-terminal", "Terminal"));
    }

    // ---- Multiplexers ----
    if name == "tmux" || name.starts_with("tmux:") {
        return Some(("tmux", "tmux"));
    }
    if name == "screen" {
        return Some(("screen", "screen"));
    }

    None
}

/// `true` for sources that are AI agents — their *entire* descendant tree is
/// considered interesting (the user wants to see "what did the agent launch").
pub fn is_agent_source(id: &str) -> bool {
    matches!(
        id,
        "claude-code" | "codex" | "aider" | "opencode" | "gemini-cli" | "cline"
    )
}

/// Substring-of-cmd → kind. Specific entries must come before generic ones
/// (e.g. `vite` before bare `node`).
static KINDS: &[(&str, &str, &str, &str)] = &[
    // ---- Node ----
    ("vite", "vite", "Vite", "node"),
    ("next dev", "next", "Next.js", "node"),
    ("next start", "next", "Next.js", "node"),
    ("react-scripts", "cra", "Create React App", "node"),
    ("nuxt", "nuxt", "Nuxt", "node"),
    ("astro", "astro", "Astro", "node"),
    ("remix", "remix", "Remix", "node"),
    ("@sveltejs", "sveltekit", "SvelteKit", "node"),
    ("nest", "nest", "NestJS", "node"),
    ("@angular", "angular", "Angular", "node"),
    ("ng serve", "angular", "Angular", "node"),
    ("vue-cli-service", "vue", "Vue CLI", "node"),
    ("webpack", "webpack", "Webpack", "node"),
    ("nodemon", "nodemon", "Nodemon", "node"),
    ("ts-node", "tsnode", "ts-node", "node"),
    ("tsx ", "tsx", "tsx", "node"),
    ("vitest", "vitest", "Vitest", "node"),
    ("storybook", "storybook", "Storybook", "node"),
    ("electron", "electron", "Electron", "node"),
    // ---- Python ----
    ("uvicorn", "uvicorn", "Uvicorn", "python"),
    ("gunicorn", "gunicorn", "Gunicorn", "python"),
    ("hypercorn", "hypercorn", "Hypercorn", "python"),
    ("manage.py", "django", "Django", "python"),
    ("flask", "flask", "Flask", "python"),
    ("fastapi", "fastapi", "FastAPI", "python"),
    ("streamlit", "streamlit", "Streamlit", "python"),
    ("celery", "celery", "Celery", "python"),
    ("http.server", "pyhttp", "Python HTTP", "python"),
    // ---- Rust ----
    ("cargo run", "cargo", "Cargo", "rust"),
    ("cargo-watch", "cargowatch", "cargo-watch", "rust"),
    ("cargo watch", "cargowatch", "cargo-watch", "rust"),
    ("trunk", "trunk", "Trunk", "rust"),
    ("dioxus", "dioxus", "Dioxus", "rust"),
    // ---- Go ----
    ("go run", "gorun", "Go", "go"),
    ("/air", "air", "Air", "go"),
    // ---- Ruby ----
    ("rails", "rails", "Rails", "ruby"),
    ("puma", "puma", "Puma", "ruby"),
    ("sidekiq", "sidekiq", "Sidekiq", "ruby"),
    // ---- PHP ----
    ("artisan serve", "laravel", "Laravel", "php"),
    ("php -s", "php", "PHP", "php"),
    // ---- JVM ----
    ("spring-boot", "spring", "Spring Boot", "jvm"),
    ("quarkus", "quarkus", "Quarkus", "jvm"),
    ("gradlew", "gradle", "Gradle", "jvm"),
    ("gradle ", "gradle", "Gradle", "jvm"),
    // ---- .NET ----
    ("dotnet watch", "dotnet", ".NET", "dotnet"),
    ("dotnet run", "dotnet", ".NET", "dotnet"),
    // ---- Infra / tunnels ----
    ("docker-compose", "compose", "Docker Compose", "docker"),
    ("docker compose", "compose", "Docker Compose", "docker"),
    ("ngrok", "ngrok", "ngrok", "net"),
    ("cloudflared", "cloudflared", "Cloudflare Tunnel", "net"),
];

/// Classify a process by its command line, falling back to the interpreter
/// basename for bare `node`/`python`/etc.
pub fn match_kind(exe_base: &str, cmd: &str) -> Option<Kind> {
    for (needle, id, label, eco) in KINDS {
        if cmd.contains(needle) {
            return Some(Kind { id, label, eco });
        }
    }
    // Generic interpreter fallbacks.
    let generic: Option<(&str, &str, &str)> = if exe_base.starts_with("python") {
        Some(("python", "Python", "python"))
    } else if exe_base == "node" {
        Some(("node", "Node", "node"))
    } else if exe_base == "deno" {
        Some(("deno", "Deno", "node"))
    } else if exe_base == "bun" {
        Some(("bun", "Bun", "node"))
    } else if exe_base == "ruby" {
        Some(("ruby", "Ruby", "ruby"))
    } else if exe_base == "php" {
        Some(("php", "PHP", "php"))
    } else if exe_base == "java" {
        Some(("java", "Java", "jvm"))
    } else if exe_base == "go" {
        Some(("go", "Go", "go"))
    } else if exe_base == "nginx" {
        Some(("nginx", "nginx", "service"))
    } else if exe_base.starts_with("postgres") {
        Some(("postgres", "Postgres", "service"))
    } else if exe_base == "redis-server" {
        Some(("redis", "Redis", "service"))
    } else if exe_base == "mysqld" {
        Some(("mysql", "MySQL", "service"))
    } else if exe_base == "mariadbd" {
        Some(("mariadb", "MariaDB", "service"))
    } else if exe_base == "mongod" {
        Some(("mongod", "MongoDB", "service"))
    } else if exe_base == "caddy" {
        Some(("caddy", "Caddy", "service"))
    } else if exe_base == "httpd" {
        Some(("apache", "Apache", "service"))
    } else {
        None
    };
    generic.map(|(id, label, eco)| Kind { id, label, eco })
}

/// Whether it is *safe* to kill + re-spawn this process ourselves.
///
/// Excludes OS daemons, XPC services and app extensions — those can only be
/// launched by `launchd`, so killing one (e.g. a VPN's `ServerTunnel`) just
/// takes it down permanently. Also requires a command line to reconstruct.
pub fn is_restartable(exe_lower: &str, user: &str, has_cmd: bool) -> bool {
    if !has_cmd {
        return false;
    }
    if exe_lower.contains(".xpc/") || exe_lower.contains(".appex/") {
        return false;
    }
    if is_system_path(exe_lower) {
        return false;
    }
    let system_user = user == "root" || user.starts_with('_') || user.is_empty();
    !system_user
}

/// Strong "this is OS plumbing" signal based on the executable path.
pub fn is_system_path(exe: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "/system/",
        "/usr/libexec/",
        "/usr/sbin/",
        "/sbin/",
        "/library/apple/",
        "/library/privilegedhelpertools/",
    ];
    PREFIXES.iter().any(|p| exe.starts_with(p))
}
