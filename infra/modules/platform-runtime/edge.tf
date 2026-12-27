# The edge: CloudFront with AWS WAF in front of an internal load balancer,
# reached through a CloudFront VPC origin. Only CloudFront is internet-facing
# (docs/BRIEF.md §5 Network). Until the domain exists, users reach the
# environment at its cloudfront.net address and CloudFront reaches the
# load balancer over HTTP inside the VPC (decision 0026, dev and staging only).

resource "aws_lb" "this" {
  #checkov:skip=CKV2_AWS_20:Internal HTTP-only listener until the domain exists (decision 0026)
  #checkov:skip=CKV_AWS_91:Access logs wait for production (Phase 4, decision 0031): they cost per request and add little to a temporary environment
  #checkov:skip=CKV_AWS_150:Temporary environment, destroyed after each run (decision 0025)
  name                       = local.prefix
  internal                   = true
  load_balancer_type         = "application"
  security_groups            = [aws_security_group.alb.id]
  subnets                    = local.private_subnets
  drop_invalid_header_fields = true
  # As long as CloudFront waits for an origin (60 seconds): model answers
  # stream, but the first event can take a while (decision 0045).
  idle_timeout = 60
}

resource "aws_lb_target_group" "service" {
  # The worker's target is its internal port (git tokens, decision 0045 §3).
  for_each = { web = 3000, api = 8080, model-proxy = 8080, worker = 8081 }

  #checkov:skip=CKV_AWS_378:HTTP from the internal load balancer to tasks in private subnets until the domain exists (decision 0026)
  name                 = "${local.prefix}-${each.key}"
  port                 = each.value
  protocol             = "HTTP"
  target_type          = "ip"
  vpc_id               = data.aws_vpc.this.id
  deregistration_delay = 15

  health_check {
    path                = "/healthz"
    matcher             = "200"
    interval            = 15
    healthy_threshold   = 2
    unhealthy_threshold = 3
  }
}

resource "aws_lb_listener" "http" {
  #checkov:skip=CKV_AWS_2:Internal load balancer reached only by CloudFront's VPC origin and the web tasks; TLS on this hop waits for the domain (decision 0026)
  #checkov:skip=CKV_AWS_103:Same: no TLS listener until the domain exists (decision 0026)
  #checkov:skip=CKV2_AWS_20:Same: no redirect to HTTPS on an internal HTTP-only listener (decision 0026)
  load_balancer_arn = aws_lb.this.arn
  port              = 80
  protocol          = "HTTP"

  default_action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.service["web"].arn
  }
}

resource "aws_lb_listener_rule" "api" {
  listener_arn = aws_lb_listener.http.arn
  priority     = 10

  action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.service["api"].arn
  }

  condition {
    path_pattern {
      values = ["/v1/*"]
    }
  }
}

# The model proxy's own CloudFront address (decision 0045 §2): requests for
# that host go to the model proxy, and only those. Before the API's `/v1/*`
# rule, since the model proxy's routes are under `/v1` too.
resource "aws_lb_listener_rule" "model_proxy" {
  listener_arn = aws_lb_listener.http.arn
  priority     = 5

  action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.service["model-proxy"].arn
  }

  condition {
    host_header {
      values = [aws_cloudfront_distribution.model.domain_name]
    }
  }
}

# The worker's internal listener: only the model proxy's security group may
# reach it, and CloudFront's VPC origin uses port 80 only (decision 0045 §3).
resource "aws_lb_listener" "internal" {
  #checkov:skip=CKV_AWS_2:Internal listener inside the VPC, reached only by the model proxy's security group (decision 0045)
  #checkov:skip=CKV_AWS_103:Same: no TLS on an internal listener until the domain exists (decision 0026)
  #checkov:skip=CKV2_AWS_20:Same
  load_balancer_arn = aws_lb.this.arn
  port              = 8081
  protocol          = "HTTP"

  default_action {
    type = "fixed-response"
    fixed_response {
      content_type = "text/plain"
      status_code  = "404"
    }
  }
}

resource "aws_lb_listener_rule" "git_tokens" {
  listener_arn = aws_lb_listener.internal.arn
  priority     = 10

  action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.service["worker"].arn
  }

  condition {
    path_pattern {
      values = ["/internal/git-token"]
    }
  }

  condition {
    http_request_method {
      values = ["POST"]
    }
  }
}

# --- WAF on the load balancer (decision 0030) ---------------------------------
# A CloudFront-scoped web ACL must be created in us-east-1, where AWS's
# organisation lets the account create nothing. The web ACL is regional and
# sits on the internal ALB, so every request CloudFront forwards is still
# inspected. The ALB sees CloudFront's address as the source, so the rate
# limit counts the client address CloudFront puts in X-Forwarded-For.

locals {
  managed_rule_groups = {
    AWSManagedRulesAmazonIpReputationList = 10
    AWSManagedRulesKnownBadInputsRuleSet  = 20
    AWSManagedRulesCommonRuleSet          = 30
  }
}

resource "aws_wafv2_web_acl" "this" {
  #checkov:skip=CKV_AWS_192:Log4j rules are in AWSManagedRulesKnownBadInputsRuleSet, attached through the dynamic block Checkov cannot evaluate
  #checkov:skip=CKV2_AWS_31:WAF logging comes with the observability baseline (M0.9)
  name        = local.prefix
  description = "Shipsure ${var.environment}: AWS managed rules and a per-IP rate limit"
  scope       = "REGIONAL"

  default_action {
    allow {}
  }

  dynamic "rule" {
    for_each = local.managed_rule_groups
    content {
      name     = rule.key
      priority = rule.value
      override_action {
        none {}
      }
      statement {
        managed_rule_group_statement {
          vendor_name = "AWS"
          name        = rule.key

          # The common rule set inspects bodies (size over 8 KB, XSS, LFI,
          # SQL patterns). Model calls are large and full of code, so it
          # skips the model proxy's host; that host is guarded by the
          # proxy itself: a session credential before the body is read, a
          # 400 KB text limit, key redaction (decision 0046). Its 8 KB body
          # rule only counts here: rule body-size-limit below blocks the
          # same bodies, except a builder session's chat (decision 0050).
          dynamic "rule_action_override" {
            for_each = rule.key == "AWSManagedRulesCommonRuleSet" ? [1] : []
            content {
              name = "SizeRestrictions_BODY"
              action_to_use {
                count {}
              }
            }
          }
          dynamic "scope_down_statement" {
            for_each = rule.key == "AWSManagedRulesCommonRuleSet" ? [1] : []
            content {
              not_statement {
                statement {
                  byte_match_statement {
                    search_string         = aws_cloudfront_distribution.model.domain_name
                    positional_constraint = "EXACTLY"
                    field_to_match {
                      single_header {
                        name = "host"
                      }
                    }
                    text_transformation {
                      priority = 0
                      type     = "LOWERCASE"
                    }
                  }
                }
              }
            }
          }
        }
      }
      visibility_config {
        cloudwatch_metrics_enabled = true
        metric_name                = "${local.prefix}-${rule.key}"
        sampled_requests_enabled   = true
      }
    }
  }

  # The common rule set's 8 KB body limit, except where a long body is
  # expected (decision 0050): the model proxy's host (0046), and a builder
  # session's page and chat messages, where a customer's request can be up
  # to 16,000 characters. Those are still limited by the web app and the
  # API (64 KB), and every other rule still inspects their first 8 KB.
  rule {
    name     = "body-size-limit"
    priority = 35

    action {
      block {}
    }

    statement {
      and_statement {
        statement {
          size_constraint_statement {
            comparison_operator = "GT"
            size                = 8192
            field_to_match {
              body {
                oversize_handling = "MATCH"
              }
            }
            text_transformation {
              priority = 0
              type     = "NONE"
            }
          }
        }
        statement {
          not_statement {
            statement {
              byte_match_statement {
                search_string         = aws_cloudfront_distribution.model.domain_name
                positional_constraint = "EXACTLY"
                field_to_match {
                  single_header {
                    name = "host"
                  }
                }
                text_transformation {
                  priority = 0
                  type     = "LOWERCASE"
                }
              }
            }
          }
        }
        statement {
          not_statement {
            statement {
              and_statement {
                statement {
                  byte_match_statement {
                    search_string         = "POST"
                    positional_constraint = "EXACTLY"
                    field_to_match {
                      method {}
                    }
                    text_transformation {
                      priority = 0
                      type     = "NONE"
                    }
                  }
                }
                statement {
                  regex_match_statement {
                    regex_string = "^(/v1)?/workspaces/ws_[0-9a-z]{26}/sessions/ses_[0-9a-z]{26}(/messages)?$"
                    field_to_match {
                      uri_path {}
                    }
                    text_transformation {
                      priority = 0
                      type     = "NONE"
                    }
                  }
                }
              }
            }
          }
        }
      }
    }

    visibility_config {
      cloudwatch_metrics_enabled = true
      metric_name                = "${local.prefix}-body-size-limit"
      sampled_requests_enabled   = true
    }
  }

  rule {
    name     = "rate-limit-per-ip"
    priority = 40
    action {
      block {}
    }
    statement {
      rate_based_statement {
        limit                 = 1000
        evaluation_window_sec = 300
        aggregate_key_type    = "FORWARDED_IP"
        forwarded_ip_config {
          header_name       = "X-Forwarded-For"
          fallback_behavior = "MATCH"
        }
      }
    }
    visibility_config {
      cloudwatch_metrics_enabled = true
      metric_name                = "${local.prefix}-rate-limit"
      sampled_requests_enabled   = true
    }
  }

  visibility_config {
    cloudwatch_metrics_enabled = true
    metric_name                = local.prefix
    sampled_requests_enabled   = true
  }
}

resource "aws_wafv2_web_acl_association" "alb" {
  resource_arn = aws_lb.this.arn
  web_acl_arn  = aws_wafv2_web_acl.this.arn
}

# --- CloudFront --------------------------------------------------------------

resource "aws_cloudfront_vpc_origin" "alb" {
  vpc_origin_endpoint_config {
    name                   = local.prefix
    arn                    = aws_lb.this.arn
    http_port              = 80
    https_port             = 443
    origin_protocol_policy = "http-only"

    origin_ssl_protocols {
      items    = ["TLSv1.2"]
      quantity = 1
    }
  }
}

data "aws_cloudfront_cache_policy" "disabled" {
  name = "Managed-CachingDisabled"
}

data "aws_cloudfront_origin_request_policy" "all_viewer" {
  name = "Managed-AllViewer"
}

resource "aws_cloudfront_distribution" "this" {
  #checkov:skip=CKV_AWS_305:Dynamic application; there is no static root object
  #checkov:skip=CKV_AWS_68:The web ACL is on the ALB, the only origin, because the account cannot create the CloudFront-scoped one in us-east-1 (decision 0030)
  #checkov:skip=CKV_AWS_86:Access logs wait for production (Phase 4, decision 0031): they cost per request and add little to a temporary environment; WAF and ALB metrics cover it
  #checkov:skip=CKV_AWS_174:The default cloudfront.net certificate is used until the domain exists; it cannot set a minimum protocol version (decision 0026)
  #checkov:skip=CKV_AWS_310:No origin failover for a temporary environment with one origin
  #checkov:skip=CKV_AWS_374:No geo restriction: Swedish market first, but not Sweden only
  #checkov:skip=CKV2_AWS_32:Security headers are set by the applications (CSP with a per-request nonce needs the app)
  #checkov:skip=CKV2_AWS_42:Custom certificate waits for the domain (decision 0026)
  #checkov:skip=CKV2_AWS_46:The origin is a load balancer, not S3
  #checkov:skip=CKV2_AWS_47:The AWS managed rule groups are attached; Log4j rules are inside AWSManagedRulesKnownBadInputsRuleSet
  enabled         = true
  comment         = "Shipsure ${var.environment}"
  http_version    = "http2and3"
  is_ipv6_enabled = true
  price_class     = "PriceClass_100"

  origin {
    origin_id   = "alb"
    domain_name = aws_lb.this.dns_name
    vpc_origin_config {
      vpc_origin_id = aws_cloudfront_vpc_origin.alb.id
    }
  }

  default_cache_behavior {
    target_origin_id         = "alb"
    viewer_protocol_policy   = "redirect-to-https"
    allowed_methods          = ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"]
    cached_methods           = ["GET", "HEAD"]
    cache_policy_id          = data.aws_cloudfront_cache_policy.disabled.id
    origin_request_policy_id = data.aws_cloudfront_origin_request_policy.all_viewer.id
    compress                 = true
  }

  restrictions {
    geo_restriction {
      restriction_type = "none"
    }
  }

  viewer_certificate {
    cloudfront_default_certificate = true
  }
}

# The model proxy's distribution (decision 0045 §2): its own cloudfront.net
# name, through the same VPC origin and web ACL. Sandboxes reach it through
# the egress proxy; every route needs a session credential.
resource "aws_cloudfront_distribution" "model" {
  #checkov:skip=CKV_AWS_305:An API; there is no root object
  #checkov:skip=CKV_AWS_68:The web ACL is on the ALB, the only origin, because the account cannot create the CloudFront-scoped one in us-east-1 (decision 0030)
  #checkov:skip=CKV_AWS_86:Access logs wait for production (Phase 4, decision 0031); the model proxy logs every call
  #checkov:skip=CKV_AWS_174:The default cloudfront.net certificate is used until the domain exists; it cannot set a minimum protocol version (decision 0026)
  #checkov:skip=CKV_AWS_310:No origin failover for a temporary environment with one origin
  #checkov:skip=CKV_AWS_374:No geo restriction: sandboxes reach it from the region's egress address
  #checkov:skip=CKV2_AWS_32:An API reached by sandboxes, not browsers
  #checkov:skip=CKV2_AWS_42:Custom certificate waits for the domain (decision 0026)
  #checkov:skip=CKV2_AWS_46:The origin is a load balancer, not S3
  #checkov:skip=CKV2_AWS_47:The AWS managed rule groups are attached; Log4j rules are inside AWSManagedRulesKnownBadInputsRuleSet
  enabled         = true
  comment         = "Shipsure ${var.environment} model proxy"
  http_version    = "http2"
  is_ipv6_enabled = true
  price_class     = "PriceClass_100"

  origin {
    origin_id   = "alb"
    domain_name = aws_lb.this.dns_name
    vpc_origin_config {
      vpc_origin_id            = aws_cloudfront_vpc_origin.alb.id
      origin_read_timeout      = 60
      origin_keepalive_timeout = 60
    }
  }

  default_cache_behavior {
    target_origin_id         = "alb"
    viewer_protocol_policy   = "https-only"
    allowed_methods          = ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"]
    cached_methods           = ["GET", "HEAD"]
    cache_policy_id          = data.aws_cloudfront_cache_policy.disabled.id
    origin_request_policy_id = data.aws_cloudfront_origin_request_policy.all_viewer.id
    # Streamed answers pass through as they come.
    compress = false
  }

  restrictions {
    geo_restriction {
      restriction_type = "none"
    }
  }

  viewer_certificate {
    cloudfront_default_certificate = true
  }
}

locals {
  public_origin = "https://${aws_cloudfront_distribution.this.domain_name}"
  model_host    = aws_cloudfront_distribution.model.domain_name
}
