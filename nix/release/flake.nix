# Packages a `scripts/ci.sh dist` build for cram. The CI `build` job compiles
# the static musl binary and its asset bundle (which downloads the fonts, so it
# cannot run in the Nix sandbox); `scripts/ci.sh dist` copies this flake and
# its lock into dist/, and cram.toml builds `path:./dist#community`.
#
# The output keeps the layout the server expects: `bin/community` with its
# asset bundle beside it in `bin/assets/` (AssetBundle::load), so the cram
# binary carries every asset and runs without the repository.
{
  description = "The Mob server (the SlopKit feature request hub), packaged from dist/ for cram";

  # The nixpkgs scripts/ci.sh pins, so the runners already hold it.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/d2f67949798825fe853f7c5d0492b8bf016d3f88";

  outputs = { self, nixpkgs }:
    let
      pkgs = nixpkgs.legacyPackages.x86_64-linux;
      community = pkgs.runCommand "community" { } ''
        mkdir -p $out/bin
        install -m 0755 ${./community} $out/bin/community
        cp -r ${./assets} $out/bin/assets
      '';
    in
    {
      packages.x86_64-linux = {
        inherit community;
        default = community;
      };
    };
}
