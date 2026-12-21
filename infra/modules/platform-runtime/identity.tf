# The app client for this run's address. The user pool lives in the base
# layer; the client is created with each runtime because its callback URL is
# the distribution's address (decision 0026). Code flow with PKCE and a
# client secret, ID tokens only used server-side (decision 0027).

resource "aws_cognito_user_pool_client" "web" {
  name                                 = local.prefix
  user_pool_id                         = var.base.user_pool_id
  generate_secret                      = true
  allowed_oauth_flows_user_pool_client = true
  allowed_oauth_flows                  = ["code"]
  allowed_oauth_scopes                 = ["openid", "email"]
  supported_identity_providers         = ["COGNITO"]
  callback_urls                        = ["${local.public_origin}/v1/auth/callback"]
  logout_urls                          = ["${local.public_origin}/"]
  explicit_auth_flows                  = ["ALLOW_REFRESH_TOKEN_AUTH"]
  prevent_user_existence_errors        = "ENABLED"
  enable_token_revocation              = true
  access_token_validity                = 60
  id_token_validity                    = 60
  refresh_token_validity               = 12

  token_validity_units {
    access_token  = "minutes"
    id_token      = "minutes"
    refresh_token = "hours"
  }
}

resource "aws_cognito_managed_login_branding" "web" {
  user_pool_id                = var.base.user_pool_id
  client_id                   = aws_cognito_user_pool_client.web.id
  use_cognito_provided_values = true
}
