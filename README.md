# Terminalist - Todoist Terminal Client

[![Rust](https://img.shields.io/badge/rust-1.94%2B-orange.svg)](https://www.rust-lang.org)
[![Build Status](https://github.com/romaintb/terminalist/workflows/CI/badge.svg)](https://github.com/romaintb/terminalist/actions)
[![Crates.io](https://img.shields.io/crates/v/terminalist.svg)](https://crates.io/crates/terminalist)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Terminal](https://img.shields.io/badge/terminal-TUI-brightgreen.svg)](https://github.com/romaintb/terminalist)
[![Todoist](https://img.shields.io/badge/Todoist-API-red.svg)](https://developer.todoist.com)

**📖 Documentation:** [Configuration](docs/CONFIGURATION.md) | [Keyboard Shortcuts](docs/KEYBOARD_SHORTCUTS.md) | [Development](docs/DEVELOPMENT.md) | [Architecture](docs/ARCHITECTURE.md)

A terminal application for interacting with Todoist, built in Rust with a modern TUI interface.

<img src="docs/images/screenshot1.png" width="48%" alt="Terminalist Main Interface"> <img src="docs/images/screenshot2.png" width="48%" alt="Terminalist Project View">

## Features

- **Interactive TUI Interface** - Beautiful terminal user interface with ratatui
- **Local Data Caching** - Fast, responsive UI backed by a local SQLite cache that survives restarts
- **Smart Sync** - Automatic sync on startup, on a configurable interval, and manual refresh with 'r'
- **Project Management** - Browse projects with hierarchical display
- **Task Management** - View, navigate, complete, and create tasks
- **Task Search** - Fast database-powered search across all tasks with '/' shortcut
- **Keyboard & Mouse Navigation** - Efficient keyboard operation with mouse support
- **Real-time Updates** - Create, complete, and delete tasks/projects
- **Label Support** - View task labels with colored badges
- **Responsive Layout** - Adapts to terminal size with smart scaling
- **Help System** - Built-in help panel with keyboard shortcuts
- **Configuration File** - Customizable settings via TOML configuration

## Installation

[![Packaging status](https://repology.org/badge/vertical-allrepos/terminalist.svg)](https://repology.org/project/terminalist/versions)

### Option 1: Install from Homebrew (macOS & Linux)

```bash
brew tap romaintb/terminalist
brew install terminalist
```

### Option 2: Install from AUR (Arch Linux)

```bash
yay -S terminalist # Or any other AUR helper (eg: paru)
```

### Option 3: Install from Crates.io

```bash
cargo install terminalist
```

### Option 4: Build from Source

```bash
# Clone the repository
git clone https://github.com/romaintb/terminalist.git; cd terminalist
cargo build --release # Build the project
cargo run --release # Run the application
```

The binary will be available at `target/release/terminalist` after building.

### Help Wanted: Package Maintainers

We support Homebrew for installation! For other distributions (Debian/Ubuntu, Fedora, NixOS, etc.), we're looking for help packaging Terminalist. If you're interested in maintaining a package, please open an issue or submit a PR!

## Setup

### 1. Get your Todoist API Token

1. Go to [Todoist Developer Settings](https://app.todoist.com/app/settings/integrations/developer)
2. Copy your API token

### 2. Set Environment Variable

```bash
export TODOIST_API_TOKEN=your_token_here
```

### 3. (Optional) Generate Configuration File

```bash
# Generate a default config file with all available options
terminalist --generate-config
```

This creates a config file at `~/.config/terminalist/config.toml` with customizable settings.

### 4. Run the Application

```bash
terminalist
```

## Configuration

Terminalist supports customization via TOML configuration files.

```bash
# Generate a default config file with all available options
terminalist --generate-config
```

This creates a config file at `~/.config/terminalist/config.toml`.

📖 **See [Configuration Guide](docs/CONFIGURATION.md) for detailed configuration options.**

## Quick Start Controls

Essential keyboard shortcuts to get started:

| Key | Action |
|-----|--------|
| `Tab` | Switch focus between sidebar and task list |
| `j/k` | Navigate the focused panel |
| `J/K` | Navigate the sidebar without changing focus |
| `Space` | Complete task |
| `a` | Create a task (or a project, when the sidebar is focused) |
| `/` | Search tasks |
| `b` | Toggle sidebar |
| `r` | Sync with Todoist |
| `?` | Show help panel |
| `q` | Quit |

📖 **See [Complete Keyboard Shortcuts](docs/KEYBOARD_SHORTCUTS.md) for all available controls and interface details.**

## How It Works

Terminalist uses a smart sync mechanism:
- **Fast Startup**: Cached data from the last run is shown instantly while the sync runs
- **Startup Sync**: Syncs with Todoist once on startup, in the background
- **Periodic Sync**: Re-syncs every `auto_sync_interval_minutes` (5 by default, `0` disables it)
- **Manual Sync**: Press `r` to force refresh from Todoist
- **Real-time Updates**: Create, modify, and delete tasks/projects immediately

📖 **See [Architecture Guide](docs/ARCHITECTURE.md) for technical details.**

## Contributing

Contributions are welcome! See [Development Guide](docs/DEVELOPMENT.md) for setup instructions and coding standards.

## License

This project is open source. Feel free to modify and use as needed.
