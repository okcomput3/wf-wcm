# WCM-TUI - Wayfire Configuration Manager (TUI Edition)

A fully functional terminal-based configuration manager for the [Wayfire](https://wayfire.org/) compositor that reads actual XML plugin metadata and manages your `wayfire.ini` configuration file.

## Features

- **Real Configuration**: Reads/writes your actual `~/.config/wayfire.ini`
- **Plugin Metadata**: Parses Wayfire XML metadata files to show all available plugins and their options
- **Three-Panel UI**: Categories | Plugins | Settings layout
- **Keyboard & Mouse**: Full keyboard navigation with vim-like bindings, plus mouse support
- **Live Preview**: Shows current values from your config with visual indicators
- **Safe Saves**: Creates backup before saving (`wayfire.ini.bak`)
- **Search**: Filter plugins by name

## Screenshot

```
┌─────────────────────────────────────────────────────────────────────────┐
│  🔧   Wayfire Configuration Manager                     📄 wayfire.ini │
├─────────────────────────────────────────────────────────────────────────┤
│ 🔍 Press '/' to search plugins...                                       │
├──────────────────────┬────────────────────────┬─────────────────────────┤
│ Categories           │ Window Management      │ Tile ✓ Enabled          │
│ ▸ ⚙️ Core (3/3)      │ ▸ ● Tile        (4)    │ Category: Window Mgmt   │
│   🪟 Window Mgmt (4/5)│   ○ Simple-Tile (2)    ├─────────────────────────┤
│   ✨ Effects (3/5)    │   ● Grid        (2)    │ Settings (4)            │
│   🖥️ Desktop (2/4)    │   ● Move        (3)    │ outer_gap               │
│   ⌨️ Input (3/3)      │   ● Resize      (1)    │   [████░░░░░░░░░░░] 8   │
└──────────────────────┴────────────────────────┴─────────────────────────┘
│ Tab Panel  ↑↓ Navigate  ←→ Adjust  Enter Toggle  / Search  s Save  q Quit│
└─────────────────────────────────────────────────────────────────────────┘
```

## Building

### Prerequisites

- Rust 1.70+ (install via [rustup](https://rustup.rs/))
- Wayfire with metadata files installed

### Build

```bash
cd wcm-tui
cargo build --release
```

The binary will be at `target/release/wcm-tui`.

### Install (optional)

```bash
cargo install --path .
```

## Usage

```bash
# Default: metadata from /opt/wayfire/share/wayfire/metadata
# Config from ~/.config/wayfire.ini
wcm-tui

# Specify custom metadata path
wcm-tui --metadata-path /usr/share/wayfire/metadata

# Specify custom config file
wcm-tui --config /path/to/custom/wayfire.ini

# Both
wcm-tui -m /usr/share/wayfire/metadata -c ~/my-wayfire.ini
```

### Command Line Options

| Option | Description |
|--------|-------------|
| `-h, --help` | Show help message |
| `-v, --version` | Show version |
| `-m, --metadata-path PATH` | Path to Wayfire XML metadata files |
| `-c, --config PATH` | Path to wayfire.ini config file |

## Keybindings

### Navigation

| Key | Action |
|-----|--------|
| `Tab` / `Shift+Tab` | Switch between panels |
| `↑` / `k` | Move up |
| `↓` / `j` | Move down |
| `←` / `h` | Decrease value (settings panel) |
| `→` / `l` | Increase value (settings panel) |
| `Page Up/Down` | Jump 5 items |
| `Home` / `End` | Jump to first/last |

### Actions

| Key | Action |
|-----|--------|
| `Enter` / `Space` | Toggle plugin on/off or toggle boolean setting |
| `/` | Start search |
| `s` | Save configuration |
| `r` | Reload configuration from disk |
| `?` | Show help |
| `a` | Show about dialog |
| `q` / `Esc` | Quit (prompts to save if modified) |

### Mouse

- **Click**: Select item and focus panel
- **Scroll**: Navigate items in focused panel

## Configuration

WCM-TUI reads Wayfire's plugin metadata from XML files. Common locations:

- `/opt/wayfire/share/wayfire/metadata` (custom builds)
- `/usr/share/wayfire/metadata` (system packages)
- `/usr/local/share/wayfire/metadata` (local installs)

The configuration file is typically at `~/.config/wayfire.ini`.

## How It Works

1. **XML Parsing**: Scans metadata directory for `*.xml` files that define plugins and their options
2. **INI Reading**: Parses your `wayfire.ini` to get current values
3. **Merging**: Combines metadata (what options exist) with config (current values)
4. **Editing**: Changes are held in memory until you save
5. **Saving**: Writes to INI file with backup

## File Structure

```
wcm-tui/
├── Cargo.toml           # Dependencies and metadata
├── src/
│   ├── main.rs          # Entry point, CLI, event loop
│   ├── app.rs           # Application state management
│   ├── config.rs        # INI file reading/writing
│   ├── ui.rs            # TUI rendering
│   └── xml_parser.rs    # Wayfire XML metadata parsing
└── README.md
```

## Dependencies

- [ratatui](https://ratatui.rs/) - TUI framework
- [crossterm](https://github.com/crossterm-rs/crossterm) - Terminal manipulation
- [quick-xml](https://github.com/tafia/quick-xml) - XML parsing
- [configparser](https://github.com/QEDK/configparser-rs) - INI file handling
- [dirs](https://github.com/dirs-dev/dirs-rs) - Platform directories
- [glob](https://github.com/rust-lang/glob) - File pattern matching
- [anyhow](https://github.com/dtolnay/anyhow) - Error handling

## License

MIT

## Contributing

Contributions welcome! This is a community project for Wayfire users who prefer terminal interfaces.

## See Also

- [Wayfire](https://wayfire.org/) - The Wayland compositor
- [WCM](https://github.com/WayfireWM/wcm) - The official GTK configuration manager
