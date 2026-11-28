{ pkgs ? import <nixpkgs> { config.allowUnfree = true; } }:

let
  python = pkgs.python3.withPackages (ps: with ps; [
    openpyxl
    pandas
  ]);
in
pkgs.mkShell {
  buildInputs = [
    pkgs.mistral-vibe
    pkgs.sqlx-cli
    pkgs.sqlite
    python
  ];

  shellHook = ''
  '';
}
