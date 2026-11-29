{
  description = "functone Rust development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { self, nixpkgs, rust-overlay }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      toolchain = pkgs: pkgs.rust-bin.stable."1.85.1".default.override {
        extensions = [ "rustfmt" "clippy" ];
        targets = [ "wasm32-unknown-unknown" "wasm32-wasip1" ];
      };
    in {
      devShells = forAllSystems (system:
        let pkgs = import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };
        in {
          default = pkgs.mkShell {
            packages = [
              (toolchain pkgs)
              pkgs.cargo
              pkgs.git
              pkgs.git-lfs
              pkgs.wasmtime
            ];
          };
        });
    };
}
