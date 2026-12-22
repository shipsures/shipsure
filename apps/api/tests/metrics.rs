//! Request metrics name the matched route template and the status, never a
//! raw path, an id or a query string (decision 0031).

use std::{sync::Arc, time::Duration};

use actix_web::test as atest;
use jsonwebtoken::jwk::JwkSet;
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};
use shipsure_api::{AppState, app, auth::TokenValidator};
use shipsure_db::{PoolConfig, lazy_pool};

#[cfg(test)]
mod common;

fn state() -> Result<AppState, shipsure_db::DbError> {
    Ok(AppState {
        limiter: std::sync::Arc::default(),
        github_webhook_secret: None,
        preview: None,
        sandbox_limit: 1,
        streams: std::sync::Arc::default(),
        directory: std::sync::Arc::new(
            shipsure_providers::directory::memory::MemoryDirectory::default(),
        ),
        auth: Arc::new(TokenValidator::with_keys(
            "https://issuer.invalid",
            "client",
            &JwkSet { keys: vec![] },
        )),
        oidc: common::oidc("https://auth.platform.test"),
        db: lazy_pool(&PoolConfig {
            connect: shipsure_db::Connect::Url(
                "postgres://nobody:nothing@127.0.0.1:1/none".to_owned(),
            ),
            root_cert: None,
            max_connections: 1,
            acquire_timeout: Duration::from_millis(300),
            require_tls: false,
        })?,
    })
}

#[actix_web::test]
async fn request_metrics_use_route_templates_only() {
    let exporter = InMemoryMetricExporter::default();
    let provider = SdkMeterProvider::builder()
        .with_reader(PeriodicReader::builder(exporter.clone()).build())
        .build();
    opentelemetry::global::set_meter_provider(provider.clone());

    let srv = atest::init_service(app(state().expect("state"))).await;
    for uri in [
        "/healthz",
        "/v1/me?q=hidden-value",
        "/v1/workspaces/ws_01HIDDENID/apps",
    ] {
        let _ = atest::call_service(&srv, atest::TestRequest::get().uri(uri).to_request()).await;
    }
    provider.force_flush().expect("flush");

    let recorded = format!("{:?}", exporter.get_finished_metrics().expect("metrics"));
    assert!(
        recorded.contains("http.server.request.duration"),
        "the duration histogram is recorded"
    );
    assert!(
        recorded.contains("\"/healthz\""),
        "the matched template is recorded"
    );
    assert!(
        recorded.contains("\"/v1/me\""),
        "the template, without the query string"
    );
    assert!(
        recorded.contains("\"unmatched\""),
        "unknown paths collapse to one value"
    );
    assert!(recorded.contains("\"4xx\""), "status classes are recorded");
    for leak in ["hidden-value", "ws_01HIDDENID", "q="] {
        assert!(!recorded.contains(leak), "metrics must not contain {leak}");
    }
}
