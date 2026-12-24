{
  lib,
  treefmt,
  nixfmt,
  statix,
  deadnix,
  rustfmt,
  prettier,
  actionlint,
}:
treefmt.withConfig {
  settings = {
    tree-root-file = "flake.nix";
    on-unmatched = "info";
    excludes = [
      "Cargo.lock"
      "flake.lock"
    ];
    formatter = {
      nixfmt = {
        command = lib.getExe nixfmt;
        includes = [ "*.nix" ];
      };
      statix = {
        command = lib.getExe statix;
        options = [ "fix" ];
        no-positional-arg-support = true;
        includes = [ "*.nix" ];
        priority = -1;
      };
      deadnix = {
        command = lib.getExe deadnix;
        options = [ "--edit" ];
        includes = [ "*.nix" ];
        priority = -1;
      };
      rustfmt = {
        command = lib.getExe rustfmt;
        options = [
          "--edition"
          "2024"
        ];
        includes = [ "*.rs" ];
      };
      prettier = {
        command = lib.getExe prettier;
        options = [ "--write" ];
        includes = [
          "*.md"
          "*.yaml"
          "*.yml"
        ];
      };
      actionlint = {
        command = lib.getExe actionlint;
        includes = [
          ".github/workflows/*.yaml"
          ".github/workflows/*.yml"
        ];
      };
    };
  };
}
