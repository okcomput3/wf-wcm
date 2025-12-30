//! Parser for Wayfire XML plugin metadata files
//! 
//! Wayfire stores plugin metadata in XML files that define:
//! - Plugin name and category
//! - Available options with types, defaults, and constraints

use anyhow::{Context, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::fs;
use std::path::Path;

/// Represents a plugin's metadata from XML
#[derive(Debug, Clone)]
pub struct PluginMeta {
    pub name: String,
    pub category: String,
    pub options: Vec<OptionMeta>,
}

/// Represents a single option/setting for a plugin
#[derive(Debug, Clone)]
pub struct OptionMeta {
    pub name: String,
    pub option_type: OptionType,
    pub default: String,
    pub description: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub hints: Vec<String>,  // For key bindings, buttons, etc.
}

#[derive(Debug, Clone, PartialEq)]
pub enum OptionType {
    Int,
    Double,
    Bool,
    String,
    Key,        // Keyboard shortcut
    Button,     // Mouse button binding
    Activator,  // Can be key, button, gesture, etc.
    Color,
    Gesture,
    Dynamic,    // Dynamic list
    Output,     // Output selection
    Unknown(String),
}

impl OptionType {
    fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "int" => OptionType::Int,
            "double" => OptionType::Double,
            "bool" => OptionType::Bool,
            "string" => OptionType::String,
            "key" => OptionType::Key,
            "button" => OptionType::Button,
            "activator" => OptionType::Activator,
            "color" => OptionType::Color,
            "gesture" => OptionType::Gesture,
            "dynamic" => OptionType::Dynamic,
            "output" => OptionType::Output,
            other => OptionType::Unknown(other.to_string()),
        }
    }
}

/// Parse all XML metadata files from a directory
pub fn parse_metadata_dir(dir: &Path) -> Result<Vec<PluginMeta>> {
    let mut plugins = Vec::new();
    
    let pattern = dir.join("*.xml");
    let pattern_str = pattern.to_string_lossy();
    
    for entry in glob::glob(&pattern_str)? {
        match entry {
            Ok(path) => {
                match parse_plugin_xml(&path) {
                    Ok(mut file_plugins) => plugins.append(&mut file_plugins),
                    Err(e) => {
                        eprintln!("Warning: Failed to parse {}: {}", path.display(), e);
                    }
                }
            }
            Err(e) => {
                eprintln!("Warning: Glob error: {}", e);
            }
        }
    }
    
    // Sort by category then name
    plugins.sort_by(|a, b| {
        match a.category.cmp(&b.category) {
            std::cmp::Ordering::Equal => a.name.cmp(&b.name),
            other => other,
        }
    });
    
    Ok(plugins)
}

/// Which element's text content we're currently capturing
#[derive(Clone, PartialEq)]
enum Capturing {
    None,
    Category,
    Default,
    Short,
    Long,
    Min,
    Max,
}

/// Parse a single XML metadata file
/// A file can contain multiple plugins
fn parse_plugin_xml(path: &Path) -> Result<Vec<PluginMeta>> {
    let content = fs::read_to_string(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    
    let mut reader = Reader::from_str(&content);
    reader.config_mut().trim_text(true);
    
    let mut plugins = Vec::new();
    let mut current_plugin: Option<PluginMeta> = None;
    let mut current_option: Option<OptionMeta> = None;
    let mut capturing = Capturing::None;
    let mut text_buf = String::new();
    
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                match e.name().as_ref() {
                    b"plugin" => {
                        let name = get_attr(e, "name").unwrap_or_default();
                        current_plugin = Some(PluginMeta {
                            name,
                            category: String::new(),
                            options: Vec::new(),
                        });
                    }
                    b"category" => {
                        capturing = Capturing::Category;
                        text_buf.clear();
                    }
                    b"option" => {
                        let name = get_attr(e, "name").unwrap_or_default();
                        let opt_type = get_attr(e, "type")
                            .map(|t| OptionType::from_str(&t))
                            .unwrap_or(OptionType::String);
                        
                        current_option = Some(OptionMeta {
                            name,
                            option_type: opt_type,
                            default: String::new(),
                            description: String::new(),
                            min: None,
                            max: None,
                            hints: Vec::new(),
                        });
                    }
                    b"default" => {
                        capturing = Capturing::Default;
                        text_buf.clear();
                    }
                    b"_short" => {
                        capturing = Capturing::Short;
                        text_buf.clear();
                    }
                    b"_long" => {
                        capturing = Capturing::Long;
                        text_buf.clear();
                    }
                    b"min" => {
                        capturing = Capturing::Min;
                        text_buf.clear();
                    }
                    b"max" => {
                        capturing = Capturing::Max;
                        text_buf.clear();
                    }
                    b"hint" => {
                        if let Some(hint) = get_attr(e, "value") {
                            if let Some(ref mut opt) = current_option {
                                opt.hints.push(hint);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                match e.name().as_ref() {
                    b"plugin" => {
                        if let Some(plugin) = current_plugin.take() {
                            if !plugin.name.is_empty() {
                                plugins.push(plugin);
                            }
                        }
                    }
                    b"option" => {
                        if let (Some(ref mut plugin), Some(opt)) = (&mut current_plugin, current_option.take()) {
                            plugin.options.push(opt);
                        }
                    }
                    b"category" => {
                        if capturing == Capturing::Category {
                            if let Some(ref mut plugin) = current_plugin {
                                plugin.category = text_buf.trim().to_string();
                            }
                            capturing = Capturing::None;
                        }
                    }
                    b"default" => {
                        if capturing == Capturing::Default {
                            if let Some(ref mut opt) = current_option {
                                opt.default = text_buf.trim().to_string();
                            }
                            capturing = Capturing::None;
                        }
                    }
                    b"_short" => {
                        if capturing == Capturing::Short {
                            if let Some(ref mut opt) = current_option {
                                // _short takes priority
                                opt.description = text_buf.trim().to_string();
                            }
                            capturing = Capturing::None;
                        }
                    }
                    b"_long" => {
                        if capturing == Capturing::Long {
                            if let Some(ref mut opt) = current_option {
                                // Only use _long if no _short description
                                if opt.description.is_empty() {
                                    opt.description = text_buf.trim().to_string();
                                }
                            }
                            capturing = Capturing::None;
                        }
                    }
                    b"min" => {
                        if capturing == Capturing::Min {
                            if let Some(ref mut opt) = current_option {
                                opt.min = text_buf.trim().parse().ok();
                            }
                            capturing = Capturing::None;
                        }
                    }
                    b"max" => {
                        if capturing == Capturing::Max {
                            if let Some(ref mut opt) = current_option {
                                opt.max = text_buf.trim().parse().ok();
                            }
                            capturing = Capturing::None;
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if capturing != Capturing::None {
                    if let Ok(text) = e.unescape() {
                        text_buf.push_str(&text);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if capturing != Capturing::None {
                    if let Ok(text) = std::str::from_utf8(&e) {
                        text_buf.push_str(text);
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                // Handle self-closing tags like <hint value="..."/>
                if e.name().as_ref() == b"hint" {
                    if let Some(hint) = get_attr(e, "value") {
                        if let Some(ref mut opt) = current_option {
                            opt.hints.push(hint);
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(anyhow::anyhow!("XML parse error: {}", e));
            }
            _ => {}
        }
    }
    
    // Set default category if none specified
    for plugin in &mut plugins {
        if plugin.category.is_empty() {
            plugin.category = "Uncategorized".to_string();
        }
    }
    
    Ok(plugins)
}

/// Extract attribute value from XML element
fn get_attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .filter_map(|a| a.ok())
        .find(|a| a.key.as_ref() == name.as_bytes())
        .and_then(|a| String::from_utf8(a.value.to_vec()).ok())
}

/// Category definitions for grouping plugins
pub fn get_category_icon(category: &str) -> &'static str {
    match category.to_lowercase().as_str() {
        "window management" | "window-management" => "🪟",
        "effects" | "effect" => "✨",
        "desktop" => "🖥️",
        "input" => "⌨️",
        "core" | "general" => "⚙️",
        "shell" => "🐚",
        "utility" | "utilities" => "🔧",
        "accessibility" => "♿",
        _ => "📦",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_option_type_parsing() {
        assert_eq!(OptionType::from_str("int"), OptionType::Int);
        assert_eq!(OptionType::from_str("bool"), OptionType::Bool);
        assert_eq!(OptionType::from_str("key"), OptionType::Key);
    }
}
