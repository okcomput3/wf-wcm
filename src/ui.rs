//! TUI rendering for WCM-TUI
//! 
//! Renders the three-panel layout: Categories | Plugins | Settings

use crate::app::{App, Dialog, Focus, SettingState};
use crate::config::format_value_for_display;
use crate::xml_parser::OptionType;
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Clear, Wrap},
    Frame,
};

// Color scheme
const BG_DARK: Color = Color::Rgb(40, 44, 52);
const BG_DARKER: Color = Color::Rgb(33, 37, 43);
const BG_LIGHTER: Color = Color::Rgb(55, 60, 70);
const ACCENT: Color = Color::Rgb(97, 175, 239);
const ACCENT_DIM: Color = Color::Rgb(60, 120, 180);
const TEXT_PRIMARY: Color = Color::Rgb(220, 223, 228);
const TEXT_SECONDARY: Color = Color::Rgb(150, 154, 160);
const SUCCESS: Color = Color::Rgb(152, 195, 121);
const WARNING: Color = Color::Rgb(229, 192, 123);
const DANGER: Color = Color::Rgb(224, 108, 117);

/// Main UI render function
pub fn render(frame: &mut Frame, app: &mut App) {
    let size = frame.area();

    // Main background
    let bg_block = Block::default().style(Style::default().bg(BG_DARK));
    frame.render_widget(bg_block, size);

    let main_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),  // Header
            Constraint::Length(1),  // Search bar
            Constraint::Min(0),     // Content
            Constraint::Length(2),  // Footer
        ])
        .split(size);

    render_header(frame, main_layout[0], app);
    render_search_bar(frame, main_layout[1], app);
    render_content(frame, main_layout[2], app);
    render_footer(frame, main_layout[3], app);

    // Render dialogs on top
    match &app.dialog {
        Dialog::About => render_about_dialog(frame),
        Dialog::Help => render_help_dialog(frame),
        Dialog::SaveConfirm => render_save_confirm_dialog(frame),
        Dialog::Error(msg) => render_error_dialog(frame, msg),
        Dialog::TextEdit(name, value) => render_text_edit_dialog(frame, name, value),
        Dialog::None => {}
    }
}

fn render_header(frame: &mut Frame, area: Rect, app: &App) {
    let header_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(25),
        ])
        .split(area);

    // Logo
    let logo = Paragraph::new("🔧")
        .style(Style::default().fg(ACCENT))
        .alignment(Alignment::Center)
        .block(Block::default().style(Style::default().bg(BG_DARKER)));
    frame.render_widget(logo, header_chunks[0]);

    // Title with animation
    let title_colors = [ACCENT, Color::Rgb(120, 190, 255), ACCENT_DIM];
    let color_idx = (app.tick / 20) as usize % title_colors.len();
    
    let modified_indicator = if app.has_unsaved_changes() {
        Span::styled(" [modified]", Style::default().fg(WARNING))
    } else {
        Span::raw("")
    };
    
    let title = Paragraph::new(Line::from(vec![
        Span::styled("Wayfire ", Style::default().fg(title_colors[color_idx]).add_modifier(Modifier::BOLD)),
        Span::styled("Configuration Manager", Style::default().fg(TEXT_PRIMARY)),
        modified_indicator,
    ]))
    .alignment(Alignment::Center)
    .block(Block::default().style(Style::default().bg(BG_DARKER)));
    frame.render_widget(title, header_chunks[1]);

    // Config path
    let config_path = app.config.path().file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "wayfire.ini".to_string());
    let version = Paragraph::new(Span::styled(
        format!("📄 {}", config_path),
        Style::default().fg(TEXT_SECONDARY)
    ))
    .alignment(Alignment::Center)
    .block(Block::default().style(Style::default().bg(BG_DARKER)));
    frame.render_widget(version, header_chunks[2]);
}

fn render_search_bar(frame: &mut Frame, area: Rect, app: &App) {
    let search_style = if app.searching {
        Style::default().fg(ACCENT).bg(BG_LIGHTER)
    } else {
        Style::default().fg(TEXT_SECONDARY).bg(BG_DARKER)
    };

    let search_text = if app.searching {
        format!("🔍 Search: {}█", app.search_query)
    } else if app.search_query.is_empty() {
        "🔍 Press '/' to search plugins...".to_string()
    } else {
        format!("🔍 Search: {}", app.search_query)
    };

    // Show status message if present
    let display_text = if let Some((msg, _)) = &app.status_message {
        format!("✓ {}", msg)
    } else {
        search_text
    };

    let style = if app.status_message.is_some() {
        Style::default().fg(SUCCESS).bg(BG_DARKER)
    } else {
        search_style
    };

    let search = Paragraph::new(display_text).style(style);
    frame.render_widget(search, area);
}

fn render_content(frame: &mut Frame, area: Rect, app: &mut App) {
    let content_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(26),  // Categories
            Constraint::Length(32),  // Plugins
            Constraint::Min(0),      // Settings
        ])
        .split(area);

    render_categories(frame, content_layout[0], app);
    render_plugins(frame, content_layout[1], app);
    render_settings(frame, content_layout[2], app);
}

fn render_categories(frame: &mut Frame, area: Rect, app: &App) {
    let is_focused = app.focus == Focus::Categories;
    let border_color = if is_focused { ACCENT } else { BG_LIGHTER };

    let items: Vec<ListItem> = app.categories.iter().enumerate().map(|(i, cat)| {
        let style = if i == app.selected_category {
            Style::default().fg(ACCENT).bg(BG_LIGHTER).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(TEXT_PRIMARY)
        };
        
        let plugin_count = cat.plugins.len();
        let enabled_count = cat.plugins.iter().filter(|p| p.enabled).count();
        
        ListItem::new(Line::from(vec![
            Span::raw("  "),
            Span::raw(&cat.icon),
            Span::raw(" "),
            Span::styled(&cat.name, style),
            Span::styled(
                format!(" ({}/{})", enabled_count, plugin_count),
                Style::default().fg(TEXT_SECONDARY)
            ),
        ]))
    }).collect();

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(border_color))
                .title(Span::styled(" Categories ", Style::default().fg(TEXT_PRIMARY).add_modifier(Modifier::BOLD)))
                .style(Style::default().bg(BG_DARKER))
        )
        .highlight_style(Style::default().bg(BG_LIGHTER))
        .highlight_symbol("▸ ");

    frame.render_widget(list, area);
}

fn render_plugins(frame: &mut Frame, area: Rect, app: &mut App) {
    let is_focused = app.focus == Focus::Plugins;
    let border_color = if is_focused { ACCENT } else { BG_LIGHTER };

    let plugins = app.current_plugins();
    
    let items: Vec<ListItem> = plugins.iter().enumerate().map(|(i, plugin)| {
        let is_locked = plugin.meta.name == "core" || plugin.meta.name == "input";
        
        let enabled_indicator = if is_locked {
            Span::styled("🔒 ", Style::default().fg(ACCENT))  // Lock for core/input
        } else if plugin.enabled {
            Span::styled("● ", Style::default().fg(SUCCESS))
        } else {
            Span::styled("○ ", Style::default().fg(TEXT_SECONDARY))
        };

        let name_style = if i == app.selected_plugin {
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
        } else if plugin.enabled {
            Style::default().fg(TEXT_PRIMARY)
        } else {
            Style::default().fg(TEXT_SECONDARY)
        };

        let settings_count = plugin.settings.len();
        let modified_count = plugin.settings.iter().filter(|s| s.modified).count();
        
        let mut spans = vec![
            Span::raw(" "),
            enabled_indicator,
            Span::styled(plugin.meta.name.clone(), name_style),
        ];
        
        if modified_count > 0 {
            spans.push(Span::styled(" *", Style::default().fg(WARNING)));
        }
        
        spans.push(Span::styled(
            format!(" ({})", settings_count),
            Style::default().fg(TEXT_SECONDARY)
        ));

        ListItem::new(Line::from(spans))
    }).collect();

    let category_name = app.categories
        .get(app.selected_category)
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "Plugins".to_string());
    
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(border_color))
                .title(Span::styled(
                    format!(" {} ", category_name),
                    Style::default().fg(TEXT_PRIMARY).add_modifier(Modifier::BOLD)
                ))
                .style(Style::default().bg(BG_DARKER))
        )
        .highlight_style(Style::default().bg(BG_LIGHTER))
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(list, area, &mut app.plugin_list_state);
}

fn render_settings(frame: &mut Frame, area: Rect, app: &mut App) {
    let is_focused = app.focus == Focus::Settings;
    let border_color = if is_focused { ACCENT } else { BG_LIGHTER };

    let settings_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),  // Plugin info
            Constraint::Min(0),     // Settings list
        ])
        .split(area);

    // Clone plugin data to avoid borrow conflicts
    let plugin_data: Option<(String, String, bool, Vec<SettingState>)> = app.current_plugin().map(|p| {
        (p.meta.name.clone(), p.meta.category.clone(), p.enabled, p.settings.clone())
    });
    let selected_setting = app.selected_setting;

    // Get plugin info
    if let Some((name, category, enabled, settings)) = plugin_data {
        let is_locked = name == "core" || name == "input";
        
        let status = if is_locked {
            Span::styled(" 🔒 Always On ", Style::default().fg(BG_DARK).bg(ACCENT))
        } else if enabled {
            Span::styled(" ✓ Enabled ", Style::default().fg(BG_DARK).bg(SUCCESS))
        } else {
            Span::styled(" ✗ Disabled ", Style::default().fg(BG_DARK).bg(DANGER))
        };

        let info = Paragraph::new(vec![
            Line::from(vec![
                Span::styled(&name, Style::default().fg(TEXT_PRIMARY).add_modifier(Modifier::BOLD)),
                Span::raw(" "),
                status,
            ]),
            Line::from(""),
            Line::from(Span::styled(
                format!("Category: {}", category),
                Style::default().fg(TEXT_SECONDARY)
            )),
        ])
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(border_color))
                .style(Style::default().bg(BG_DARKER))
        );
        frame.render_widget(info, settings_layout[0]);

        // Settings list
        let mut settings_items: Vec<ListItem> = Vec::new();
        
        for (i, setting) in settings.iter().enumerate() {
            let is_selected = i == selected_setting && is_focused;
            let name_style = if is_selected {
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(TEXT_PRIMARY)
            };

            let value_span = render_setting_value(setting, is_selected);
            
            let mut name_spans = vec![
                Span::raw(" "),
                Span::styled(&setting.meta.name, name_style),
            ];
            
            if setting.modified {
                name_spans.push(Span::styled(" *", Style::default().fg(WARNING)));
            }
            
            settings_items.push(ListItem::new(vec![
                Line::from(name_spans),
                Line::from(vec![
                    Span::raw("   "),
                    value_span,
                ]),
            ]));
        }

        let settings_list = List::new(settings_items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(border_color))
                    .title(Span::styled(
                        format!(" Settings ({}) ", settings.len()),
                        Style::default().fg(TEXT_PRIMARY).add_modifier(Modifier::BOLD)
                    ))
                    .style(Style::default().bg(BG_DARKER))
            )
            .highlight_style(Style::default().bg(BG_LIGHTER));

        frame.render_stateful_widget(settings_list, settings_layout[1], &mut app.setting_list_state);
    } else {
        let empty = Paragraph::new("No plugin selected")
            .style(Style::default().fg(TEXT_SECONDARY))
            .alignment(Alignment::Center)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(border_color))
                    .style(Style::default().bg(BG_DARKER))
            );
        frame.render_widget(empty, area);
    }
}

fn render_setting_value(setting: &SettingState, is_selected: bool) -> Span<'static> {
    let value = &setting.current_value;
    let display = format_value_for_display(value, &setting.meta.option_type);
    
    match &setting.meta.option_type {
        OptionType::Bool => {
            if crate::config::parse_bool(value) {
                Span::styled("◉ ON ", Style::default().fg(SUCCESS))
            } else {
                Span::styled("○ OFF", Style::default().fg(TEXT_SECONDARY))
            }
        }
        OptionType::Int | OptionType::Double => {
            let current: f64 = value.parse().unwrap_or(0.0);
            let min = setting.meta.min.unwrap_or(0.0);
            let max = setting.meta.max.unwrap_or(100.0);
            
            if max > min {
                let percentage = ((current - min) / (max - min)).clamp(0.0, 1.0);
                let bar_width = 15;
                let filled = (percentage * bar_width as f64) as usize;
                let empty = bar_width - filled;
                
                let bar = format!(
                    "[{}{}] {}",
                    "█".repeat(filled),
                    "░".repeat(empty),
                    display
                );
                
                let color = if is_selected { ACCENT } else { TEXT_PRIMARY };
                Span::styled(bar, Style::default().fg(color))
            } else {
                Span::styled(display, Style::default().fg(TEXT_PRIMARY))
            }
        }
        OptionType::Key | OptionType::Button | OptionType::Activator | OptionType::Gesture => {
            Span::styled(format!("⌨ {}", display), Style::default().fg(WARNING))
        }
        OptionType::Color => {
            Span::styled(format!("■ {}", display), Style::default().fg(ACCENT))
        }
        OptionType::String | OptionType::Dynamic | OptionType::Output => {
            let truncated = if display.len() > 30 {
                format!("\"{}...\"", &display[..27])
            } else {
                format!("\"{}\"", display)
            };
            Span::styled(truncated, Style::default().fg(TEXT_SECONDARY))
        }
        OptionType::Unknown(_) => {
            Span::styled(display, Style::default().fg(TEXT_SECONDARY))
        }
    }
}

fn render_footer(frame: &mut Frame, area: Rect, app: &App) {
    let hints = if app.searching {
        vec![
            ("Enter", "Confirm"),
            ("Esc", "Cancel"),
        ]
    } else {
        vec![
            ("Tab", "Panel"),
            ("↑↓", "Navigate"),
            ("←→", "Adjust"),
            ("Enter", "Toggle"),
            ("/", "Search"),
            ("s", "Save"),
            ("?", "Help"),
            ("q", "Quit"),
        ]
    };

    let hint_spans: Vec<Span> = hints.iter().flat_map(|(key, action)| {
        vec![
            Span::styled(format!(" {} ", key), Style::default().fg(BG_DARK).bg(ACCENT)),
            Span::styled(format!(" {} ", action), Style::default().fg(TEXT_SECONDARY)),
            Span::raw(" "),
        ]
    }).collect();

    let footer = Paragraph::new(Line::from(hint_spans))
        .style(Style::default().bg(BG_DARKER))
        .alignment(Alignment::Center);
    frame.render_widget(footer, area);
}

fn render_about_dialog(frame: &mut Frame) {
    let area = centered_rect(50, 14, frame.area());
    frame.render_widget(Clear, area);

    let about_text = vec![
        Line::from(""),
        Line::from(Span::styled("Wayfire Configuration Manager", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))),
        Line::from(""),
        Line::from(Span::styled("TUI Edition v0.8.0", Style::default().fg(TEXT_SECONDARY))),
        Line::from(""),
        Line::from(Span::styled("A terminal-based configuration tool", Style::default().fg(TEXT_SECONDARY))),
        Line::from(Span::styled("for the Wayfire compositor", Style::default().fg(TEXT_SECONDARY))),
        Line::from(""),
        Line::from(vec![
            Span::styled("Reads from: ", Style::default().fg(TEXT_SECONDARY)),
            Span::styled("~/.config/wayfire.ini", Style::default().fg(TEXT_PRIMARY)),
        ]),
        Line::from(""),
        Line::from(Span::styled("Press any key to close", Style::default().fg(WARNING))),
    ];

    let popup = Paragraph::new(about_text)
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(ACCENT))
                .title(Span::styled(" About ", Style::default().fg(TEXT_PRIMARY).add_modifier(Modifier::BOLD)))
                .style(Style::default().bg(BG_DARKER))
        );
    
    frame.render_widget(popup, area);
}

fn render_help_dialog(frame: &mut Frame) {
    let area = centered_rect(60, 20, frame.area());
    frame.render_widget(Clear, area);

    let help_text = vec![
        Line::from(Span::styled("Navigation", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))),
        Line::from("  Tab / Shift+Tab  Switch between panels"),
        Line::from("  ↑↓ / j k         Navigate items"),
        Line::from("  ←→ / h l         Adjust numeric values"),
        Line::from(""),
        Line::from(Span::styled("Actions", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))),
        Line::from("  Enter / Space    Toggle plugin/setting"),
        Line::from("  /                Search plugins"),
        Line::from("  s                Save configuration"),
        Line::from("  r                Reload configuration"),
        Line::from(""),
        Line::from(Span::styled("General", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))),
        Line::from("  ?                Show this help"),
        Line::from("  a                About"),
        Line::from("  q / Esc          Quit"),
        Line::from(""),
        Line::from(Span::styled("Press any key to close", Style::default().fg(WARNING))),
    ];

    let popup = Paragraph::new(help_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(ACCENT))
                .title(Span::styled(" Help ", Style::default().fg(TEXT_PRIMARY).add_modifier(Modifier::BOLD)))
                .style(Style::default().bg(BG_DARKER))
        );
    
    frame.render_widget(popup, area);
}

fn render_save_confirm_dialog(frame: &mut Frame) {
    let area = centered_rect(40, 8, frame.area());
    frame.render_widget(Clear, area);

    let text = vec![
        Line::from(""),
        Line::from("You have unsaved changes."),
        Line::from(""),
        Line::from(vec![
            Span::styled(" s ", Style::default().fg(BG_DARK).bg(SUCCESS)),
            Span::raw(" Save  "),
            Span::styled(" d ", Style::default().fg(BG_DARK).bg(DANGER)),
            Span::raw(" Discard  "),
            Span::styled(" c ", Style::default().fg(BG_DARK).bg(WARNING)),
            Span::raw(" Cancel"),
        ]),
    ];

    let popup = Paragraph::new(text)
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(WARNING))
                .title(Span::styled(" Save Changes? ", Style::default().fg(TEXT_PRIMARY).add_modifier(Modifier::BOLD)))
                .style(Style::default().bg(BG_DARKER))
        );
    
    frame.render_widget(popup, area);
}

fn render_error_dialog(frame: &mut Frame, message: &str) {
    let area = centered_rect(50, 8, frame.area());
    frame.render_widget(Clear, area);

    let text = vec![
        Line::from(""),
        Line::from(Span::styled(message, Style::default().fg(DANGER))),
        Line::from(""),
        Line::from(Span::styled("Press any key to close", Style::default().fg(TEXT_SECONDARY))),
    ];

    let popup = Paragraph::new(text)
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(DANGER))
                .title(Span::styled(" Error ", Style::default().fg(DANGER).add_modifier(Modifier::BOLD)))
                .style(Style::default().bg(BG_DARKER))
        );
    
    frame.render_widget(popup, area);
}

fn render_text_edit_dialog(frame: &mut Frame, name: &str, value: &str) {
    let area = centered_rect(50, 8, frame.area());
    frame.render_widget(Clear, area);

    let text = vec![
        Line::from(""),
        Line::from(format!("{}█", value)),
        Line::from(""),
        Line::from(Span::styled("Enter to confirm, Esc to cancel", Style::default().fg(TEXT_SECONDARY))),
    ];

    let popup = Paragraph::new(text)
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(ACCENT))
                .title(Span::styled(format!(" Edit: {} ", name), Style::default().fg(TEXT_PRIMARY).add_modifier(Modifier::BOLD)))
                .style(Style::default().bg(BG_DARKER))
        );
    
    frame.render_widget(popup, area);
}

/// Create a centered rect of given percentage size
fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let popup_width = width.min(area.width);
    let popup_height = height.min(area.height);
    
    Rect {
        x: (area.width.saturating_sub(popup_width)) / 2,
        y: (area.height.saturating_sub(popup_height)) / 2,
        width: popup_width,
        height: popup_height,
    }
}
