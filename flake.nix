{
  description = "Shared agent rules, helpers and reusable CI";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];

      forAllSystems =
        function:
        nixpkgs.lib.genAttrs systems (
          system:
          let
            pkgs = import nixpkgs {
              inherit system;
              overlays = [ (import rust-overlay) ];
            };
          in
          function pkgs
        );
    in
    {
      devShells = forAllSystems (
        pkgs:
        let
          rust = pkgs.rust-bin.stable."1.100.1".default;
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo-machete
              nixfmt
              prettier
              (python3.withPackages (ps: [ ps.mistune ]))
              ruff
              shellcheck
              shfmt
              stdenv.cc
              taplo
              typos
              rust
            ];
          };
        }
      );
    };
}
