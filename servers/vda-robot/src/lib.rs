//! Virtual mobile robots that speak VDA 5050 3.0.1, for testing a fleet control
//! that does.
//!
//! They are written from the standard's text and schemas alone, and share no code
//! with any fleet-side reading of it: two sides made from one reading would agree
//! on its mistakes. The standard's text wins over its schemas where they differ,
//! as it says itself.
//!
//! [`robot`] is the robot, with no clock or network in it; [`link`] puts one on a
//! broker; [`roster`] says which robots run and what each does differently.

pub mod catalogue;
pub mod link;
pub mod message;
pub mod order;
pub mod path;
pub mod robot;
pub mod roster;
