//! SqsQueue against ElasticMQ (an SQS-compatible server) in a container, so
//! the SQS calls are exercised without an AWS account.

use std::{process::Command, time::Duration};

use aws_sdk_sqs::{
    Client,
    config::{BehaviorVersion, Credentials, Region},
};
use shipsure_providers::Queue;
use shipsure_providers_aws::SqsQueue;

const IMAGE: &str = "softwaremill/elasticmq-native:1.7.1";

#[cfg(test)]
mod support {
    use super::*;

    pub struct ElasticMq {
        id: String,
        pub endpoint: String,
    }

    fn docker(args: &[&str]) -> String {
        let out = Command::new("docker").args(args).output().expect("docker");
        assert!(
            out.status.success(),
            "docker {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    impl ElasticMq {
        pub fn start() -> Self {
            let id = docker(&["run", "-d", "--rm", "-p", "127.0.0.1::9324", IMAGE]);
            let port = docker(&["port", &id, "9324/tcp"])
                .lines()
                .next()
                .and_then(|l| l.rsplit(':').next())
                .expect("port")
                .to_owned();
            Self {
                id,
                endpoint: format!("http://127.0.0.1:{port}"),
            }
        }
    }

    impl Drop for ElasticMq {
        fn drop(&mut self) {
            let _ = Command::new("docker").args(["rm", "-f", &self.id]).output();
        }
    }

    pub async fn queue(mq: &ElasticMq) -> SqsQueue {
        let config = aws_sdk_sqs::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("eu-north-1"))
            .endpoint_url(&mq.endpoint)
            .credentials_provider(Credentials::new("test", "test", None, None, "elasticmq"))
            .build();
        let client = Client::from_conf(config);
        let mut url = None;
        for _ in 0..120 {
            if let Ok(out) = client.create_queue().queue_name("thin-slice").send().await {
                url = out.queue_url;
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        SqsQueue::with_client(client, url.expect("queue created"))
    }
}

use support::{ElasticMq, queue};

#[tokio::test]
async fn send_receive_delete() {
    let mq = ElasticMq::start();
    let q = queue(&mq).await;

    q.send(r#"{"id":"1"}"#).await.expect("send");
    let got = q
        .receive(10, Duration::from_secs(2))
        .await
        .expect("receive");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].body, r#"{"id":"1"}"#);

    q.delete(&got[0].receipt).await.expect("delete");
    let again = q
        .receive(10, Duration::from_secs(1))
        .await
        .expect("receive");
    assert!(again.is_empty(), "deleted message came back");
}

#[tokio::test]
async fn receive_on_an_empty_queue_returns_nothing() {
    let mq = ElasticMq::start();
    let q = queue(&mq).await;
    assert!(
        q.receive(10, Duration::from_secs(1))
            .await
            .expect("receive")
            .is_empty()
    );
}
