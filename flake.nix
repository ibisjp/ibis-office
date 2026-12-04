# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
#
# The Nix flake of ibisOffice, kept by ibis inc. and built by GitHub Actions
# (.github/workflows/nix.yml). It builds ibisOffice from this source tree, so the
# version is the one the tag carries: crates/build-version.txt (the Linux line).
#
#   nix run "git+https://github.com/ibisjp/ibis-office?ref=refs/tags/v0.8.10"
#   nix build "git+https://github.com/ibisjp/ibis-office?ref=refs/tags/v0.8.10"
#
# Use the git+https form, not github:, because the GPUI forks are git submodules
# and only a git fetch gets them (inputs.self.submodules below).
{
  description = "ibisOffice, an office suite for documents, spreadsheets and presentations";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    # The forks under forks/ are git submodules.
    self.submodules = true;
  };

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      # crates/build-version.txt: "<platform>\t<version>" lines; the Linux one.
      versionLine = nixpkgs.lib.findFirst (nixpkgs.lib.hasPrefix "Linux") null (
        nixpkgs.lib.splitString "\n" (builtins.readFile ./crates/build-version.txt)
      );
      version = nixpkgs.lib.removeSuffix "\r" (nixpkgs.lib.last (nixpkgs.lib.splitString "\t" versionLine));
    in
    {
      packages = forAllSystems (pkgs: rec {
        ibisoffice = pkgs.callPackage ./package.nix { inherit version; src = self; };
        default = ibisoffice;
      });

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.ibisoffice}/bin/ibisOffice";
          meta.description = "ibisOffice";
        };
      });

      overlays.default = final: _prev: {
        ibisoffice = final.callPackage ./package.nix { inherit version; src = self; };
      };

      formatter = forAllSystems (pkgs: pkgs.nixfmt-tree);
    };
}
