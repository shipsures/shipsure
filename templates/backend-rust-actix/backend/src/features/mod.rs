//! Features: the code the coding agent writes. Each feature is a module
//! here with its routes and its tests, registered in [`configure`].

pub mod profile;

use actix_web::web;

/// Register every feature's routes.
pub fn configure(cfg: &mut web::ServiceConfig) {
    profile::configure(cfg);
}
