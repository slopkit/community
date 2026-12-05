{
  app = {
    name = "community";
    type = "dockerfile";
    domain = "community.slopkit.dev";
    postgres.enable = true;
    objectStorage.enable = true;
    components.web = {
      dockerfile = "Dockerfile";
      port = 8080;
      healthPath = "/health";
    };
  };
}
