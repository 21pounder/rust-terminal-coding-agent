//! TCA logo component
//!
//! This module provides the TCA ASCII art logo component with gradient colors.

use iocraft::prelude::*;

// Static logo lines with individual colors for gradient effect
pub const TCA_LOGO_LINES: &[&str] = &[
    "████████╗ ██████╗ █████╗ ██████╗ ██╗   ██╗███████╗████████╗",
    "╚══██╔══╝██╔════╝██╔══██╗██╔══██╗██║   ██║██╔════╝╚══██╔══╝",
    "   ██║   ██║     ███████║██████╔╝██║   ██║███████╗   ██║   ",
    "   ██║   ██║     ██╔══██║██╔══██╗██║   ██║╚════██║   ██║   ",
    "   ██║   ╚██████╗██║  ██║██║  ██║╚██████╔╝███████║   ██║   ",
    "   ╚═╝    ╚═════╝╚═╝  ╚═╝╚═╝  ╚═╝ ╚═════╝ ╚══════╝   ╚═╝   ",
];

// Color gradient from white to gray
pub const LOGO_COLORS: &[(u8, u8, u8)] = &[
    (255, 255, 255), // White
    (220, 220, 220), // Light gray
    (190, 190, 190), // Medium light
    (160, 160, 160), // Medium gray
    (130, 130, 130), // Medium dark
    (100, 100, 100), // Dark gray
];

/// TCA ASCII Art Logo Component with gradient colors
#[component]
pub fn TcaLogo(_hooks: Hooks) -> impl Into<AnyElement<'static>> {
    element! {
        View(key: "logo-content", flex_direction: FlexDirection::Column) {
            #(TCA_LOGO_LINES.iter().enumerate().map(|(i, line)| {
                let color = LOGO_COLORS.get(i).unwrap_or(&(100, 100, 100));
                element! {
                    Text(
                        content: *line,
                        color: Color::Rgb { r: color.0, g: color.1, b: color.2 },
                        weight: Weight::Bold,
                    )
                }
            }).collect::<Vec<_>>())
        }
    }
}

/// Output TCA logo to terminal with colors
pub fn output_logo_to_terminal<T: crate::interactive::terminal_output::OutputHandle>(stdout: &T) {
    // Output TCA logo line by line with colors
    for (i, line) in TCA_LOGO_LINES.iter().enumerate() {
        if !line.trim().is_empty() {
            let color = LOGO_COLORS.get(i).unwrap_or(&(100, 100, 100));
            // Use ANSI color codes for terminal output
            let colored_line = crate::interactive::terminal_output::apply_rgb_color(
                line, color.0, color.1, color.2,
            );
            stdout.println(colored_line);
        }
    }
    stdout.println(""); // Empty line after logo
}
