//! Helpers shared by the worker's integration tests: App credentials with
//! a fresh key, and a migrated database pool.

use std::time::Duration;

use aws_lc_rs::{
    encoding::AsDer,
    rsa::{KeyPair, KeySize},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;
use shipsure_db::{PgPool, PoolConfig, lazy_pool, migrate, testing::TestDatabase};
use shipsure_github::{AppCredentials, PEM_BEGIN, PEM_END};

pub fn pkcs1(der: &[u8]) -> Vec<u8> {
    fn header(d: &[u8]) -> (u8, usize, usize) {
        if d[1] < 0x80 {
            (d[0], 2, usize::from(d[1]))
        } else {
            let n = usize::from(d[1] & 0x7f);
            (
                d[0],
                2 + n,
                d[2..2 + n]
                    .iter()
                    .fold(0usize, |a, b| (a << 8) | usize::from(*b)),
            )
        }
    }
    let (_, h, _) = header(der);
    let mut rest = &der[h..];
    for _ in 0..2 {
        let (_, h, len) = header(rest);
        rest = &rest[h + len..];
    }
    let (_, h, len) = header(rest);
    rest[h..h + len].to_vec()
}

pub fn credentials() -> AppCredentials {
    let pair = KeyPair::generate(KeySize::Rsa2048).expect("key");
    let pem = format!(
        "{PEM_BEGIN}\n{}\n{PEM_END}\n",
        STANDARD.encode(pkcs1(pair.as_der().expect("der").as_ref()))
    );
    AppCredentials::from_secret(
        &json!({ "app_id": 1, "installation_id": 7, "private_key": pem }).to_string(),
    )
    .expect("credentials")
}

pub async fn pool(db: &TestDatabase) -> PgPool {
    let pool = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::Url(db.url.clone()),
        root_cert: None,
        max_connections: 4,
        acquire_timeout: Duration::from_secs(5),
        require_tls: false,
    })
    .expect("pool");
    migrate(&pool).await.expect("migrate");
    pool
}
