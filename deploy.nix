{ variables, ... }:
{
  app = {
    name = "community";
    type = "dockerfile";
    domain = "community.slopkit.dev";
    # Becomes Secret community-env, loaded into the pod. The Clerk values are
    # GitLab CI/CD variables on slopkit/community (ADR 0002).
    env = {
      PUBLIC_URL = "https://community.slopkit.dev";
      CLERK_PUBLISHABLE_KEY = variables.CLERK_PUBLISHABLE_KEY;
      CLERK_SECRET_KEY = variables.CLERK_SECRET_KEY;
      CLERK_WEBHOOK_SECRET = variables.CLERK_WEBHOOK_SECRET;
      # Members with these addresses become Admins (ADR 0001).
      ADMIN_EMAILS = variables.ADMIN_EMAILS;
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
