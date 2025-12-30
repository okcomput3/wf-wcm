//! Application state management for WCM-TUI
//! 
//! This module combines plugin metadata from XML with actual configuration
//! values from wayfire.ini to provide a unified view for the UI.

use crate::config::WayfireConfig;
use crate::xml_parser::{self, OptionMeta, OptionType, PluginMeta};
use anyhow::Result;
use ratatui::widgets::ListState;
use std::collections::HashMap;
use std::path::Path;

/// Represents a category containing multiple plugins
#[derive(Debug, Clone)]
pub struct Category {
    pub name: String,
    pub icon: String,
    pub plugins: Vec<PluginState>,
}

/// Runtime state of a plugin
#[derive(Debug, Clone)]
pub struct PluginState {
    pub meta: PluginMeta,
    pub enabled: bool,
    pub settings: Vec<SettingState>,
}

/// Runtime state of a setting with current value
#[derive(Debug, Clone)]
pub struct SettingState {
    pub meta: OptionMeta,
    pub current_value: String,
    pub modified: bool,
}

/// Which panel has focus
#[derive(Debug, Clone, PartialEq)]
pub enum Focus {
    Categories,
    Plugins,
    Settings,
    Search,
}

/// Popup/dialog state
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    None,
    About,
    Help,
    SaveConfirm,
    Error(String),
    TextEdit(String, String), // (setting_name, current_value)
}

/// Main application state
pub struct App {
    pub tick: u64,
    pub categories: Vec<Category>,
    pub selected_category: usize,
    pub selected_plugin: usize,
    pub selected_setting: usize,
    pub plugin_list_state: ListState,
    pub setting_list_state: ListState,
    pub focus: Focus,
    pub mouse_x: u16,
    pub mouse_y: u16,
    pub dialog: Dialog,
    pub search_query: String,
    pub searching: bool,
    pub config: WayfireConfig,
    pub metadata_path: String,
    pub status_message: Option<(String, std::time::Instant)>,
}

impl App {
    /// Create a new application state
    pub fn new(metadata_path: &Path, config_path: Option<&Path>) -> Result<Self> {
        // Load plugin metadata from XML
        let plugins = xml_parser::parse_metadata_dir(metadata_path)?;
        
        // Load configuration
        let config = WayfireConfig::load(config_path)?;
        
        // Build categories from plugins
        let categories = Self::build_categories(&plugins, &config);
        
        let mut plugin_list_state = ListState::default();
        plugin_list_state.select(Some(0));
        let mut setting_list_state = ListState::default();
        setting_list_state.select(Some(0));
        
        Ok(Self {
            tick: 0,
            categories,
            selected_category: 0,
            selected_plugin: 0,
            selected_setting: 0,
            plugin_list_state,
            setting_list_state,
            focus: Focus::Categories,
            mouse_x: 0,
            mouse_y: 0,
            dialog: Dialog::None,
            search_query: String::new(),
            searching: false,
            config,
            metadata_path: metadata_path.to_string_lossy().to_string(),
            status_message: None,
        })
    }
    
    /// Build category list from plugin metadata
    fn build_categories(plugins: &[PluginMeta], config: &WayfireConfig) -> Vec<Category> {
        // Group plugins by category
        let mut category_map: HashMap<String, Vec<PluginMeta>> = HashMap::new();
        
        for plugin in plugins {
            let cat_name = if plugin.category.is_empty() {
                "Uncategorized".to_string()
            } else {
                plugin.category.clone()
            };
            
            category_map
                .entry(cat_name)
                .or_default()
                .push(plugin.clone());
        }
        
        // Convert to Category structs
        let mut categories: Vec<Category> = category_map
            .into_iter()
            .map(|(name, plugins)| {
                let icon = xml_parser::get_category_icon(&name).to_string();
                let plugin_states: Vec<PluginState> = plugins
                    .into_iter()
                    .map(|meta| {
                        let enabled = config.is_plugin_enabled(&meta.name);
                        let settings = Self::build_settings(&meta, config);
                        PluginState { meta, enabled, settings }
                    })
                    .collect();
                
                Category {
                    name,
                    icon,
                    plugins: plugin_states,
                }
            })
            .collect();
        
        // Sort categories in logical order
        let category_order = vec![
            "Core", "General",
            "Window Management", "Window-Management",
            "Desktop", "Shell",
            "Effects", "Effect",
            "Input",
            "Utility", "Utilities",
            "Accessibility",
        ];
        
        categories.sort_by(|a, b| {
            let a_idx = category_order.iter()
                .position(|c| c.eq_ignore_ascii_case(&a.name))
                .unwrap_or(100);
            let b_idx = category_order.iter()
                .position(|c| c.eq_ignore_ascii_case(&b.name))
                .unwrap_or(100);
            a_idx.cmp(&b_idx).then_with(|| a.name.cmp(&b.name))
        });
        
        categories
    }
    
    /// Build settings state for a plugin
    fn build_settings(plugin: &PluginMeta, config: &WayfireConfig) -> Vec<SettingState> {
        plugin.options.iter().map(|opt| {
            let current_value = config
                .get_option(&plugin.name, &opt.name)
                .unwrap_or_else(|| opt.default.clone());
            
            SettingState {
                meta: opt.clone(),
                current_value,
                modified: false,
            }
        }).collect()
    }
    
    /// Tick the application (for animations)
    pub fn on_tick(&mut self) {
        self.tick += 1;
        
        // Clear status message after 3 seconds
        if let Some((_, instant)) = &self.status_message {
            if instant.elapsed().as_secs() >= 3 {
                self.status_message = None;
            }
        }
    }
    
    /// Get current plugins list
    pub fn current_plugins(&self) -> &[PluginState] {
        &self.categories.get(self.selected_category)
            .map(|c| c.plugins.as_slice())
            .unwrap_or(&[])
    }
    
    /// Get current plugin
    pub fn current_plugin(&self) -> Option<&PluginState> {
        self.categories
            .get(self.selected_category)?
            .plugins
            .get(self.selected_plugin)
    }
    
    /// Get current plugin mutably
    pub fn current_plugin_mut(&mut self) -> Option<&mut PluginState> {
        self.categories
            .get_mut(self.selected_category)?
            .plugins
            .get_mut(self.selected_plugin)
    }
    
    /// Get current settings
    pub fn current_settings(&self) -> Option<&[SettingState]> {
        self.current_plugin().map(|p| p.settings.as_slice())
    }
    
    /// Toggle current plugin enabled state
    /// Note: "core" and "input" cannot be toggled
    pub fn toggle_current_plugin(&mut self) {
        // First check if it's a locked plugin and get the name
        let plugin_info: Option<(String, bool)> = self.current_plugin().map(|p| {
            (p.meta.name.clone(), p.meta.name == "core" || p.meta.name == "input")
        });
        
        let Some((plugin_name, is_locked)) = plugin_info else {
            return;
        };
        
        if is_locked {
            self.set_status(format!("{} plugin cannot be disabled", plugin_name));
            return;
        }
        
        // Now do the toggle
        if let Some(plugin) = self.current_plugin_mut() {
            plugin.enabled = !plugin.enabled;
            let enabled = plugin.enabled;
            self.config.set_plugin_enabled(&plugin_name, enabled);
            
            self.set_status(if enabled {
                format!("Enabled: {}", plugin_name)
            } else {
                format!("Disabled: {}", plugin_name)
            });
        }
    }
    
    /// Toggle a boolean setting or cycle dropdown
    pub fn toggle_current_setting(&mut self) {
        let selected_setting = self.selected_setting;
        
        // Extract what we need first to avoid borrow conflicts
        let update_info: Option<(String, String, String)> = {
            if let Some(plugin) = self.current_plugin_mut() {
                if let Some(setting) = plugin.settings.get_mut(selected_setting) {
                    match &setting.meta.option_type {
                        OptionType::Bool => {
                            let new_value = !crate::config::parse_bool(&setting.current_value);
                            setting.current_value = if new_value { "true" } else { "false" }.to_string();
                            setting.modified = true;
                            Some((
                                plugin.meta.name.clone(),
                                setting.meta.name.clone(),
                                setting.current_value.clone(),
                            ))
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            } else {
                None
            }
        };
        
        // Now update config with extracted data
        if let Some((plugin_name, opt_name, value)) = update_info {
            self.config.set_option(&plugin_name, &opt_name, &value);
        }
    }
    
    /// Adjust a numeric setting
    pub fn adjust_current_setting(&mut self, delta: i32) {
        let selected_setting = self.selected_setting;
        
        // Extract what we need first to avoid borrow conflicts
        let update_info: Option<(String, String, String)> = {
            if let Some(plugin) = self.current_plugin_mut() {
                if let Some(setting) = plugin.settings.get_mut(selected_setting) {
                    match &setting.meta.option_type {
                        OptionType::Int => {
                            let current: i32 = setting.current_value.parse().unwrap_or(0);
                            let min = setting.meta.min.map(|v| v as i32).unwrap_or(i32::MIN);
                            let max = setting.meta.max.map(|v| v as i32).unwrap_or(i32::MAX);
                            let new_value = (current + delta).clamp(min, max);
                            setting.current_value = new_value.to_string();
                            setting.modified = true;
                            Some((
                                plugin.meta.name.clone(),
                                setting.meta.name.clone(),
                                setting.current_value.clone(),
                            ))
                        }
                        OptionType::Double => {
                            let current: f64 = setting.current_value.parse().unwrap_or(0.0);
                            let min = setting.meta.min.unwrap_or(f64::MIN);
                            let max = setting.meta.max.unwrap_or(f64::MAX);
                            let step = if max - min > 100.0 { delta as f64 } else { delta as f64 * 0.1 };
                            let new_value = (current + step).clamp(min, max);
                            setting.current_value = format!("{:.2}", new_value);
                            setting.modified = true;
                            Some((
                                plugin.meta.name.clone(),
                                setting.meta.name.clone(),
                                setting.current_value.clone(),
                            ))
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            } else {
                None
            }
        };
        
        // Now update config with extracted data
        if let Some((plugin_name, opt_name, value)) = update_info {
            self.config.set_option(&plugin_name, &opt_name, &value);
        }
    }
    
    /// Save configuration
    pub fn save_config(&mut self) -> Result<()> {
        self.config.save()?;
        self.set_status("Configuration saved".to_string());
        Ok(())
    }
    
    /// Reload configuration
    pub fn reload_config(&mut self) -> Result<()> {
        self.config.reload()?;
        
        // Rebuild categories with fresh config
        let metadata_path = Path::new(&self.metadata_path);
        let plugins = xml_parser::parse_metadata_dir(metadata_path)?;
        self.categories = Self::build_categories(&plugins, &self.config);
        
        self.set_status("Configuration reloaded".to_string());
        Ok(())
    }
    
    /// Set status message
    pub fn set_status(&mut self, message: String) {
        self.status_message = Some((message, std::time::Instant::now()));
    }
    
    /// Check if config has unsaved changes
    pub fn has_unsaved_changes(&self) -> bool {
        self.config.is_modified()
    }
    
    /// Navigate to next/previous items
    pub fn select_prev(&mut self) {
        match self.focus {
            Focus::Categories => {
                if self.selected_category > 0 {
                    self.selected_category -= 1;
                    self.selected_plugin = 0;
                    self.selected_setting = 0;
                    self.plugin_list_state.select(Some(0));
                    self.setting_list_state.select(Some(0));
                }
            }
            Focus::Plugins => {
                if self.selected_plugin > 0 {
                    self.selected_plugin -= 1;
                    self.selected_setting = 0;
                    self.plugin_list_state.select(Some(self.selected_plugin));
                    self.setting_list_state.select(Some(0));
                }
            }
            Focus::Settings => {
                if self.selected_setting > 0 {
                    self.selected_setting -= 1;
                    self.setting_list_state.select(Some(self.selected_setting));
                }
            }
            _ => {}
        }
    }
    
    pub fn select_next(&mut self) {
        match self.focus {
            Focus::Categories => {
                if self.selected_category < self.categories.len().saturating_sub(1) {
                    self.selected_category += 1;
                    self.selected_plugin = 0;
                    self.selected_setting = 0;
                    self.plugin_list_state.select(Some(0));
                    self.setting_list_state.select(Some(0));
                }
            }
            Focus::Plugins => {
                let plugins_len = self.current_plugins().len();
                if self.selected_plugin < plugins_len.saturating_sub(1) {
                    self.selected_plugin += 1;
                    self.selected_setting = 0;
                    self.plugin_list_state.select(Some(self.selected_plugin));
                    self.setting_list_state.select(Some(0));
                }
            }
            Focus::Settings => {
                if let Some(settings) = self.current_settings() {
                    if self.selected_setting < settings.len().saturating_sub(1) {
                        self.selected_setting += 1;
                        self.setting_list_state.select(Some(self.selected_setting));
                    }
                }
            }
            _ => {}
        }
    }
    
    /// Cycle focus between panels
    pub fn next_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Categories => Focus::Plugins,
            Focus::Plugins => Focus::Settings,
            Focus::Settings => Focus::Categories,
            Focus::Search => Focus::Categories,
        };
    }
    
    pub fn prev_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Categories => Focus::Settings,
            Focus::Plugins => Focus::Categories,
            Focus::Settings => Focus::Plugins,
            Focus::Search => Focus::Settings,
        };
    }
    
    /// Filter plugins based on search query
    pub fn filtered_plugins(&self) -> Vec<(usize, &PluginState)> {
        if self.search_query.is_empty() {
            return self.current_plugins()
                .iter()
                .enumerate()
                .collect();
        }
        
        let query = self.search_query.to_lowercase();
        self.current_plugins()
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                p.meta.name.to_lowercase().contains(&query)
                    || p.meta.category.to_lowercase().contains(&query)
                    || p.settings.iter().any(|s| s.meta.name.to_lowercase().contains(&query))
            })
            .collect()
    }
}
