{ dockerTools, alba-bs-abfuhrbot }:
dockerTools.buildLayeredImage {
  name = "ghcr.io/eeedean/alba-bs-abfuhrbot";
  tag = "0.1.1";
  contents = [ alba-bs-abfuhrbot ];
  config = {
    Cmd = [ "${alba-bs-abfuhrbot}/bin/alba-bs-abfuhrbot" ];
    Labels = {
      "org.opencontainers.image.source" = "https://github.com/eeedean/alba-bs-abfuhrbot";
    };
    WorkingDir = "/var/lib/abfuhrbot";
    Volumes = {
      "/var/lib/abfuhrbot" = { };
    };
  };
}
