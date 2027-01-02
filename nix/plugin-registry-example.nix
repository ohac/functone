{ pkgs, functoneSrc }:
let
  registry = functoneSrc.lib.mkPluginRegistry {
    inherit pkgs;
    bundles = [
      "${functoneSrc}/plugins/ride-cymbal/bundle"
      "${functoneSrc}/plugins/sine-instrument-v2/bundle"
      "${functoneSrc}/plugins/parameter-sine-v2/bundle"
    ];
  };
in {
  # In Home Manager, add both attributes to the user configuration. The
  # generation then retains a reference to this Registry derivation, whose
  # contents retain the referenced Plugin Bundle in the Nix Store closure.
  home.file.".config/functone/plugin-registry.json".source = registry;
  home.sessionVariables.FUNCTONE_PLUGIN_REGISTRY = "${registry}";
}
