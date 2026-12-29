//! The account state and SDK adapter shared by Rune UIKit clients.
//! No window, focus, render context or application event loop is required.
//! Build with `--lib --no-default-features` to omit desktop dependencies.
pub mod model;
pub mod sdk;
pub mod store;
