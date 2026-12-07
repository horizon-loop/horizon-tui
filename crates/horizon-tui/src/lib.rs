//! HorizonUI for terminals: HorizonUI's tokens as terminal colours, a cell grid, and the widgets of the approved
//! horizon-tui designs (rounded outline cards, pills with round caps, outlined fields, focus rings).
//!
//! Every widget draws into a [`Screen`]: a grid of cells, each one character with a foreground, a background and
//! attributes, so nothing drawn is something a terminal cannot show.

pub mod caps;
pub mod chrome;
pub mod color;
pub mod kitty;
pub mod lucide;
pub mod markdown;
pub mod screen;
pub mod text;
pub mod theme;
pub mod views;
pub mod widgets;

pub use color::{Color, Depth, Rgb, Scheme};
pub use screen::{Attrs, Cell, Screen};
pub use theme::Tok;
