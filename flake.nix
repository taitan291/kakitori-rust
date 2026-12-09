{
  description = "kakitori（漢字と英単語の書き取り練習。Rust・Leptos 版）";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts";
    treefmt-nix = {
      url = "github:numtide/treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    git-hooks = {
      url = "github:cachix/git-hooks.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # rust-toolchain.toml と同じ Rust（wasm32-unknown-unknown つき）
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];

      imports = [
        inputs.treefmt-nix.flakeModule
        inputs.git-hooks.flakeModule
      ];

      perSystem =
        {
          config,
          pkgs,
          system,
          ...
        }:
        let
          rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        in
        {
          _module.args.pkgs = import inputs.nixpkgs {
            inherit system;
            overlays = [ inputs.rust-overlay.overlays.default ];
          };

          # 整形: Rust は rustfmt、Nix は nixfmt、JS・設定ファイルは Prettier
          treefmt = {
            projectRootFile = "flake.nix";
            programs.nixfmt.enable = true;
            programs.rustfmt = {
              enable = true;
              package = rust;
              edition = "2024";
            };
            programs.prettier = {
              enable = true;
              includes = [
                "*.js"
                "*.mjs"
                "*.ts"
                "*.yml"
                "*.yaml"
              ];
            };
          };

          # コミット前のチェック
          pre-commit.settings.hooks = {
            treefmt = {
              enable = true;
              package = config.treefmt.build.wrapper;
            };
            clippy-host = {
              enable = true;
              name = "clippy";
              entry = "cargo clippy --workspace --exclude kakitori-app -- -D warnings";
              files = "\\.rs$";
              pass_filenames = false;
              language = "system";
            };
            validate-example = {
              enable = true;
              name = "validate example data";
              entry = "cargo run --quiet -p kakitori-build -- validate example";
              files = "^example/";
              pass_filenames = false;
              language = "system";
            };
          };

          devShells.default = pkgs.mkShell {
            packages = [
              rust
              pkgs.trunk
              pkgs.nodejs_22
              pkgs.wrangler
              config.treefmt.build.wrapper
            ];
            shellHook = ''
              ${config.pre-commit.installationScript}
            '';
          };
        };
    };
}
