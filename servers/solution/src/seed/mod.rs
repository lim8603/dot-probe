//! Reference seeds: synthetic sites at fleet scale, laid out from a spec whose
//! every value rests on a record of the site knowledge pack. See ADR-100.

pub mod background;
pub mod bundle;
pub mod catalog;
pub mod knowledge;
pub mod layout;
pub mod net;
pub mod orders;
pub mod overlay;
pub mod render;
pub mod site;
pub mod spec;

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod tests;
