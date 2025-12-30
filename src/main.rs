//! Wayfire Configuration Manager - TUI & GUI Edition
//!
//! A terminal and graphical configuration tool for the Wayfire compositor.
//!
//! Run with --gui for graphical interface, or default TUI mode.

#[cfg(feature = "tui")]
mod app;
mod config;
#[cfg(feature = "gui")]
mod gui;
#[cfg(feature = "tui")]
mod ui;
mod xml_parser;

use anyhow::{Context, Result};
use std::env;
use std::path::PathBuf;

#[cfg(feature = "tui")]
use app::{App, Dialog, Focus};
#[cfg(feature = "tui")]
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyModifiers, MouseEventKind,
};
#[cfg(feature = "tui")]
use crossterm::execute;
#[cfg(feature = "tui")]
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
#[cfg(feature = "tui")]
use std::io::{stdout, Write};
#[cfg(feature = "tui")]
use std::time::{Duration, Instant};

const DEFAULT_METADATA_PATH: &str = "/opt/wayfire/share/wayfire/metadata";

// Default window size for TUI
#[cfg(feature = "tui")]
const DEFAULT_COLS: u16 = 120;
#[cfg(feature = "tui")]
const DEFAULT_ROWS: u16 = 35;

/// Request terminal to resize (not all terminals support this)
#[cfg(feature = "tui")]
fn request_terminal_size(cols: u16, rows: u16) {
    print!("\x1b[8;{};{}t", rows, cols);
    let _ = stdout().flush();
}

/// Parsed command line arguments
struct Args {
    metadata_path: PathBuf,
    config_path: Option<PathBuf>,
    #[cfg(feature = "tui")]
    size: Option<(u16, u16)>,
    #[cfg(feature = "gui")]
    gui_mode: bool,
    debug: bool,
}

fn main() -> Result<()> {
    let args_vec: Vec<String> = env::args().collect();
    let args = parse_args(&args_vec)?;

    // Check if metadata directory exists
    if !args.metadata_path.exists() {
        eprintln!("Error: Metadata directory not found: {}", args.metadata_path.display());
        eprintln!("Please specify the correct path with --metadata-path <path>");
        eprintln!();
        eprintln!("Common locations:");
        eprintln!("  /usr/share/wayfire/metadata");
        eprintln!("  /opt/wayfire/share/wayfire/metadata");
        eprintln!("  /usr/local/share/wayfire/metadata");
        std::process::exit(1);
    }

    // Debug mode: print loaded plugins and exit
    if args.debug {
        use crate::config::WayfireConfig;
        
        println!("=== WCM Debug Mode ===\n");
        println!("Metadata path: {}", args.metadata_path.display());
        
        let config = WayfireConfig::load(args.config_path.as_deref())
            .expect("Failed to load config");
        println!("Config path: {}\n", config.path().display());
        
        let core_plugins = config.get_core_plugins();
        println!("Enabled plugins from [core] plugins ({}):", core_plugins.len());
        for (i, p) in core_plugins.iter().enumerate() {
            print!("{:<20}", p);
            if (i + 1) % 4 == 0 { println!(); }
        }
        println!("\n");
        
        // Also show raw value
        if let Some(raw) = config.get_option("core", "plugins") {
            println!("Raw plugins value (first 500 chars):");
            println!("{}", &raw[..raw.len().min(500)]);
        } else {
            println!("WARNING: Could not read [core] plugins option!");
        }
        
        std::process::exit(0);
    }

    #[cfg(feature = "gui")]
    if args.gui_mode {
        return gui::run_gui(args.metadata_path, args.config_path)
            .map_err(|e| anyhow::anyhow!("GUI error: {}", e));
    }

    #[cfg(feature = "tui")]
    {
        run_tui(args)
    }

    #[cfg(not(feature = "tui"))]
    {
        eprintln!("TUI mode not compiled. Use --gui or compile with --features tui");
        std::process::exit(1);
    }
}

#[cfg(feature = "tui")]
fn run_tui(args: Args) -> Result<()> {
    use std::time::Duration;

    // Request terminal resize
    match args.size {
        Some((0, 0)) => {} // --no-resize flag
        Some((cols, rows)) => {
            request_terminal_size(cols, rows);
            std::thread::sleep(Duration::from_millis(50));
        }
        None => {
            request_terminal_size(DEFAULT_COLS, DEFAULT_ROWS);
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    // Setup terminal
    let mut stdout = stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let mut terminal = ratatui::init();

    // Create app
    let mut app = App::new(&args.metadata_path, args.config_path.as_deref())
        .context("Failed to initialize application")?;

    // Main loop
    let tick_rate = Duration::from_millis(50);
    let mut last_tick = Instant::now();

    let result = run_app(&mut terminal, &mut app, tick_rate, &mut last_tick);

    // Restore terminal
    execute!(stdout, LeaveAlternateScreen, DisableMouseCapture)?;
    ratatui::restore();

    if let Err(e) = result {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }

    Ok(())
}

fn parse_args(args: &[String]) -> Result<Args> {
    let mut metadata_path = PathBuf::from(DEFAULT_METADATA_PATH);
    let mut config_path: Option<PathBuf> = None;
    #[cfg(feature = "tui")]
    let mut size: Option<(u16, u16)> = None;
    #[cfg(feature = "gui")]
    let mut gui_mode = false;
    let mut debug = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_help();
                std::process::exit(0);
            }
            "-v" | "--version" => {
                println!("wcm v0.8.0");
                std::process::exit(0);
            }
            "-m" | "--metadata-path" => {
                i += 1;
                if i >= args.len() {
                    anyhow::bail!("--metadata-path requires an argument");
                }
                metadata_path = PathBuf::from(&args[i]);
            }
            "-c" | "--config" => {
                i += 1;
                if i >= args.len() {
                    anyhow::bail!("--config requires an argument");
                }
                config_path = Some(PathBuf::from(&args[i]));
            }
            #[cfg(feature = "tui")]
            "-s" | "--size" => {
                i += 1;
                if i >= args.len() {
                    anyhow::bail!("--size requires an argument (e.g., 120x35)");
                }
                let parts: Vec<&str> = args[i].split('x').collect();
                if parts.len() != 2 {
                    anyhow::bail!("--size format should be WIDTHxHEIGHT (e.g., 120x35)");
                }
                let cols: u16 = parts[0].parse().context("Invalid width")?;
                let rows: u16 = parts[1].parse().context("Invalid height")?;
                size = Some((cols, rows));
            }
            #[cfg(feature = "tui")]
            "--no-resize" => {
                size = Some((0, 0));
            }
            #[cfg(feature = "gui")]
            "-g" | "--gui" => {
                gui_mode = true;
            }
            "-d" | "--debug" => {
                debug = true;
            }
            arg if arg.starts_with('-') => {
                anyhow::bail!("Unknown option: {}", arg);
            }
            _ => {
                config_path = Some(PathBuf::from(&args[i]));
            }
        }
        i += 1;
    }

    Ok(Args {
        metadata_path,
        config_path,
        #[cfg(feature = "tui")]
        size,
        #[cfg(feature = "gui")]
        gui_mode,
        debug,
    })
}

fn print_help() {
    println!("Wayfire Configuration Manager - TUI & GUI Edition");
    println!();
    println!("USAGE:");
    println!("    wcm [OPTIONS] [CONFIG_FILE]");
    println!();
    println!("OPTIONS:");
    println!("    -h, --help              Show this help message");
    println!("    -v, --version           Show version");
    println!("    -m, --metadata-path     Path to Wayfire metadata XML files");
    println!("                            (default: {})", DEFAULT_METADATA_PATH);
    println!("    -c, --config            Path to wayfire.ini config file");
    println!("                            (default: ~/.config/wayfire.ini)");
    println!("    -d, --debug             Print loaded plugins and exit");
    #[cfg(feature = "gui")]
    println!("    -g, --gui               Launch graphical interface");
    #[cfg(feature = "tui")]
    {
        println!("    -s, --size WxH          Set terminal window size (e.g., 120x35)");
        println!("    --no-resize             Don't attempt to resize terminal");
    }
    println!();
    println!("EXAMPLES:");
    println!("    wcm                     # TUI mode");
    println!("    wcm --debug             # Show loaded plugins");
    #[cfg(feature = "gui")]
    println!("    wcm --gui               # GUI mode");
    println!("    wcm --metadata-path /usr/share/wayfire/metadata");
    println!();
    #[cfg(feature = "tui")]
    {
        println!("TUI KEYBINDINGS:");
        println!("    Tab / Shift+Tab    Switch between panels");
        println!("    ↑↓ / j k           Navigate items");
        println!("    ←→ / h l           Adjust numeric values");
        println!("    Enter / Space      Toggle plugin/setting");
        println!("    /                  Search plugins");
        println!("    s                  Save configuration");
        println!("    r                  Reload configuration");
        println!("    ?                  Show help");
        println!("    q / Esc            Quit");
    }
}

#[cfg(feature = "tui")]
fn run_app(
    terminal: &mut ratatui::Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
    tick_rate: Duration,
    last_tick: &mut Instant,
) -> Result<()> {
    loop {
        terminal.draw(|frame| ui::render(frame, app))?;

        let timeout = tick_rate.saturating_sub(last_tick.elapsed());

        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key) => {
                    if !handle_key_event(app, key)? {
                        return Ok(());
                    }
                }
                Event::Mouse(mouse) => {
                    handle_mouse_event(app, mouse);
                }
                _ => {}
            }
        }

        if last_tick.elapsed() >= tick_rate {
            app.on_tick();
            *last_tick = Instant::now();
        }
    }
}

/// Returns false if the app should exit
#[cfg(feature = "tui")]
fn handle_key_event(app: &mut App, key: event::KeyEvent) -> Result<bool> {
    // Handle dialogs first
    match &app.dialog {
        Dialog::SaveConfirm => {
            match key.code {
                KeyCode::Char('s') => {
                    app.save_config()?;
                    app.dialog = Dialog::None;
                }
                KeyCode::Char('d') => {
                    return Ok(false);
                }
                KeyCode::Char('c') | KeyCode::Esc => {
                    app.dialog = Dialog::None;
                }
                _ => {}
            }
            return Ok(true);
        }
        Dialog::Error(_) | Dialog::About | Dialog::Help => {
            app.dialog = Dialog::None;
            return Ok(true);
        }
        Dialog::TextEdit(_, _) => {
            match key.code {
                KeyCode::Esc => {
                    app.dialog = Dialog::None;
                }
                KeyCode::Enter => {
                    app.dialog = Dialog::None;
                }
                _ => {}
            }
            return Ok(true);
        }
        Dialog::None => {}
    }

    // Handle search mode
    if app.searching {
        match key.code {
            KeyCode::Esc => {
                app.searching = false;
                app.search_query.clear();
            }
            KeyCode::Enter => {
                app.searching = false;
            }
            KeyCode::Backspace => {
                app.search_query.pop();
            }
            KeyCode::Char(c) => {
                app.search_query.push(c);
            }
            _ => {}
        }
        return Ok(true);
    }

    // Normal mode
    match key.code {
        KeyCode::Char('q') | KeyCode::Esc => {
            if app.has_unsaved_changes() {
                app.dialog = Dialog::SaveConfirm;
            } else {
                return Ok(false);
            }
        }
        KeyCode::Char('?') => {
            app.dialog = Dialog::Help;
        }
        KeyCode::Char('a') => {
            app.dialog = Dialog::About;
        }
        KeyCode::Char('/') => {
            app.searching = true;
            app.search_query.clear();
        }
        KeyCode::Char('s') => {
            if let Err(e) = app.save_config() {
                app.dialog = Dialog::Error(format!("Failed to save: {}", e));
            }
        }
        KeyCode::Char('r') => {
            if let Err(e) = app.reload_config() {
                app.dialog = Dialog::Error(format!("Failed to reload: {}", e));
            }
        }
        KeyCode::Tab => {
            if key.modifiers.contains(KeyModifiers::SHIFT) {
                app.prev_focus();
            } else {
                app.next_focus();
            }
        }
        KeyCode::BackTab => {
            app.prev_focus();
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.select_prev();
        }
        KeyCode::Down | KeyCode::Char('j') => {
            app.select_next();
        }
        KeyCode::Left | KeyCode::Char('h') => {
            if app.focus == Focus::Settings {
                app.adjust_current_setting(-1);
            }
        }
        KeyCode::Right | KeyCode::Char('l') => {
            if app.focus == Focus::Settings {
                app.adjust_current_setting(1);
            }
        }
        KeyCode::Enter | KeyCode::Char(' ') => {
            match app.focus {
                Focus::Plugins => {
                    app.toggle_current_plugin();
                }
                Focus::Settings => {
                    app.toggle_current_setting();
                }
                _ => {}
            }
        }
        KeyCode::PageUp => {
            for _ in 0..5 {
                app.select_prev();
            }
        }
        KeyCode::PageDown => {
            for _ in 0..5 {
                app.select_next();
            }
        }
        KeyCode::Home => {
            match app.focus {
                Focus::Categories => {
                    if !app.categories.is_empty() {
                        app.selected_category = 0;
                        app.selected_plugin = 0;
                        app.selected_setting = 0;
                        app.plugin_list_state.select(Some(0));
                        app.setting_list_state.select(Some(0));
                    }
                }
                Focus::Plugins => {
                    app.selected_plugin = 0;
                    app.selected_setting = 0;
                    app.plugin_list_state.select(Some(0));
                    app.setting_list_state.select(Some(0));
                }
                Focus::Settings => {
                    app.selected_setting = 0;
                    app.setting_list_state.select(Some(0));
                }
                _ => {}
            }
        }
        KeyCode::End => {
            match app.focus {
                Focus::Categories => {
                    let len = app.categories.len();
                    if len > 0 {
                        app.selected_category = len - 1;
                        app.selected_plugin = 0;
                        app.selected_setting = 0;
                        app.plugin_list_state.select(Some(0));
                        app.setting_list_state.select(Some(0));
                    }
                }
                Focus::Plugins => {
                    let len = app.current_plugins().len();
                    if len > 0 {
                        app.selected_plugin = len - 1;
                        app.selected_setting = 0;
                        app.plugin_list_state.select(Some(len - 1));
                        app.setting_list_state.select(Some(0));
                    }
                }
                Focus::Settings => {
                    if let Some(settings) = app.current_settings() {
                        let len = settings.len();
                        if len > 0 {
                            app.selected_setting = len - 1;
                            app.setting_list_state.select(Some(len - 1));
                        }
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }

    Ok(true)
}

#[cfg(feature = "tui")]
fn handle_mouse_event(app: &mut App, mouse: event::MouseEvent) {
    app.mouse_x = mouse.column;
    app.mouse_y = mouse.row;

    match mouse.kind {
        MouseEventKind::Down(_) => {
            if mouse.column < 26 {
                app.focus = Focus::Categories;
                if mouse.row >= 5 {
                    let idx = (mouse.row - 5) as usize;
                    if idx < app.categories.len() {
                        app.selected_category = idx;
                        app.selected_plugin = 0;
                        app.selected_setting = 0;
                        app.plugin_list_state.select(Some(0));
                        app.setting_list_state.select(Some(0));
                    }
                }
            } else if mouse.column < 58 {
                app.focus = Focus::Plugins;
                if mouse.row >= 5 {
                    let idx = (mouse.row - 5) as usize;
                    let plugins_len = app.current_plugins().len();
                    if idx < plugins_len {
                        app.selected_plugin = idx;
                        app.selected_setting = 0;
                        app.plugin_list_state.select(Some(idx));
                        app.setting_list_state.select(Some(0));
                    }
                }
            } else {
                app.focus = Focus::Settings;
                if mouse.row >= 10 {
                    let idx = ((mouse.row - 10) / 2) as usize;
                    if let Some(settings) = app.current_settings() {
                        if idx < settings.len() {
                            app.selected_setting = idx;
                            app.setting_list_state.select(Some(idx));
                        }
                    }
                }
            }
        }
        MouseEventKind::ScrollUp => {
            app.select_prev();
        }
        MouseEventKind::ScrollDown => {
            app.select_next();
        }
        _ => {}
    }
}
