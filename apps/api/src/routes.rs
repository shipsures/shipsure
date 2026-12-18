//! The route table. Every route is declared here with the permission it
//! requires, and [`configure`] is the only way routes reach the server, so a
//! route cannot be registered without a permission (docs/BRIEF.md §5).
//! Authorisation is deny by default: `Authenticated` routes are refused until
//! a caller presents a valid access token.

use std::{future::Future, pin::Pin};

use actix_web::{
    HttpMessage, Resource, ResponseError,
    body::{BoxBody, EitherBody},
    dev::{Service, ServiceRequest, ServiceResponse},
    http::Method,
    web,
};
use shipsure_domain::Permission;

use crate::{health, me, openapi, problem::ApiError, signin};

/// Marker inserted into a request's extensions once its caller is
/// authenticated. Only the authentication layer may insert it.
#[derive(Debug, Clone, Copy)]
pub struct Authenticated;

/// One route: method, path, required permission and handler registration.
pub struct RouteSpec {
    /// HTTP method.
    pub method: Method,
    /// Path, for example `/v1/me`.
    pub path: &'static str,
    /// What the caller must prove.
    pub permission: Permission,
    register: fn(Resource) -> Resource,
}

/// Every route the API serves.
#[must_use]
pub fn table() -> Vec<RouteSpec> {
    vec![
        RouteSpec {
            method: Method::GET,
            path: "/healthz",
            permission: Permission::Public,
            register: |r| r.route(web::get().to(health::healthz)),
        },
        RouteSpec {
            method: Method::GET,
            path: "/readyz",
            permission: Permission::Public,
            register: |r| r.route(web::get().to(health::readyz)),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/openapi.json",
            permission: Permission::Public,
            register: |r| r.route(web::get().to(openapi::document)),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/auth/login",
            permission: Permission::Public,
            register: |r| r.route(web::get().to(signin::login)),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/auth/callback",
            permission: Permission::Public,
            register: |r| r.route(web::get().to(signin::callback)),
        },
        RouteSpec {
            // Public so a stale cookie can still sign out; the handler
            // requires a same-origin request.
            method: Method::POST,
            path: "/v1/auth/logout",
            permission: Permission::Public,
            register: |r| r.route(web::post().to(signin::logout)),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/me",
            permission: Permission::Authenticated,
            register: |r| r.route(web::get().to(me::me)),
        },
    ]
}

type GateResponse = Result<ServiceResponse<EitherBody<BoxBody>>, actix_web::Error>;

/// Register every route in [`table`], each behind its permission gate.
pub fn configure(cfg: &mut web::ServiceConfig) {
    for spec in table() {
        let permission = spec.permission;
        let resource = (spec.register)(web::resource(spec.path)).wrap_fn(
            move |req: ServiceRequest, srv| -> Pin<Box<dyn Future<Output = GateResponse>>> {
                if permission.allows(req.extensions().get::<Authenticated>().is_some()) {
                    let call = srv.call(req);
                    Box::pin(async move { call.await.map(ServiceResponse::map_into_left_body) })
                } else {
                    let denied = req.into_response(ApiError::Unauthorized.error_response());
                    Box::pin(async move { Ok(denied.map_into_right_body()) })
                }
            },
        );
        cfg.service(resource);
    }
}
