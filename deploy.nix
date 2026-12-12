{ variables, ... }:
{
  app = {
    name = "community";
    type = "dockerfile";
    domain = "community.slopkit.dev";
    # Becomes Secret community-env, loaded into the pod. The Clerk values are
    # GitLab CI/CD variables on slopkit/mob (ADR 0002).
    env = {
      PUBLIC_URL = "https://community.slopkit.dev";
      CLERK_PUBLISHABLE_KEY = variables.CLERK_PUBLISHABLE_KEY;
      CLERK_SECRET_KEY = variables.CLERK_SECRET_KEY;
      CLERK_WEBHOOK_SECRET = variables.CLERK_WEBHOOK_SECRET;
      # Signs and checks API keys (src/api_key.rs). Rotating it invalidates
      # every key Members have made.
      API_KEY_SECRET = variables.API_KEY_SECRET;
      # Members with these addresses become Admins (ADR 0001).
      ADMIN_EMAILS = variables.ADMIN_EMAILS;
      # The hub bot @hub:slopkit.dev (ADR 0003): the homeserver's client API
      # and the appservice's as_token. Without them rooms are not managed.
      MATRIX_HOMESERVER = variables.MATRIX_HOMESERVER;
      MATRIX_ACCESS_TOKEN = variables.MATRIX_ACCESS_TOKEN;
      # Product analytics (src/analytics.rs): the SlopKit collector and the
      # `slopkit` instance's write key. Without the key nothing is sent.
      ANALYTICS_HOST = variables.ANALYTICS_HOST;
      ANALYTICS_WRITE_KEY = variables.ANALYTICS_WRITE_KEY;
    };
    postgres.enable = true;
    objectStorage.enable = true;
    components.web = {
      dockerfile = "Dockerfile";
      port = 8080;
      healthPath = "/health";
    };
  };
}
