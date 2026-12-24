{
  description = "A Telegram bot for ALBA Braunschweig collection reminders";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs, ... }:
    let
      inherit (nixpkgs) lib;
      systems = [
        "aarch64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];
      forAllSystems = lib.genAttrs systems;
      pkgsFor = system: nixpkgs.legacyPackages.${system}.extend self.overlays.default;
    in
    {
      overlays.default = import ./overlays;

      packages = forAllSystems (
        system:
        let
          pkgs = pkgsFor system;
        in
        {
          default = pkgs.alba-bs-abfuhrbot;
          inherit (pkgs) alba-bs-abfuhrbot alba-bs-abfuhrbot-formatter;
        }
        // lib.optionalAttrs (lib.hasSuffix "-linux" system) {
          container-image = pkgs.alba-bs-abfuhrbot-image;
        }
      );

      apps = forAllSystems (system: {
        default = self.apps.${system}.abfuhrbot;
        abfuhrbot = {
          type = "app";
          program = "${self.packages.${system}.alba-bs-abfuhrbot}/bin/alba-bs-abfuhrbot";
        };
        calendar-preview = {
          type = "app";
          program = "${self.packages.${system}.alba-bs-abfuhrbot}/bin/alba-bs-abfuhrbot-calendar-preview";
        };
        format = {
          type = "app";
          program = lib.getExe (pkgsFor system).alba-bs-abfuhrbot-formatter;
        };
      });

      formatter = forAllSystems (system: (pkgsFor system).alba-bs-abfuhrbot-formatter);

      checks = forAllSystems (system: {
        package = self.packages.${system}.alba-bs-abfuhrbot;
        formatting = self.formatter.${system}.check (
          lib.cleanSourceWith {
            src = self;
            filter = path: _type: builtins.baseNameOf path != ".git";
          }
        );
      });

      devShells = forAllSystems (
        system:
        let
          pkgs = pkgsFor system;
        in
        {
          default = pkgs.mkShell {
            packages = [
              pkgs.cargo
              pkgs.rustc
              pkgs.rustfmt
              pkgs.clippy
              self.packages.${system}.alba-bs-abfuhrbot-formatter
            ];
          };
        }
      );
    };
}
