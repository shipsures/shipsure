//! The outbox → queue → consumer flow against real PostgreSQL and an
//! in-memory queue: relay, exactly-once handling of redeliveries, retries
//! on queue outages and on handler failure.

use std::time::Duration;

use serde_json::json;
use shipsure_db::{PgPool, PoolConfig, lazy_pool, migrate, outbox, testing::TestDatabase};
use shipsure_providers::queue::memory::MemoryQueue;
use shipsure_worker::{
    Consumed, Envelope, Handler, ThinSliceHandler, WorkerError, consume_once, queue_ping,
    relay_once,
};

const NO_WAIT: Duration = Duration::ZERO;

#[cfg(test)]
mod support {
    use super::*;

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

    pub async fn enqueue(pool: &PgPool, topic: &str) -> uuid::Uuid {
        let mut conn = pool.acquire().await.expect("conn");
        outbox::enqueue(&mut conn, topic, &json!({ "n": 1 }))
            .await
            .expect("enqueue")
    }

    pub async fn count(pool: &PgPool, sql: &'static str) -> i64 {
        shipsure_db::sqlx::query_scalar::<_, i64>(sql)
            .fetch_one(pool)
            .await
            .expect("count")
    }

    pub struct FailingHandler;
    impl Handler for FailingHandler {
        async fn handle(&self, _: &Envelope) -> Result<(), WorkerError> {
            Err(WorkerError::Handler("boom".to_owned()))
        }
    }
}

use support::*;

#[tokio::test]
async fn relayed_messages_are_handled_once_even_when_redelivered() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let queue = MemoryQueue::default();
    let ids = [
        enqueue(&pool, "ping").await,
        enqueue(&pool, "ping").await,
        enqueue(&pool, "ping").await,
    ];

    assert_eq!(relay_once(&pool, &queue).await.expect("relay"), 3);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM outbox WHERE sent_at IS NULL").await,
        0
    );
    assert_eq!(
        relay_once(&pool, &queue).await.expect("relay again"),
        0,
        "nothing is sent twice by the relay"
    );
    let sent: Vec<Envelope> = queue
        .ready()
        .iter()
        .map(|b| serde_json::from_str(b).expect("envelope"))
        .collect();
    assert_eq!(sent.iter().map(|e| e.id).collect::<Vec<_>>(), ids);

    let first = consume_once(&pool, &queue, &ThinSliceHandler, NO_WAIT)
        .await
        .expect("consume");
    assert_eq!(
        first,
        Consumed {
            handled: 3,
            duplicates: 0,
            failed: 0
        }
    );
    assert_eq!(queue.in_flight(), 0, "handled messages are deleted");

    // At-least-once delivery: the same messages arrive again.
    for body in sent.iter().map(|e| serde_json::to_string(e).expect("json")) {
        shipsure_providers::Queue::send(&queue, &body)
            .await
            .expect("resend");
    }
    let again = consume_once(&pool, &queue, &ThinSliceHandler, NO_WAIT)
        .await
        .expect("consume again");
    assert_eq!(
        again,
        Consumed {
            handled: 0,
            duplicates: 3,
            failed: 0
        }
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM processed_messages").await,
        3
    );
}

#[tokio::test]
async fn a_queue_outage_leaves_rows_unsent_for_the_next_attempt() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let queue = MemoryQueue::default();
    enqueue(&pool, "ping").await;

    queue.set_failing(true);
    assert!(relay_once(&pool, &queue).await.is_err());
    assert_eq!(
        count(&pool, "SELECT count(*) FROM outbox WHERE sent_at IS NULL").await,
        1
    );

    queue.set_failing(false);
    assert_eq!(relay_once(&pool, &queue).await.expect("relay"), 1);
}

#[tokio::test]
async fn failed_and_malformed_messages_stay_on_the_queue() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let queue = MemoryQueue::default();
    enqueue(&pool, "ping").await;
    relay_once(&pool, &queue).await.expect("relay");
    shipsure_providers::Queue::send(&queue, "not json")
        .await
        .expect("send");

    let result = consume_once(&pool, &queue, &FailingHandler, NO_WAIT)
        .await
        .expect("consume");
    assert_eq!(
        result,
        Consumed {
            handled: 0,
            duplicates: 0,
            failed: 2
        }
    );
    assert_eq!(
        queue.in_flight(),
        2,
        "not deleted: retried, then dead-lettered by the queue"
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM processed_messages").await,
        0,
        "a failed handler records nothing"
    );

    queue.expire_visibility();
    let retry = consume_once(&pool, &queue, &ThinSliceHandler, NO_WAIT)
        .await
        .expect("retry");
    assert_eq!(retry.handled, 1);
    assert_eq!(retry.failed, 1, "malformed stays malformed");
}

#[tokio::test]
async fn unknown_topics_are_not_silently_dropped() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let queue = MemoryQueue::default();
    enqueue(&pool, "something-else").await;
    relay_once(&pool, &queue).await.expect("relay");
    let result = consume_once(&pool, &queue, &ThinSliceHandler, NO_WAIT)
        .await
        .expect("consume");
    assert_eq!(result.failed, 1);
    assert_eq!(queue.in_flight(), 1);
}

#[tokio::test]
async fn a_queued_ping_travels_outbox_to_queue_to_consumer() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let queue = MemoryQueue::default();

    let id = queue_ping(&pool).await.expect("queue ping");
    assert_eq!(relay_once(&pool, &queue).await.expect("relay"), 1);
    let consumed = consume_once(&pool, &queue, &ThinSliceHandler, NO_WAIT)
        .await
        .expect("consume");
    assert_eq!(consumed.handled, 1);
    let processed: i64 = shipsure_db::sqlx::query_scalar(
        "SELECT count(*) FROM processed_messages WHERE message_id = $1 AND topic = 'ping'",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .expect("processed");
    assert_eq!(
        processed, 1,
        "the ping is recorded as processed exactly once"
    );
}
