# Database and secrets. RDS PostgreSQL, encrypted with the environment's key,
# TLS required, in the isolated data subnets. Production settings (Multi-AZ,
# deletion protection, longer backups) are off in dev and staging
# (decision 0025). Two database roles: the master user runs migrations; the
# application signs in as shipsure_app (migration 0003).

resource "random_password" "db" {
  for_each = toset(["master", "app"])

  length           = 40
  special          = true
  override_special = "-_.~!#%^*+="
}

# Signs preview tokens: the API mints them, the preview proxy checks them
# (decision 0041). A new key on every run.
resource "random_password" "preview_key" {
  length  = 64
  special = false
}

# Signs sandboxes' model-proxy credentials: the worker issues them, the
# model proxy and the worker check them (decision 0045 §3).
resource "random_password" "model_key" {
  length  = 64
  special = false
}

resource "aws_secretsmanager_secret" "this" {
  #checkov:skip=CKV2_AWS_57:Rotation for temporary environments is replaced by a new password on every run (the runtime is destroyed after each run)
  for_each = toset(["db-master", "db-app", "cognito-client", "preview-key", "model-key"])

  name                    = "${local.prefix}-${each.key}"
  kms_key_id              = var.base.kms_key_arn
  recovery_window_in_days = 0 # temporary environment: names are reused on the next run
}

resource "aws_secretsmanager_secret_version" "this" {
  for_each = {
    db-master      = random_password.db["master"].result
    db-app         = random_password.db["app"].result
    cognito-client = aws_cognito_user_pool_client.web.client_secret
    preview-key    = random_password.preview_key.result
    model-key      = random_password.model_key.result
  }

  secret_id     = aws_secretsmanager_secret.this[each.key].id
  secret_string = each.value
}

resource "aws_db_subnet_group" "this" {
  name       = local.prefix
  subnet_ids = local.data_subnets
}

resource "aws_db_parameter_group" "this" {
  name   = local.prefix
  family = "postgres${split(".", var.postgres_version)[0]}"

  parameter {
    name  = "rds.force_ssl"
    value = "1"
  }

  parameter {
    name  = "log_min_duration_statement"
    value = "1000"
  }
}

resource "aws_db_instance" "this" {
  #checkov:skip=CKV_AWS_157:Single-AZ in dev and staging (decision 0025); Multi-AZ in production
  #checkov:skip=CKV_AWS_293:No deletion protection: the runtime is destroyed after each run (decision 0025)
  #checkov:skip=CKV_AWS_161:Password sign-in with secrets in Secrets Manager; IAM database authentication is a later improvement
  #checkov:skip=CKV_AWS_118:Enhanced Monitoring waits for production (Phase 4, decision 0031): it costs per instance-hour; standard RDS metrics cover the temporary environments
  #checkov:skip=CKV_AWS_353:Performance Insights is off to stay within the development budget
  #checkov:skip=CKV2_AWS_30:Query logging waits for production (Phase 4, decision 0031): test data only, and statement logs could carry personal data
  #checkov:skip=CKV2_AWS_60:Snapshots are not copied: test data only, destroyed after each run
  identifier                      = local.prefix
  engine                          = "postgres"
  engine_version                  = var.postgres_version
  instance_class                  = var.db_instance_class
  allocated_storage               = 20
  storage_type                    = "gp3"
  storage_encrypted               = true
  kms_key_id                      = var.base.kms_key_arn
  db_name                         = "shipsure"
  username                        = "shipsure_admin"
  password                        = random_password.db["master"].result
  db_subnet_group_name            = aws_db_subnet_group.this.name
  parameter_group_name            = aws_db_parameter_group.this.name
  vpc_security_group_ids          = [aws_security_group.db.id]
  publicly_accessible             = false
  multi_az                        = false
  ca_cert_identifier              = "rds-ca-rsa2048-g1"
  backup_retention_period         = 1
  copy_tags_to_snapshot           = true
  skip_final_snapshot             = true
  deletion_protection             = false
  auto_minor_version_upgrade      = true
  apply_immediately               = true
  enabled_cloudwatch_logs_exports = ["postgresql"]
}
