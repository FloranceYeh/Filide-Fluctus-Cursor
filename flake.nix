{
  description = "Filide Fluctus Cursor for KDE Plasma 6 Wayland";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
    in {
      overlays.default = final: _: {
        filide-fluctus-cursor = final.callPackage ./packaging/nix/package.nix { };
      };

      packages.${system} = self.overlays.default pkgs pkgs // {
        default = self.packages.${system}.filide-fluctus-cursor;
      };
    };
}
