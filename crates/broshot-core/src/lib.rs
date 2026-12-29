//! What Broshot does with a screenshot once it's taken. No window code: the app hands in pixels and shows what comes back.

pub mod catalog;
pub mod edit;
pub mod layers;
pub mod library;
pub mod mirage;
pub mod names;
pub mod picture;
pub mod save;
pub mod search;
pub mod settings;
pub mod shapes;
pub mod tags;
pub mod text;

pub use picture::{Area, Picture};
