//! Configuration file handler for wayfire.ini
//! 
//! Wayfire uses INI format configuration with sections for each plugin.
//! A plugin is enabled by having a section [plugin_name]
//! Options are key=value pairs within sections

use anyhow::{Context, Result};
use configparser::ini::Ini;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Manages wayfire.ini configuration
pub struct WayfireConfig {
    config: Ini,
    path: PathBuf,
    /// Track which plugins are explicitly enabled in [core] plugins
    core_plugins: HashSet<String>,
    /// Track modifications for save
    modified: bool,
}

impl WayfireConfig {
    /// Load configuration from default location or specified path
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let config_path = match path {
            Some(p) => p.to_path_buf(),
            None => Self::default_config_path()?,
        };
        
        let mut config = Ini::new_cs(); // Case-sensitive
        config.set_comment_symbols(&['#', ';']);
        
        // Load existing config or create empty
        if config_path.exists() {
            config.load(&config_path)
                .map_err(|e| anyhow::anyhow!("Failed to load config: {}", e))?;
        }
        
        // Parse core plugins list - do this manually from file for reliability
        let core_plugins = Self::parse_core_plugins_from_file(&config_path);
        
        Ok(Self {
            config,
            path: config_path,
            core_plugins,
            modified: false,
        })
    }
    
    /// Get the default wayfire.ini path
    pub fn default_config_path() -> Result<PathBuf> {
        let config_dir = dirs::config_dir()
            .context("Could not find config directory")?;
        Ok(config_dir.join("wayfire.ini"))
    }
    
    /// Parse plugins list directly from the file to handle multiline values
    fn parse_core_plugins_from_file(path: &Path) -> HashSet<String> {
        let mut plugins = HashSet::new();
        
        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => return plugins,
        };
        
        let mut in_core_section = false;
        let mut plugins_value = String::new();
        let mut reading_plugins = false;
        
        for line in content.lines() {
            let trimmed = line.trim();
            
            // Check for section headers
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                // If we were reading plugins, stop now
                if reading_plugins {
                    break;
                }
                in_core_section = trimmed.eq_ignore_ascii_case("[core]");
                continue;
            }
            
            if in_core_section {
                // Check if this is the plugins line
                if trimmed.starts_with("plugins") && trimmed.contains('=') {
                    // Get everything after the =
                    if let Some(pos) = trimmed.find('=') {
                        plugins_value = trimmed[pos + 1..].to_string();
                        reading_plugins = true;
                    }
                } else if reading_plugins {
                    // Check if this is a continuation line (starts with whitespace in original)
                    if line.starts_with(' ') || line.starts_with('\t') {
                        plugins_value.push(' ');
                        plugins_value.push_str(trimmed);
                    } else if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with(';') {
                        // New option, stop reading plugins
                        break;
                    }
                }
            }
        }
        
        // Parse the collected plugins value
        // Remove backslashes (line continuations) and normalize whitespace
        let cleaned = plugins_value
            .replace('\\', " ")
            .replace('\n', " ")
            .replace('\r', " ");
        
        for plugin in cleaned.split_whitespace() {
            let plugin = plugin.trim();
            // Don't add empty strings or "core"/"input" (they're always enabled implicitly)
            if !plugin.is_empty() && plugin != "core" && plugin != "input" {
                plugins.insert(plugin.to_string());
            }
        }
        
        plugins
    }
    
    /// Check if a plugin is enabled
    /// A plugin is enabled if it appears in [core] plugins list
    /// Note: "core" and "input" are always enabled
    pub fn is_plugin_enabled(&self, plugin_name: &str) -> bool {
        // Core and input are always enabled
        if plugin_name == "core" || plugin_name == "input" {
            return true;
        }
        self.core_plugins.contains(plugin_name)
    }
    
    /// Enable or disable a plugin
    /// Note: "core" and "input" cannot be disabled
    pub fn set_plugin_enabled(&mut self, plugin_name: &str, enabled: bool) {
        // Core and input cannot be disabled
        if plugin_name == "core" || plugin_name == "input" {
            return;
        }
        
        if enabled {
            self.core_plugins.insert(plugin_name.to_string());
        } else {
            self.core_plugins.remove(plugin_name);
        }
        self.modified = true;
        self.update_core_plugins_string();
    }
    
    /// Update the [core] plugins string
    /// Note: "core" and "input" are never included in the plugins list
    fn update_core_plugins_string(&mut self) {
        let mut plugins_vec: Vec<_> = self.core_plugins
            .iter()
            .filter(|p| *p != "core" && *p != "input")  // Never include "core" or "input" in the list
            .cloned()
            .collect();
        plugins_vec.sort();
        
        // Format with line continuations for readability
        let plugins_str = if plugins_vec.len() > 5 {
            let mut result = String::new();
            for (i, plugin) in plugins_vec.iter().enumerate() {
                if i > 0 && i % 5 == 0 {
                    result.push_str(" \\\n    ");
                } else if i > 0 {
                    result.push(' ');
                }
                result.push_str(plugin);
            }
            result
        } else {
            plugins_vec.join(" ")
        };
        
        self.config.set("core", "plugins", Some(plugins_str));
    }
    
    /// Get a plugin option value
    pub fn get_option(&self, plugin: &str, option: &str) -> Option<String> {
        self.config.get(plugin, option)
    }
    
    /// Set a plugin option value
    pub fn set_option(&mut self, plugin: &str, option: &str, value: &str) {
        self.config.set(plugin, option, Some(value.to_string()));
        self.modified = true;
    }
    
    /// Get all options for a plugin
    pub fn get_plugin_options(&self, plugin: &str) -> HashMap<String, String> {
        let mut options = HashMap::new();
        
        if let Some(section) = self.config.get_map_ref().get(plugin) {
            for (key, value) in section {
                if let Some(v) = value {
                    options.insert(key.clone(), v.clone());
                }
            }
        }
        
        options
    }
    
    /// Get list of all configured plugins (sections in the config)
    pub fn get_configured_plugins(&self) -> Vec<String> {
        self.config.get_map_ref()
            .keys()
            .filter(|k| *k != "core") // Exclude core section
            .cloned()
            .collect()
    }
    
    /// Check if configuration has been modified
    pub fn is_modified(&self) -> bool {
        self.modified
    }
    
    /// Save configuration to file
    pub fn save(&mut self) -> Result<()> {
        // Ensure parent directory exists
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        
        // Create backup if file exists
        if self.path.exists() {
            let backup_path = self.path.with_extension("ini.bak");
            fs::copy(&self.path, &backup_path)
                .context("Failed to create backup")?;
        }
        
        self.config.write(&self.path)
            .map_err(|e| anyhow::anyhow!("Failed to write config: {}", e))?;
        
        self.modified = false;
        Ok(())
    }
    
    /// Get the config file path
    pub fn path(&self) -> &Path {
        &self.path
    }
    
    /// Get list of enabled core plugins (for debugging)
    pub fn get_core_plugins(&self) -> Vec<String> {
        let mut v: Vec<_> = self.core_plugins.iter().cloned().collect();
        v.sort();
        v
    }
    
    /// Reload configuration from disk
    pub fn reload(&mut self) -> Result<()> {
        let mut config = Ini::new_cs();
        config.set_comment_symbols(&['#', ';']);
        
        if self.path.exists() {
            config.load(&self.path)
                .map_err(|e| anyhow::anyhow!("Failed to reload config: {}", e))?;
        }
        
        self.config = config;
        self.core_plugins = Self::parse_core_plugins_from_file(&self.path);
        self.modified = false;
        
        Ok(())
    }
}

/// Format a value for display based on its type
pub fn format_value_for_display(value: &str, opt_type: &crate::xml_parser::OptionType) -> String {
    use crate::xml_parser::OptionType;
    
    match opt_type {
        OptionType::Bool => {
            match value.to_lowercase().as_str() {
                "true" | "1" | "yes" | "on" => "ON".to_string(),
                _ => "OFF".to_string(),
            }
        }
        OptionType::Color => {
            // Wayfire colors are typically in format like "0.5 0.5 0.5 1.0" (RGBA)
            // or hex like "#RRGGBB" or "#RRGGBBAA"
            if value.starts_with('#') {
                value.to_uppercase()
            } else if value.contains(' ') {
                // Convert RGBA float to hex
                let parts: Vec<f64> = value.split_whitespace()
                    .filter_map(|s| s.parse().ok())
                    .collect();
                if parts.len() >= 3 {
                    let r = (parts[0] * 255.0) as u8;
                    let g = (parts[1] * 255.0) as u8;
                    let b = (parts[2] * 255.0) as u8;
                    format!("#{:02X}{:02X}{:02X}", r, g, b)
                } else {
                    value.to_string()
                }
            } else {
                value.to_string()
            }
        }
        OptionType::Key | OptionType::Button | OptionType::Activator | OptionType::Gesture => {
            // Clean up key binding display
            value.replace("KEY_", "")
                .replace("BTN_", "")
                .replace("<", "")
                .replace(">", " + ")
                .trim_end_matches(" + ")
                .to_string()
        }
        _ => value.to_string(),
    }
}

/// Parse a boolean value from string
pub fn parse_bool(value: &str) -> bool {
    matches!(value.to_lowercase().as_str(), "true" | "1" | "yes" | "on")
}

/// Parse an integer value with optional fallback
pub fn parse_int(value: &str, default: i32) -> i32 {
    value.parse().unwrap_or(default)
}

/// Parse a float value with optional fallback
pub fn parse_float(value: &str, default: f64) -> f64 {
    value.parse().unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_parse_bool() {
        assert!(parse_bool("true"));
        assert!(parse_bool("1"));
        assert!(parse_bool("yes"));
        assert!(!parse_bool("false"));
        assert!(!parse_bool("0"));
    }
}
