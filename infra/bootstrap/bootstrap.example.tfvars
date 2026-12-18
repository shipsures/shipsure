# Copy to bootstrap.auto.tfvars (git-ignored) and fill in. Never commit the
# real file: it holds account ids and an email address (decision 0016).
account_ids = {
  management  = "111111111111"
  log_archive = "222222222222"
  security    = "333333333333"
  cp_dev      = "444444444444"
  cp_staging  = "555555555555"
}
alert_email              = "name@example.com"
anomaly_monitor_arn      = "arn:aws:ce::111111111111:anomalymonitor/00000000-0000-0000-0000-000000000000"
anomaly_subscription_arn = "arn:aws:ce::111111111111:anomalysubscription/00000000-0000-0000-0000-000000000000"
