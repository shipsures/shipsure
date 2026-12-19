//! A throwaway PostgreSQL in a container for integration tests, driven by the
//! Docker CLI (Colima locally, Docker on CI runners). Only compiled with the
//! `testing` feature, which only test targets enable.

use std::{
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

const IMAGE: &str = "postgres:18-alpine";
const READY_TIMEOUT: Duration = Duration::from_secs(60);

/// A running PostgreSQL container, removed when dropped.
#[derive(Debug)]
pub struct TestDatabase {
    id: String,
    /// Connection URL for the container's `postgres` database.
    pub url: String,
    /// Host port mapped to the container's 5432.
    pub port: u16,
}

/// Why the test database could not start.
#[derive(Debug, thiserror::Error)]
#[error("test database: {0}")]
pub struct TestDatabaseError(String);

fn docker(args: &[&str]) -> Result<String, TestDatabaseError> {
    let out = Command::new("docker")
        .args(args)
        .output()
        .map_err(|e| TestDatabaseError(format!("cannot run docker: {e}")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(TestDatabaseError(
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ))
    }
}

impl TestDatabase {
    /// Start a container and wait until it accepts TCP connections.
    ///
    /// # Errors
    /// If Docker is unavailable or the database does not become ready.
    pub fn start() -> Result<Self, TestDatabaseError> {
        let id = docker(&[
            "run",
            "-d",
            "--rm",
            "-e",
            "POSTGRES_PASSWORD=postgres",
            "-p",
            "127.0.0.1::5432",
            IMAGE,
        ])?;
        let mut db = Self {
            url: String::new(),
            port: 0,
            id,
        };
        let mapping = docker(&["port", &db.id, "5432/tcp"])?;
        let port = mapping
            .lines()
            .next()
            .and_then(|l| l.rsplit(':').next())
            .ok_or_else(|| TestDatabaseError(format!("unexpected port mapping: {mapping}")))?
            .to_owned();
        let deadline = Instant::now() + READY_TIMEOUT;
        // TCP readiness: during initialisation PostgreSQL listens only on its
        // Unix socket, so this succeeds only once the real server is up.
        while docker(&[
            "exec",
            &db.id,
            "pg_isready",
            "-h",
            "127.0.0.1",
            "-U",
            "postgres",
        ])
        .is_err()
        {
            if Instant::now() > deadline {
                return Err(TestDatabaseError(
                    "database did not become ready".to_owned(),
                ));
            }
            sleep(Duration::from_millis(250));
        }
        db.url = format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres");
        db.port = port
            .parse()
            .map_err(|_| TestDatabaseError(format!("unexpected port: {port}")))?;
        Ok(db)
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let _ = docker(&["rm", "-f", &self.id]);
    }
}
