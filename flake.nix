{
  description = "functone Rust development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { self, nixpkgs, rust-overlay }:
    let
      devShellSystems = [ "x86_64-linux" "aarch64-linux" ];
      packageSystems = devShellSystems ++ [ "x86_64-darwin" "aarch64-darwin" ];
      forSystems = systems: nixpkgs.lib.genAttrs systems;
      toolchain = pkgs: pkgs.rust-bin.stable."1.85.1".default.override {
        extensions = [ "rustfmt" "clippy" ];
        targets = [ "wasm32-unknown-unknown" "wasm32-wasip1" ];
      };
      pkgsForSystem = forSystems packageSystems (system: import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
      });
      cargoWorkspace = builtins.fromTOML (builtins.readFile ./Cargo.toml);
      functoneForSystem = system: buildFeatures:
        let
          pkgs = pkgsForSystem.${system};
          rust = toolchain pkgs;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = rust;
            rustc = rust;
          };
        in rustPlatform.buildRustPackage {
          pname = "functone";
          version = cargoWorkspace.workspace.package.version;
          src = self;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildType = "release";
          cargoTestType = "release";
          inherit buildFeatures;
          cargoBuildFlags = [ "-p" "functone-cli" "--bin" "functone" ];
          cargoTestFlags = [ "-p" "functone-cli" ];
          postInstall = ''
            ln -s functone "$out/bin/ft"
          '';
          meta = {
            description = "Offline audio rendering CLI";
            homepage = "https://github.com/ohac/functone";
            license = pkgs.lib.licenses.mit;
            mainProgram = "functone";
          };
        };
      functonePackages = forSystems packageSystems (system:
        functoneForSystem system [ "plugin-wasmtime" ]);
      functoneTinyPackages = forSystems packageSystems (system:
        functoneForSystem system [ ]);
      mkPluginRegistry = { pkgs, bundles }:
        let
          entryForBundle = bundle:
            let
              manifestPath = "${bundle}/plugin.json";
              manifest = builtins.fromJSON (builtins.readFile manifestPath);
            in {
              id = manifest.plugin_id;
              version = manifest.plugin_version;
              bundle = "${bundle}";
              module_sha256 = builtins.hashFile "sha256" "${bundle}/${manifest.module}";
              manifest_sha256 = builtins.hashFile "sha256" manifestPath;
            };
        in pkgs.writeText "functone-plugin-registry-v1.json" (builtins.toJSON {
          registry_version = 1;
          plugins = map entryForBundle bundles;
        });
      pluginRegistryPackages = forSystems packageSystems (system:
        mkPluginRegistry {
          pkgs = pkgsForSystem.${system};
          bundles = [
            (self + "/plugins/test-sine/bundle")
            (self + "/plugins/ride-cymbal/bundle")
            (self + "/plugins/sine-instrument-v2/bundle")
            (self + "/plugins/parameter-sine-v2/bundle")
          ];
        });
    in {
      lib.mkPluginRegistry = mkPluginRegistry;
      packages = forSystems packageSystems (system: {
        functone = functonePackages.${system};
        functone-full = functonePackages.${system};
        functone-tiny = functoneTinyPackages.${system};
        default = functonePackages.${system};
        plugin-registry = pluginRegistryPackages.${system};
      });

      apps = forSystems packageSystems (system: {
        default = {
          type = "app";
          program = "${functonePackages.${system}}/bin/functone";
          meta = functonePackages.${system}.meta;
        };
      });

      checks = forSystems packageSystems (system: {
        functone = functonePackages.${system};
        plugin-registry = pluginRegistryPackages.${system};
      });

      devShells = forSystems devShellSystems (system:
        let pkgs = pkgsForSystem.${system};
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
